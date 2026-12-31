use argon2::{
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use ipnet::IpNet;
use rand_core::OsRng;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    io::{self, Write},
    net::{IpAddr, Ipv4Addr},
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Encryption {
    Plain,
    Optional,
    Required,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Network {
    pub host: IpAddr,
    pub port: u16,
    pub passive_start: u16,
    pub passive_end: u16,
    pub public_ip: Option<Ipv4Addr>,
    pub active_mode: bool,
    pub idle_seconds: u32,
    pub max_connections: u32,
    pub encryption: Encryption,
    pub certificate: PathBuf,
    pub private_key: PathBuf,
    pub allow: Vec<String>,
    pub deny: Vec<String>,
}

impl Default for Network {
    fn default() -> Self {
        Self {
            host: IpAddr::V4(Ipv4Addr::LOCALHOST),
            port: 21,
            passive_start: 50000,
            passive_end: 50100,
            public_ip: None,
            active_mode: false,
            idle_seconds: 300,
            max_connections: 32,
            encryption: Encryption::Plain,
            certificate: PathBuf::new(),
            private_key: PathBuf::new(),
            allow: Vec::new(),
            deny: Vec::new(),
        }
    }
}

pub fn networks(values: &[String]) -> Result<Vec<IpNet>, String> {
    values.iter().map(|s| {
        s.parse::<IpNet>()
            .or_else(|_| s.parse::<IpAddr>().map(IpNet::from))
            .map_err(|_| format!("badNetwork|{s}"))
    }).collect()
}

impl Network {
    pub fn validate(&self) -> Result<(), String> {
        if self.port == 0 || self.passive_start == 0 || self.passive_start > self.passive_end
            || (self.passive_start..=self.passive_end).contains(&self.port)
        {
            return Err("badPorts".into());
        }
        if self.max_connections == 0 || self.idle_seconds == 0 {
            return Err("badLimit".into());
        }
        networks(&self.allow)?;
        networks(&self.deny)?;
        Ok(())
    }
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preferences {
    pub start_server: bool,
    pub close_to_tray: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self { start_server: false, close_to_tray: true }
    }
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Share {
    pub id: u64,
    pub name: String,
    pub path: PathBuf,
}

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq)]
pub struct Rights {
    pub list: bool,
    pub download: bool,
    pub upload: bool,
    pub overwrite: bool,
    pub mkdir: bool,
    pub rename: bool,
    pub delete: bool,
}

impl Rights {
    pub const READ_ONLY: Self = Self {
        list: true, download: true, upload: false, overwrite: false,
        mkdir: false, rename: false, delete: false,
    };
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Grant {
    pub share_id: u64,
    pub rights: Rights,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub id: u64,
    pub name: String,
    pub enabled: bool,
    pub anonymous: bool,
    pub grants: Vec<Grant>,
    pub max_sessions: u32,
    pub upload_kib: u32,
    pub download_kib: u32,
}

#[derive(Clone, Default, Deserialize, Serialize)]
pub struct Profile {
    pub network: Network,
    pub preferences: Preferences,
    pub shares: Vec<Share>,
    pub users: Vec<Account>,
}

// Only Profile goes through the desktop IPC channel.
#[derive(Clone, Default, Deserialize, Serialize)]
pub struct Config {
    pub profile: Profile,
    passwords: BTreeMap<u64, String>,
    last_id: u64,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Change {
    Network { value: Network },
    Preferences { value: Preferences },
    Share { value: Share },
    RemoveShare { id: u64 },
    User { value: Account, password: String },
    RemoveUser { id: u64 },
    Enable { id: u64, enabled: bool },
}

pub fn valid_component(s: &str) -> bool {
    if s.is_empty() || s.ends_with(['.', ' '])
        || s.chars().any(|c| c.is_control() || r#"\/:*?"<>|"#.contains(c))
    {
        return false;
    }
    let stem = s.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
    !matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
        && !["COM", "LPT"].iter().any(|prefix| {
            stem.strip_prefix(*prefix).is_some_and(|n| {
                n.chars().count() == 1 && "123456789¹²³".contains(n)
            })
        })
}

impl Config {
    pub fn load(path: &Path) -> io::Result<Self> {
        match fs::read(path) {
            Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e),
        }
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        fs::create_dir_all(path.parent().unwrap())?;
        let staging = path.with_extension("new");
        let mut file = fs::File::create(&staging)?;
        file.write_all(&serde_json::to_vec_pretty(self)?)?;
        file.sync_all()?;
        drop(file);
        fs::rename(staging, path)
    }

    pub fn authenticate(&self, login: &str, password: &str) -> Option<Account> {
        let account = self.profile.users.iter().find(|a| {
            a.enabled && (a.name.to_lowercase() == login.to_lowercase()
                || (a.anonymous && login.eq_ignore_ascii_case("ftp")))
        })?;
        if !account.anonymous {
            let hash = PasswordHash::new(self.passwords.get(&account.id)?).ok()?;
            Argon2::default().verify_password(password.as_bytes(), &hash).ok()?;
        }
        Some(account.clone())
    }

    fn allocate(&mut self) -> u64 {
        self.last_id += 1;
        self.last_id
    }

    // Return the accounts whose existing FTP sessions need to close.
    pub fn apply(&mut self, change: Change) -> Result<Vec<u64>, String> {
        let mut affected = Vec::new();
        match change {
            Change::Network { value } => {
                value.validate()?;
                crate::ftp::tls_acceptor(&value)?;
                self.profile.network = value;
            }
            Change::Preferences { value } => self.profile.preferences = value,
            Change::Share { mut value } => {
                value.name = value.name.trim().to_owned();
                if !valid_component(&value.name) {
                    return Err("badShare".into());
                }
                if !value.path.is_absolute() || !value.path.is_dir() {
                    return Err("missingFolder".into());
                }
                if self.profile.shares.iter().any(|s| {
                    s.id != value.id && s.name.to_lowercase() == value.name.to_lowercase()
                }) {
                    return Err("duplicateShare".into());
                }
                if value.id == 0 {
                    value.id = self.allocate();
                    self.profile.shares.push(value);
                } else {
                    affected = self.share_users(value.id);
                    let old = self.profile.shares.iter_mut().find(|s| s.id == value.id)
                        .ok_or("missingShare")?;
                    *old = value;
                }
            }
            Change::RemoveShare { id } => {
                if !self.share_users(id).is_empty() {
                    return Err("shareInUse".into());
                }
                self.profile.shares.retain(|s| s.id != id);
            }
            Change::User { mut value, password } => {
                if value.anonymous {
                    value.name = "anonymous".to_owned();
                    for grant in &mut value.grants {
                        grant.rights = Rights::READ_ONLY;
                    }
                } else {
                    value.name = value.name.trim().to_owned();
                    if value.name.is_empty() || value.name.chars().any(char::is_control)
                        || matches!(value.name.to_ascii_lowercase().as_str(), "anonymous" | "ftp")
                    {
                        return Err("badUsername".into());
                    }
                }
                if self.profile.users.iter().any(|u| {
                    u.id != value.id && u.name.to_lowercase() == value.name.to_lowercase()
                }) {
                    return Err("duplicateUser".into());
                }
                let mut ids = HashSet::new();
                if value.grants.is_empty() || value.grants.iter().any(|g| {
                    !ids.insert(g.share_id)
                        || !self.profile.shares.iter().any(|s| s.id == g.share_id)
                }) {
                    return Err("chooseShare".into());
                }
                let fresh = value.id == 0;
                if fresh {
                    value.id = self.allocate();
                }
                if value.anonymous {
                    self.passwords.remove(&value.id);
                } else if !password.is_empty() {
                    let salt = SaltString::generate(&mut OsRng);
                    let hash = Argon2::default().hash_password(password.as_bytes(), &salt)
                        .map_err(|_| "passwordError")?;
                    self.passwords.insert(value.id, hash.to_string());
                } else if !self.passwords.contains_key(&value.id) {
                    return Err("passwordRequired".into());
                }
                if fresh {
                    self.profile.users.push(value);
                } else {
                    affected.push(value.id);
                    let old = self.profile.users.iter_mut().find(|a| a.id == value.id)
                        .ok_or("missingUser")?;
                    *old = value;
                }
            }
            Change::RemoveUser { id } => {
                affected.push(id);
                self.profile.users.retain(|a| a.id != id);
                self.passwords.remove(&id);
            }
            Change::Enable { id, enabled } => {
                if !enabled {
                    affected.push(id);
                }
                self.profile.users.iter_mut().find(|a| a.id == id)
                    .ok_or("missingUser")?.enabled = enabled;
            }
        }
        Ok(affected)
    }

    fn share_users(&self, id: u64) -> Vec<u64> {
        self.profile.users.iter()
            .filter(|a| a.grants.iter().any(|g| g.share_id == id))
            .map(|a| a.id)
            .collect()
    }
}
