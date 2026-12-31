use crate::config::{valid_component, Account, Profile, Rights};
use cap_std::{ambient_authority, fs::{Dir, Metadata, OpenOptions}};
use chrono::{DateTime, Utc};
use std::{
    fs::{File, FileTimes},
    io::{self, ErrorKind, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::Arc,
};

fn denied() -> io::Error {
    ErrorKind::PermissionDenied.into()
}

pub fn normalize(cwd: &str, input: &str) -> io::Result<String> {
    let mut parts = Vec::new();
    if !input.starts_with(['/', '\\']) {
        parts.extend(cwd.split('/').filter(|p| !p.is_empty()));
    }
    for part in input.split(['/', '\\']) {
        match part {
            "" | "." => (),
            ".." => { parts.pop(); }
            s if valid_component(s) => parts.push(s),
            _ => return Err(denied()),
        }
    }
    Ok(format!("/{}", parts.join("/")))
}

struct Mount {
    name: String,
    dir: Dir,
    rights: Rights,
}

#[derive(Clone)]
pub struct Home(Arc<Vec<Mount>>);

struct Local<'a> {
    mount: &'a Mount,
    path: PathBuf,
}

impl Local<'_> {
    fn is_root(&self) -> bool {
        self.path == Path::new(".")
    }

    fn metadata(&self) -> io::Result<Metadata> {
        self.mount.dir.metadata(&self.path)
    }

    fn require(&self, permitted: bool) -> io::Result<()> {
        if !permitted || self.is_root() {
            return Err(denied());
        }
        Ok(())
    }
}

pub enum Mutation {
    Mkdir,
    RemoveFile,
    RemoveDir,
    RenameFrom,
    RenameTo(String),
    SetTime(DateTime<Utc>),
}

pub struct Entry {
    name: String,
    is_dir: bool,
    pub size: u64,
    pub modified: Option<DateTime<Utc>>,
    rights: Rights,
}

impl Entry {
    fn folder(name: String, rights: Rights) -> Self {
        Self { name, rights, is_dir: true, size: 0, modified: None }
    }

    fn from_meta(name: String, metadata: Metadata, rights: Rights) -> Self {
        Self {
            name,
            is_dir: metadata.is_dir(),
            size: metadata.len(),
            modified: metadata.modified().ok().map(|v| v.into_std().into()),
            rights,
        }
    }

    pub fn is_file(&self) -> bool {
        !self.is_dir
    }

    pub fn facts(&self, name: &str, selected: &[String]) -> String {
        use std::fmt::Write;
        let mut result = String::new();
        let mut perm = String::new();
        let r = self.rights;
        if self.is_dir {
            perm.push('e');
            if r.list { perm.push('l'); }
            if r.upload { perm.push('c'); }
            if r.mkdir { perm.push('m'); }
            if r.delete { perm.push('p'); }
        } else {
            if r.download { perm.push('r'); }
            if r.upload && r.overwrite { perm.push_str("aw"); }
        }
        if r.rename { perm.push('f'); }
        if r.delete { perm.push('d'); }
        for key in selected {
            match key.as_str() {
                "type" => result.push_str(if self.is_dir { "type=dir;" } else { "type=file;" }),
                "perm" => { let _ = write!(result, "perm={perm};"); }
                "size" if !self.is_dir => { let _ = write!(result, "size={};", self.size); }
                "modify" => if let Some(t) = self.modified {
                    let _ = write!(result, "modify={};", t.format("%Y%m%d%H%M%S"));
                },
                _ => (),
            }
        }
        format!("{result} {name}")
    }

    fn long(&self) -> String {
        let r = self.rights;
        let read = if self.is_dir { r.list } else { r.download };
        let write = if self.is_dir { r.upload || r.mkdir } else { r.upload && r.overwrite };
        let stamp = self.modified.map(|t| {
            let delta = Utc::now().signed_duration_since(t).num_days();
            let pattern = if (0..180).contains(&delta) { "%b %e %H:%M" } else { "%b %e  %Y" };
            t.format(pattern).to_string()
        }).unwrap_or_else(|| Utc::now().format("%b %e %H:%M").to_string());
        format!("{}{}{}{}------ 1 ftp ftp {:>12} {} {}",
            if self.is_dir { 'd' } else { '-' },
            if read { 'r' } else { '-' },
            if write { 'w' } else { '-' },
            if self.is_dir { 'x' } else { '-' }, self.size, stamp, self.name)
    }
}

impl Home {
    pub fn open(user: &Account, profile: &Profile) -> io::Result<Self> {
        let mounts = user.grants.iter().map(|grant| {
            let share = profile.shares.iter().find(|s| s.id == grant.share_id)
                .ok_or(ErrorKind::NotFound)?;
            Ok(Mount {
                name: share.name.clone(),
                dir: Dir::open_ambient_dir(&share.path, ambient_authority())?,
                rights: grant.rights,
            })
        }).collect::<io::Result<Vec<_>>>()?;
        Ok(Self(Arc::new(mounts)))
    }

    // A single share is the home itself. Multiple shares get a virtual parent.
    fn resolve(&self, path: &str) -> io::Result<Option<Local<'_>>> {
        let relative = path.trim_start_matches('/');
        let (mount, rest) = if self.0.len() == 1 {
            (&self.0[0], relative)
        } else if relative.is_empty() {
            return Ok(None);
        } else {
            let (name, rest) = relative.split_once('/').unwrap_or((relative, ""));
            let mount = self.0.iter().find(|m| m.name.to_lowercase() == name.to_lowercase())
                .ok_or(ErrorKind::NotFound)?;
            (mount, rest)
        };
        let path = if rest.is_empty() { PathBuf::from(".") } else { PathBuf::from(rest) };
        Ok(Some(Local { mount, path }))
    }

    fn local(&self, path: &str) -> io::Result<Local<'_>> {
        self.resolve(path)?.ok_or_else(denied)
    }

    pub fn enter(&self, path: &str) -> io::Result<()> {
        if let Some(local) = self.resolve(path)? {
            if !local.metadata()?.is_dir() {
                return Err(ErrorKind::NotADirectory.into());
            }
        }
        Ok(())
    }

    pub fn stat(&self, path: &str) -> io::Result<Entry> {
        match self.resolve(path)? {
            None => Ok(Entry::folder("/".into(), Rights::READ_ONLY)),
            Some(local) => {
                let rights = local.mount.rights;
                if !rights.list && !rights.download { return Err(denied()); }
                Ok(Entry::from_meta(path.to_owned(), local.metadata()?, rights))
            }
        }
    }

    pub fn list(&self, path: &str, command: &str, facts: &[String]) -> io::Result<Vec<u8>> {
        let mut entries = Vec::new();
        if let Some(local) = self.resolve(path)? {
            let rights = local.mount.rights;
            let meta = local.metadata()?;
            if !rights.list {
                return if meta.is_dir() && rights.upload { Ok(Vec::new()) } else { Err(denied()) };
            }
            if meta.is_dir() {
                for item in local.mount.dir.read_dir(&local.path)? {
                    let item = item?;
                    let name = item.file_name().to_string_lossy().into_owned();
                    if !valid_component(&name) || item.file_type()?.is_symlink() {
                        continue;
                    }
                    let Ok(meta) = item.metadata() else { continue };
                    entries.push(Entry::from_meta(name, meta, rights));
                }
            } else if command == "MLSD" {
                return Err(ErrorKind::NotADirectory.into());
            } else {
                let name = path.rsplit('/').next().unwrap().to_owned();
                entries.push(Entry::from_meta(name, meta, rights));
            }
        } else {
            for m in self.0.iter() {
                entries.push(Entry::folder(m.name.clone(), m.rights));
            }
        }
        entries.sort_by_cached_key(|e| (!e.is_dir, e.name.to_lowercase()));
        let mut body = String::new();
        for entry in entries {
            match command {
                "MLSD" => body.push_str(&entry.facts(&entry.name, facts)),
                "NLST" => body.push_str(&entry.name),
                _ => body.push_str(&entry.long()),
            }
            body.push_str("\r\n");
        }
        Ok(body.into_bytes())
    }

    pub fn read(&self, path: &str, offset: u64) -> io::Result<(File, u64)> {
        let local = self.local(path)?;
        local.require(local.mount.rights.download)?;
        let mut file = local.mount.dir.open(&local.path)?.into_std();
        let meta = file.metadata()?;
        if !meta.is_file() || offset > meta.len() {
            return Err(ErrorKind::InvalidInput.into());
        }
        file.seek(SeekFrom::Start(offset))?;
        Ok((file, meta.len() - offset))
    }

    pub fn writer(&self, path: &str, command: &str, offset: u64) -> io::Result<Upload> {
        let local = self.local(path)?;
        let r = local.mount.rights;
        local.require(r.upload)?;
        let exists = match local.metadata() {
            Ok(m) => {
                if command == "STOU" || !m.is_file() || !r.overwrite || offset > m.len() {
                    return Err(denied());
                }
                true
            }
            Err(e) if e.kind() == ErrorKind::NotFound && offset == 0 => false,
            Err(e) => return Err(e),
        };
        let parent = local.mount.dir.open_dir(local.path.parent()
            .filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new(".")))?;
        Ok(Upload {
            directory: parent,
            filename: PathBuf::from(local.path.file_name().unwrap()),
            exists, append: command == "APPE", offset,
        })
    }

    pub fn change(&self, path: &str, mutation: Mutation) -> io::Result<()> {
        let local = self.local(path)?;
        let rights = local.mount.rights;
        let dir = &local.mount.dir;
        match mutation {
            Mutation::Mkdir => {
                local.require(rights.mkdir)?;
                dir.create_dir(&local.path)
            }
            Mutation::RemoveFile => {
                local.require(rights.delete)?;
                dir.remove_file(&local.path)
            }
            Mutation::RemoveDir => {
                local.require(rights.delete)?;
                dir.remove_dir(&local.path)
            }
            Mutation::RenameFrom => {
                local.require(rights.rename)?;
                local.metadata().map(|_| ())
            }
            Mutation::RenameTo(old_path) => {
                let from = self.local(&old_path)?;
                from.require(from.mount.rights.rename)?;
                local.require(rights.rename && std::ptr::eq(from.mount, local.mount))?;
                if !rights.overwrite && dir.try_exists(&local.path)? {
                    return Err(denied());
                }
                dir.rename(&from.path, dir, &local.path)
            }
            Mutation::SetTime(time) => {
                local.require(rights.overwrite && rights.upload)?;
                let file = dir.open_with(&local.path, OpenOptions::new().write(true))?.into_std();
                file.set_times(FileTimes::new().set_modified(time.into()))
            }
        }
    }
}

pub struct Upload {
    directory: Dir,
    filename: PathBuf,
    exists: bool,
    append: bool,
    offset: u64,
}

impl Upload {
    pub fn offset(&self) -> u64 {
        self.offset
    }

    // Opening a data socket can fail. Touch the destination only after it succeeds.
    pub fn open(self) -> io::Result<File> {
        let mut opts = OpenOptions::new();
        opts.write(true).create_new(!self.exists).append(self.append)
            .truncate(!self.append && self.offset == 0);
        let mut file = self.directory.open_with(&self.filename, &opts)?.into_std();
        if self.offset != 0 {
            file.seek(SeekFrom::Start(self.offset))?;
        }
        Ok(file)
    }
}
