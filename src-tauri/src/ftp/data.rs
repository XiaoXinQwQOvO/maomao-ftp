use super::{blocking, storage::Upload, Channel, Runtime};
use crate::monitor::Connection;
use std::{
    io::{self, ErrorKind},
    net::{IpAddr, Ipv4Addr, SocketAddr},
    sync::atomic::Ordering,
    time::Duration,
};
use tokio::{
    fs::File,
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    net::{TcpListener, TcpSocket},
    time::{sleep_until, timeout, Instant},
};
use tokio_rustls::TlsAcceptor;

pub enum Endpoint {
    Passive(TcpListener),
    Active(SocketAddr),
}

impl Endpoint {
    pub async fn passive(server: &Runtime, local: IpAddr) -> io::Result<(Self, u16)> {
        let first = u32::from(server.network.passive_start);
        let count = u32::from(server.network.passive_end) + 1 - first;
        let start = server.next_port.fetch_add(1, Ordering::Relaxed) % count;
        for i in 0..count {
            let port = (first + (start + i) % count) as u16;
            if let Ok(listener) = TcpListener::bind((local, port)).await {
                return Ok((Self::Passive(listener), port));
            }
        }
        Err(ErrorKind::AddrInUse.into())
    }

    pub fn active(cmd: &str, arg: &str, peer: IpAddr) -> Option<Self> {
        let addr = if cmd == "PORT" {
            let parts: Vec<_> = arg.split(',').map(str::parse::<u8>)
                .collect::<Result<_, _>>().ok()?;
            let [a, b, c, d, p1, p2] = parts.as_slice() else { return None; };
            SocketAddr::new(Ipv4Addr::new(*a, *b, *c, *d).into(), u16::from_be_bytes([*p1, *p2]))
        } else {
            let separator = arg.chars().next()?;
            let parts: Vec<_> = arg.split(separator).collect();
            let ["", family, host, port, ""] = parts.as_slice() else { return None; };
            let ip: IpAddr = host.parse().ok()?;
            if !matches!((*family, ip), ("1", IpAddr::V4(_)) | ("2", IpAddr::V6(_))) {
                return None;
            }
            SocketAddr::new(ip, port.parse().ok()?)
        };
        (addr.ip() == peer && addr.port() >= 1024).then_some(Self::Active(addr))
    }

    pub async fn connect(self, local: IpAddr, peer: IpAddr, tls: Option<TlsAcceptor>) -> io::Result<Channel> {
        let stream = match self {
            Self::Passive(listener) => loop {
                let (stream, other) = listener.accept().await?;
                if other.ip() == peer {
                    break stream;
                }
            },
            Self::Active(addr) => {
                let socket = if addr.is_ipv4() { TcpSocket::new_v4()? } else { TcpSocket::new_v6()? };
                socket.bind(SocketAddr::new(local, 0))?;
                socket.connect(addr).await?
            }
        };
        if let Some(acceptor) = tls {
            Ok(Box::new(acceptor.accept(stream).await?))
        } else {
            Ok(Box::new(stream))
        }
    }
}

pub enum Payload {
    Listing(Vec<u8>),
    Download(std::fs::File, u64),
    Upload(Upload, Option<u64>),
}

impl Payload {
    pub fn activity(&self) -> (&'static str, Option<u64>) {
        match self {
            Self::Listing(_) => ("listing", None),
            Self::Download(_, size) => ("download", Some(*size)),
            Self::Upload(_, size) => ("upload", *size),
        }
    }

    pub async fn send(
        self, mut socket: Channel, connection: &Connection, idle: Duration, limit_kib: u32, ascii: bool,
    ) -> io::Result<u64> {
        let total = match self {
            Self::Listing(bytes) => {
                timeout(idle, socket.write_all(&bytes)).await??;
                bytes.len() as u64
            }
            Self::Download(file, size) => {
                let mut file = File::from_std(file).take(size);
                let (read, sent) = pump(&mut file, &mut socket, connection, idle, limit_kib, false, ascii).await?;
                if read != size { return Err(ErrorKind::UnexpectedEof.into()); }
                sent
            }
            Self::Upload(target, _) => {
                let offset = target.offset();
                let mut file = File::from_std(blocking(move || target.open()).await?);
                let (received, written) = pump(&mut socket, &mut file, connection, idle, limit_kib, true, ascii).await?;
                file.flush().await?;
                if offset > 0 { file.set_len(offset + written).await?; }
                received
            }
        };
        timeout(idle, socket.flush()).await??;
        timeout(idle, socket.shutdown()).await??;
        Ok(total)
    }
}

async fn pump<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    reader: &mut R, writer: &mut W, connection: &Connection,
    idle: Duration, limit_kib: u32, incoming: bool, ascii: bool,
) -> io::Result<(u64, u64)> {
    let rate = u64::from(limit_kib) * 1024;
    let chunk = if rate == 0 { 128 * 1024 } else { (rate / 8).min(128 * 1024) as usize };
    let mut buffer = vec![0; chunk];
    let (mut read, mut written) = (0, 0);
    let mut converted = Vec::new();
    let mut carriage = false;
    let mut due = Instant::now();
    loop {
        let size = timeout(idle, reader.read(&mut buffer)).await??;
        let bytes = if ascii {
            converted.clear();
            // NVT-ASCII uses CR LF for lines and CR NUL for a literal CR.
            // Windows files already use CR LF. A CR can span two reads.
            for &byte in &buffer[..size] {
                if carriage {
                    carriage = false;
                    converted.push(b'\r');
                    if byte == b'\n' {
                        converted.push(b'\n');
                        continue;
                    }
                    if incoming && byte == 0 { continue; }
                    if !incoming { converted.push(0); }
                }
                match byte {
                    b'\r' => carriage = true,
                    b'\n' => converted.extend_from_slice(b"\r\n"),
                    _ => converted.push(byte),
                }
            }
            if size == 0 && carriage {
                converted.push(b'\r');
                if !incoming { converted.push(0); }
            }
            converted.as_slice()
        } else {
            &buffer[..size]
        };
        let wire = if incoming { size } else { bytes.len() };
        if rate > 0 {
            due = due.max(Instant::now()) + Duration::from_secs_f64(wire as f64 / rate as f64);
            sleep_until(due).await;
        }
        timeout(idle, writer.write_all(bytes)).await??;
        read += size as u64;
        written += bytes.len() as u64;
        connection.count(wire as u64, incoming);
        if size == 0 { break; }
    }
    Ok((read, written))
}
