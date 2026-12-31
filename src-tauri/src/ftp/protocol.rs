use super::{
    blocking,
    data::{Endpoint, Payload},
    storage::{normalize, Home, Mutation},
    Channel, Runtime,
};
use crate::{config::{Account, Encryption}, monitor::Connection};
use chrono::NaiveDateTime;
use rand_core::{OsRng, RngCore};
use std::{io, net::{IpAddr, SocketAddr}, sync::Arc};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::TcpStream,
    time::timeout,
};

const BAD_PATH: &str = "550 Path unavailable or permission denied.";
const SYNTAX: &str = "501 Invalid or missing argument.";
const SEQUENCE: &str = "503 Bad sequence of commands.";
const OK: &str = "200 Command successful.";
const FACTS: &[&str] = &["type", "size", "modify", "perm"];

struct Control {
    socket: BufReader<Channel>,
    pending: Vec<u8>,
}

impl Control {
    async fn reply(&mut self, response: &str) -> io::Result<()> {
        let line = format!("{response}\r\n");
        self.socket.get_mut().write_all(line.as_bytes()).await?;
        self.socket.get_mut().flush().await
    }

    // Keep partial input when a data transfer finishes during a control read.
    async fn next(&mut self) -> io::Result<Option<(String, String)>> {
        let room = 8192 - self.pending.len();
        let count = (&mut self.socket).take(room as u64)
            .read_until(b'\n', &mut self.pending).await?;
        if count == 0 { return Ok(None); }
        if !self.pending.ends_with(b"\n") {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let raw = std::mem::take(&mut self.pending);
        let Ok(text) = std::str::from_utf8(&raw) else {
            return Ok(Some((String::new(), String::new())));
        };
        let line = text.trim_end_matches(['\r', '\n']);
        let (verb, arg) = line.split_once(' ').unwrap_or((line, ""));
        Ok(Some((verb.to_ascii_uppercase(), arg.to_owned())))
    }
}

struct Login {
    user: Account,
    home: Home,
}

struct Client<'a> {
    server: Arc<Runtime>,
    connection: &'a Connection,
    peer: IpAddr,
    local: IpAddr,
    secure: bool,
    pbsz: bool,
    private_data: bool,
    epsv_only: bool,
    ascii: bool,
    login_name: Option<String>,
    login: Option<Login>,
    cwd: String,
    endpoint: Option<Endpoint>,
    restart: Option<u64>,
    allocation: Option<u64>,
    rename: Option<String>,
    facts: Vec<String>,
    quit: bool,
}

pub async fn serve(
    socket: TcpStream,
    peer: SocketAddr,
    server: Arc<Runtime>,
    connection: &Connection,
) -> io::Result<()> {
    socket.set_nodelay(true)?;
    let local = socket.local_addr()?.ip();
    let mut control = Control { socket: BufReader::new(Box::new(socket)), pending: Vec::new() };
    let mut client = Client {
        server, connection, peer: peer.ip(), local,
        secure: false, pbsz: false, private_data: false, epsv_only: false, ascii: false,
        login_name: None, login: None, cwd: "/".into(), endpoint: None,
        restart: None, allocation: None, rename: None, quit: false,
        facts: FACTS.iter().map(|s| s.to_string()).collect(),
    };
    control.reply("220 猫猫ftp ready.").await?;
    let idle = client.server.idle();
    while !client.quit {
        let (cmd, arg) = match timeout(idle, control.next()).await {
            Ok(Ok(Some(command))) => command,
            Ok(Ok(None)) => break,
            Ok(Err(e)) => return Err(e),
            Err(_) => {
                connection.log("timedOut", "");
                control.reply("421 Idle timeout.").await?;
                break;
            }
        };
        if cmd == "AUTH" {
            if client.secure || client.login.is_some() {
                control.reply(SEQUENCE).await?;
            } else if let Some(tls) = &client.server.tls {
                if !arg.eq_ignore_ascii_case("TLS") {
                    control.reply("504 Use AUTH TLS.").await?;
                    continue;
                }
                control.reply("234 Begin TLS negotiation.").await?;
                let stream = timeout(idle, tls.accept(control.socket.into_inner())).await??;
                control.socket = BufReader::new(Box::new(stream));
                client.secure = true;
                client.login_name = None;
                connection.secure();
            } else {
                control.reply("502 TLS unavailable.").await?;
            }
            continue;
        }
        let reply = client.command(&cmd, &arg, &mut control).await?;
        if !reply.is_empty() {
            control.reply(&reply).await?;
        }
    }
    let _ = control.socket.get_mut().shutdown().await;
    Ok(())
}

impl Client<'_> {
    fn features(&self) -> String {
        let mut items = vec!["UTF8", "EPSV", "PASV", "MDTM", "MFMT", "SIZE", "REST STREAM",
            "MLST type*;size*;modify*;perm*;", "TVFS"];
        if self.server.network.active_mode { items.push("EPRT"); }
        if self.server.tls.is_some() { items.extend(["AUTH TLS", "PBSZ", "PROT"]); }
        format!("211-Features:\r\n {}\r\n211 End", items.join("\r\n "))
    }

    fn options(&mut self, arg: &str) -> &'static str {
        let (name, value) = arg.split_once(' ').unwrap_or((arg, ""));
        if name.eq_ignore_ascii_case("UTF8") && (value.is_empty() || value.eq_ignore_ascii_case("ON")) {
            return "200 UTF-8 enabled.";
        }
        if name.eq_ignore_ascii_case("MLST") {
            self.facts = value.split(';').map(str::to_ascii_lowercase)
                .filter(|s| FACTS.contains(&s.as_str())).collect();
            return "200 MLST options accepted.";
        }
        "501 Unsupported option."
    }

    fn reset_user(&mut self) {
        self.login_name = None;
        self.login = None;
        self.cwd = "/".into();
        self.endpoint = None;
        self.restart = None;
        self.ascii = false;
        self.allocation = None;
        self.rename = None;
        self.connection.logout();
    }

    async fn password(&mut self, password: &str) -> io::Result<String> {
        let Some(login) = self.login_name.take() else { return Ok(SEQUENCE.into()); };
        let password = password.to_owned();
        let permit = self.server.logins.clone().acquire_owned().await.unwrap();
        let config = self.server.settings.read().clone();
        let snapshot = config.clone();
        let result = blocking(move || {
            let _permit = permit;
            let Some(user) = snapshot.authenticate(&login, &password) else { return Ok(None); };
            let home = Home::open(&user, &snapshot.profile)?;
            Ok(Some(Login { user, home }))
        }).await;
        let login = match result {
            Ok(Some(login)) => login,
            Ok(None) => {
                self.connection.log("loginFailed", "");
                return Ok("530 Authentication failed.".into());
            }
            Err(_) => {
                self.connection.log("homeUnavailable", "");
                return Ok("530 Home directory unavailable.".into());
            }
        };
        // Publish login under the same lock used when revoking changed accounts.
        let current = self.server.settings.read();
        if !Arc::ptr_eq(&current, &config) {
            return Ok("451 Settings changed. Please log in again.".into());
        }
        if !self.connection.login(&login.user) {
            self.connection.log("limitReached", "");
            return Ok("530 Session limit reached.".into());
        }
        self.login = Some(login);
        Ok("230 Login successful.".into())
    }

    async fn command(&mut self, cmd: &str, arg: &str, ctrl: &mut Control) -> io::Result<String> {
        if cmd != "RNTO" {
            self.rename = None;
        }
        let required = self.server.network.encryption == Encryption::Required;
        let reply = match cmd {
            "QUIT" => {
                self.quit = true;
                "221 Goodbye."
            }
            "NOOP" => OK,
            "SYST" => "215 UNIX Type: L8",
            "FEAT" => return Ok(self.features()),
            "OPTS" => self.options(arg),
            "HELP" => "214 Use FEAT for available extensions.",
            "CLNT" => OK,
            "PBSZ" if !self.secure => SEQUENCE,
            "PBSZ" if arg == "0" => {
                self.pbsz = true;
                "200 PBSZ=0."
            }
            "PBSZ" => SYNTAX,
            "PROT" if !self.pbsz => SEQUENCE,
            "PROT" => match arg.to_ascii_uppercase().as_str() {
                "P" => { self.private_data = true; "200 Private data protection enabled." }
                "C" if !required => { self.private_data = false; "200 Clear data channel." }
                _ => "536 Unsupported data protection level.",
            }
            "USER" | "PASS" if required && !self.secure => "534 AUTH TLS required.",
            "USER" if arg.trim().is_empty() => SYNTAX,
            "USER" => {
                self.reset_user();
                self.login_name = Some(arg.trim().to_owned());
                "331 Password required."
            }
            "PASS" => return self.password(arg).await,
            "REIN" => { self.reset_user(); "220 Ready for new user." }
            "ACCT" if self.login.is_some() => "202 Account information not required.",
            "" => "500 Expected a UTF-8 command.",
            _ if self.login.is_none() => "530 Please log in first.",
            "PWD" | "XPWD" => return Ok(format!("257 \"{}\" is the current directory.", self.cwd)),
            "TYPE" => match arg.to_ascii_uppercase().as_str() {
                "I" | "L 8" => { self.ascii = false; OK }
                "A" | "A N" => { self.ascii = true; OK }
                _ => "504 Unsupported representation.",
            }
            "MODE" if arg.eq_ignore_ascii_case("S") => OK,
            "STRU" if arg.eq_ignore_ascii_case("F") => OK,
            "STRU" | "MODE" => "504 Unsupported mode.",
            "ALLO" => {
                self.allocation = arg.split_whitespace().next().and_then(|v| v.parse().ok());
                "202 Allocation not required."
            }
            "REST" => match arg.parse() {
                Ok(offset) => {
                    self.restart = Some(offset);
                    "350 Restart position accepted."
                }
                Err(_) => SYNTAX,
            }
            "EPSV" if arg.eq_ignore_ascii_case("ALL") => {
                self.epsv_only = true;
                self.endpoint = None;
                OK
            }
            "PASV" | "PORT" | "EPRT" if self.epsv_only => "501 Use EPSV only.",
            "PASV" | "EPSV" => return Ok(self.passive(cmd, arg).await),
            "PORT" | "EPRT" if !self.server.network.active_mode => "502 Active mode disabled.",
            "PORT" | "EPRT" => {
                self.endpoint = Endpoint::active(cmd, arg, self.peer);
                if self.endpoint.is_some() { OK } else { "501 Invalid data address." }
            }
            "ABOR" => {
                self.endpoint = None;
                self.restart = None;
                "225 No transfer in progress."
            }
            "LIST" | "NLST" | "MLSD" | "RETR" | "STOR" | "STOU" | "APPE" => {
                if required && !self.private_data {
                    return Ok("522 Use PROT P for protected transfers.".into());
                }
                return self.transfer(cmd, arg, ctrl).await;
            }
            "STAT" if arg.is_empty() => {
                return Ok(format!("211-Server status\r\n Current directory: {}\r\n211 End", self.cwd));
            }
            "SIZE" if self.ascii => "550 Use TYPE I for SIZE.",
            "CWD" | "XCWD" | "CDUP" | "XCUP" | "MKD" | "XMKD" | "RMD" | "XRMD"
            | "DELE" | "RNFR" | "RNTO" | "SIZE" | "MLST" | "MDTM" | "MFMT" | "STAT" => {
                return Ok(self.filesystem(cmd, arg).await);
            }
            _ => "502 Command not implemented.",
        };
        Ok(reply.into())
    }

    async fn passive(&mut self, cmd: &str, arg: &str) -> String {
        self.endpoint = None;
        let v4 = self.local.is_ipv4();
        if (cmd == "PASV" && !v4) || (cmd == "EPSV" && !arg.is_empty()
            && arg != if v4 { "1" } else { "2" })
        {
            return format!("522 Unsupported network protocol, use ({}).", if v4 { 1 } else { 2 });
        }
        let Ok((endpoint, port)) = Endpoint::passive(&self.server, self.local).await else {
            self.connection.log("noPort", "");
            return "425 No passive port available.".into();
        };
        self.endpoint = Some(endpoint);
        if cmd == "PASV" {
            let IpAddr::V4(local) = self.local else { unreachable!() };
            let ip = self.server.network.public_ip.unwrap_or(local);
            let [a, b, c, d] = ip.octets();
            let [h, l] = port.to_be_bytes();
            format!("227 Entering Passive Mode ({a},{b},{c},{d},{h},{l}).")
        } else {
            format!("229 Entering Extended Passive Mode (|||{port}|).")
        }
    }

    async fn filesystem(&mut self, cmd: &str, mut arg: &str) -> String {
        let home = self.login.as_ref().unwrap().home.clone();
        let mut mtime = None;
        if matches!(cmd, "CDUP" | "XCUP") { arg = ".."; }
        if cmd == "MFMT" {
            let Some((time, path)) = arg.split_once(' ') else { return SYNTAX.into(); };
            let Ok(date) = NaiveDateTime::parse_from_str(time, "%Y%m%d%H%M%S") else {
                return SYNTAX.into();
            };
            arg = path;
            mtime = Some(date.and_utc());
        }
        if arg.is_empty() && cmd != "MLST" { return SYNTAX.into(); }
        let Ok(path) = normalize(&self.cwd, arg) else { return BAD_PATH.into(); };
        let target = path.clone();
        let (action, mutation) = match cmd {
            "CWD" | "XCWD" | "CDUP" | "XCUP" => {
                if blocking(move || home.enter(&target)).await.is_err() {
                    return BAD_PATH.into();
                }
                self.cwd = path;
                self.connection.activity("idle", &self.cwd, None);
                return "250 Directory changed.".into();
            }
            "MLST" | "SIZE" | "MDTM" => {
                let Ok(entry) = blocking(move || home.stat(&target)).await else {
                    return BAD_PATH.into();
                };
                return match cmd {
                    "MLST" => format!("250-Listing\r\n {}\r\n250 End", entry.facts(&path, &self.facts)),
                    "SIZE" if entry.is_file() => format!("213 {}", entry.size),
                    "MDTM" if entry.modified.is_some() => {
                        format!("213 {}", entry.modified.unwrap().format("%Y%m%d%H%M%S"))
                    }
                    _ => BAD_PATH.into(),
                };
            }
            "STAT" => {
                return match blocking(move || home.list(&target, "LIST", &[])).await {
                    Ok(bytes) => format!("213-Status\r\n{}213 End", String::from_utf8_lossy(&bytes)),
                    Err(_) => BAD_PATH.into(),
                };
            }
            "MKD" | "XMKD" => ("mkdir", Mutation::Mkdir),
            "RMD" | "XRMD" => ("rmdir", Mutation::RemoveDir),
            "DELE" => ("delete", Mutation::RemoveFile),
            "RNFR" => ("renameFrom", Mutation::RenameFrom),
            "RNTO" => {
                let Some(from) = self.rename.take() else { return SEQUENCE.into(); };
                ("rename", Mutation::RenameTo(from))
            }
            "MFMT" => ("setTime", Mutation::SetTime(mtime.unwrap())),
            _ => unreachable!(),
        };
        if blocking(move || home.change(&target, mutation)).await.is_err() {
            self.connection.log("fileFailed", format!("{cmd} {path}"));
            return BAD_PATH.into();
        }
        if cmd == "RNFR" {
            self.rename = Some(path);
            return "350 Send RNTO.".into();
        }
        self.connection.log(action, &path);
        match cmd {
            "MKD" | "XMKD" => format!("257 \"{path}\" created."),
            "MFMT" => format!("213 Modify={}; {path}", mtime.unwrap().format("%Y%m%d%H%M%S")),
            _ => "250 File action completed.".into(),
        }
    }

    async fn transfer(&mut self, cmd: &str, arg: &str, ctrl: &mut Control) -> io::Result<String> {
        let offset = self.restart.take().unwrap_or(0);
        let allocation = self.allocation.take();
        let Some(endpoint) = self.endpoint.take() else {
            return Ok("425 Use PASV, EPSV, PORT or EPRT first.".into());
        };
        let ascii = self.ascii;
        if offset > 0 && (ascii || !matches!(cmd, "STOR" | "RETR")) {
            return Ok("504 Use TYPE I and RETR or STOR with REST.".into());
        }
        let listing = matches!(cmd, "LIST" | "NLST" | "MLSD");
        let unique;
        let arg = if matches!(cmd, "LIST" | "NLST") && arg.starts_with('-') {
            arg.split_once(' ').map(|(_, rest)| rest).unwrap_or("")
        } else if cmd == "STOU" {
            let prefix = if arg.is_empty() { "upload" } else { arg };
            unique = format!("{prefix}.{:016x}", OsRng.next_u64());
            &unique
        } else { arg };
        if !listing && arg.is_empty() {
            return Ok(SYNTAX.into());
        }
        let Ok(path) = normalize(&self.cwd, arg) else { return Ok(BAD_PATH.into()); };
        let login = self.login.as_ref().unwrap();
        let home = login.home.clone();
        let target = path.clone();
        let verb = cmd.to_owned();
        let facts = self.facts.clone();
        let prepared = blocking(move || {
            match verb.as_str() {
                "RETR" => home.read(&target, offset).map(|(file, size)| Payload::Download(file, size)),
                "STOR" | "STOU" | "APPE" => home.writer(&target, &verb, offset)
                    .map(|upload| Payload::Upload(upload, allocation)),
                _ => home.list(&target, &verb, &facts).map(Payload::Listing),
            }
        }).await;
        let payload = match prepared {
            Ok(p) => p,
            Err(_) => {
                self.connection.log("fileFailed", format!("{cmd} {path}"));
                return Ok(BAD_PATH.into());
            }
        };
        let (operation, size) = payload.activity();
        let size = if ascii && operation == "download" { None } else { size };
        let limit = if operation == "upload" { login.user.upload_kib } else { login.user.download_kib };
        let tls = if self.private_data { self.server.tls.clone() } else { None };
        let idle = self.server.idle();
        let connection = self.connection;
        if cmd == "STOU" {
            ctrl.reply(&format!("150 FILE: {path}")).await?;
        } else {
            ctrl.reply("150 Opening data connection.").await?;
        }
        connection.activity(operation, &path, size);
        let local = self.local;
        let peer = self.peer;
        let task = async move {
            let data = timeout(idle, endpoint.connect(local, peer, tls)).await;
            match data {
                Ok(Ok(socket)) => Some(payload.send(socket, connection, idle, limit, ascii).await),
                _ => None,
            }
        };
        tokio::pin!(task);
        let result = loop {
            tokio::select! {
                outcome = &mut task => {
                    break match outcome {
                        Some(Ok(_)) => {
                            if !listing { connection.log(operation, &path); }
                            "226 Transfer complete."
                        }
                        Some(Err(_)) => {
                            connection.log("transferFailed", &path);
                            "426 Transfer interrupted."
                        }
                        None => {
                            connection.log("dataFailed", &path);
                            "425 Cannot open data connection."
                        }
                    };
                }
                command = ctrl.next() => {
                    let Some((verb, _)) = command? else {
                        self.quit = true;
                        break "";
                    };
                    match verb.as_str() {
                        "ABOR" => {
                            connection.log("aborted", &path);
                            break "426 Transfer aborted.\r\n226 Abort successful.";
                        }
                        "QUIT" => {
                            self.quit = true;
                            break "221 Goodbye.";
                        }
                        "NOOP" => ctrl.reply(OK).await?,
                        "STAT" => ctrl.reply("213 Transfer in progress.").await?,
                        _ => ctrl.reply("503 Transfer in progress.").await?,
                    }
                }
            }
        };
        connection.activity("idle", &self.cwd, None);
        Ok(result.into())
    }
}
