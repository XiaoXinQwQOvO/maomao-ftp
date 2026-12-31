mod data;
mod protocol;
mod storage;

use crate::{
    config::{networks, Config, Encryption, Network},
    monitor::{Connection, SharedMonitor},
};
use ipnet::IpNet;
use parking_lot::RwLock;
use std::{
    io,
    net::{IpAddr, SocketAddr},
    sync::{atomic::AtomicU32, Arc},
    time::Duration,
};
use tokio::{
    io::{AsyncRead, AsyncWrite, AsyncWriteExt},
    net::TcpListener,
    sync::Semaphore,
    task::{JoinHandle, JoinSet},
    time::{interval_at, timeout, Instant, MissedTickBehavior},
};
use tokio_rustls::{
    rustls::{
        crypto::ring,
        pki_types::{pem::PemObject, CertificateDer, PrivateKeyDer},
        ServerConfig,
    },
    TlsAcceptor,
};
use tokio_util::sync::CancellationToken;

pub type Settings = Arc<RwLock<Arc<Config>>>;

trait Duplex: AsyncRead + AsyncWrite + Send + Unpin {}
impl<T: AsyncRead + AsyncWrite + Send + Unpin> Duplex for T {}
type Channel = Box<dyn Duplex>;

struct Runtime {
    settings: Settings,
    monitor: SharedMonitor,
    network: Network,
    allow: Vec<IpNet>,
    deny: Vec<IpNet>,
    tls: Option<TlsAcceptor>,
    next_port: AtomicU32,
    logins: Arc<Semaphore>,
}

impl Runtime {
    fn allowed(&self, ip: IpAddr) -> bool {
        !self.deny.iter().any(|n| n.contains(&ip))
            && (self.allow.is_empty() || self.allow.iter().any(|n| n.contains(&ip)))
    }

    fn idle(&self) -> Duration {
        Duration::from_secs(self.network.idle_seconds.into())
    }
}

pub struct Running {
    cancel: CancellationToken,
    handle: JoinHandle<()>,
}

impl Running {
    pub async fn stop(self) {
        self.cancel.cancel();
        let _ = self.handle.await;
    }
}

pub fn tls_acceptor(network: &Network) -> Result<Option<TlsAcceptor>, String> {
    if network.encryption == Encryption::Plain {
        return Ok(None);
    }
    let certificates = CertificateDer::pem_file_iter(&network.certificate)
        .map_err(|_| "badCertificate")?
        .collect::<Result<Vec<_>, _>>().map_err(|_| "badCertificate")?;
    let key = PrivateKeyDer::from_pem_file(&network.private_key).map_err(|_| "badKey")?;
    let config = ServerConfig::builder_with_provider(Arc::new(ring::default_provider()))
        .with_safe_default_protocol_versions().map_err(|_| "tlsError")?
        .with_no_client_auth()
        .with_single_cert(certificates, key).map_err(|_| "tlsError")?;
    Ok(Some(TlsAcceptor::from(Arc::new(config))))
}

async fn blocking<T, F>(work: F) -> io::Result<T>
where
    F: FnOnce() -> io::Result<T> + Send + 'static,
    T: Send + 'static,
{
    tokio::task::spawn_blocking(work).await.map_err(io::Error::other)?
}

pub async fn start(settings: Settings, monitor: SharedMonitor) -> Result<Running, String> {
    let config = settings.read().clone();
    if !config.profile.users.iter().any(|u| u.enabled) {
        return Err("needUser".into());
    }
    let network = config.profile.network.clone();
    network.validate()?;
    let tls = tokio::task::spawn_blocking(move || {
        for share in &config.profile.shares {
            if config.profile.users.iter().any(|u| {
                u.enabled && u.grants.iter().any(|g| g.share_id == share.id)
            }) && !share.path.is_dir() {
                return Err(format!("missingFolder|{}", share.name));
            }
        }
        tls_acceptor(&config.profile.network)
    }).await.map_err(|e| e.to_string())??;
    let addr = SocketAddr::new(network.host, network.port);
    let listener = TcpListener::bind(addr).await.map_err(|e| format!("bindError|{e}"))?;
    let server = Arc::new(Runtime {
        settings,
        monitor: monitor.clone(),
        allow: networks(&network.allow)?,
        deny: networks(&network.deny)?,
        network,
        tls,
        logins: Arc::new(Semaphore::new(2)),
        next_port: AtomicU32::new(0),
    });
    let cancel = CancellationToken::new();
    monitor.lock().start(addr.to_string());
    let handle = tokio::spawn(serve(listener, server, cancel.clone()));
    Ok(Running { cancel, handle })
}

async fn serve(listener: TcpListener, server: Arc<Runtime>, cancel: CancellationToken) {
    let mut clients = JoinSet::<()>::new();
    let period = Duration::from_secs(1);
    let mut timer = interval_at(Instant::now() + period, period);
    timer.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let slots = Arc::new(Semaphore::new(server.network.max_connections as usize));
    loop {
        tokio::select! {
            biased;
            _ = cancel.cancelled() => break,
            _ = timer.tick() => server.monitor.lock().sample(),
            Some(_) = clients.join_next(), if !clients.is_empty() => (),
            accepted = listener.accept() => {
                let (mut socket, peer) = match accepted {
                    Ok(pair) => pair,
                    Err(e) => {
                        server.monitor.lock().log(0, "acceptError", e.to_string());
                        tokio::time::sleep(Duration::from_millis(250)).await;
                        continue;
                    }
                };
                let slot = slots.clone().try_acquire_owned();
                if !server.allowed(peer.ip()) || slot.is_err() {
                    server.monitor.lock().log(0, "rejected", peer.to_string());
                    let _ = timeout(Duration::from_secs(1),
                        socket.write_all(b"421 Connection unavailable.\r\n")).await;
                    continue;
                }
                let server = server.clone();
                let token = cancel.child_token();
                let connection = Connection::open(server.monitor.clone(), peer, token.clone());
                clients.spawn(async move {
                    let _slot = slot;
                    tokio::select! {
                        biased;
                        _ = token.cancelled() => (),
                        result = protocol::serve(socket, peer, server, &connection) => {
                            if let Err(e) = result {
                                connection.log("socketError", e.to_string());
                            }
                        }
                    }
                });
            }
        }
    }
    drop(listener);
    while clients.join_next().await.is_some() {}
    server.monitor.lock().stop();
}
