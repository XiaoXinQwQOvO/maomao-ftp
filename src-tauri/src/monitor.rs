use crate::config::Account;
use chrono::Utc;
use parking_lot::Mutex;
use serde::Serialize;
use std::{collections::{BTreeMap, VecDeque}, net::SocketAddr, sync::Arc, time::Instant};
use tokio_util::sync::CancellationToken;

pub type SharedMonitor = Arc<Mutex<Monitor>>;

#[derive(Serialize, Clone, Copy, Default)]
pub struct Traffic {
    pub received: u64,
    pub sent: u64,
}

impl Traffic {
    fn rate(self, last: Self, elapsed: f64) -> Self {
        Self {
            received: ((self.received - last.received) as f64 / elapsed).round() as u64,
            sent: ((self.sent - last.sent) as f64 / elapsed).round() as u64,
        }
    }
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    id: u64,
    peer: String,
    account_id: Option<u64>,
    user: String,
    opened_at: i64,
    secure: bool,
    activity: &'static str,
    path: String,
    transferred: u64,
    size: Option<u64>,
    totals: Traffic,
    speed: Traffic,
    #[serde(skip)]
    previous: Traffic,
    #[serde(skip)]
    cancel: CancellationToken,
}

#[derive(Clone, Serialize)]
pub struct Event {
    id: u64,
    time: i64,
    kind: &'static str,
    user: String,
    peer: String,
    detail: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    running: bool,
    started_at: Option<i64>,
    sessions: Vec<Session>,
    totals: Traffic,
    series: VecDeque<Traffic>,
    events: Vec<Event>,
}

#[derive(Default)]
pub struct Monitor {
    started_at: Option<i64>,
    next_id: u64,
    sessions: BTreeMap<u64, Session>,
    events: VecDeque<Event>,
    totals: Traffic,
    previous: Traffic,
    sampled: Option<Instant>,
    series: VecDeque<Traffic>,
}

impl Monitor {
    pub fn start(&mut self, address: String) {
        self.started_at = Some(Utc::now().timestamp_millis());
        self.totals = Traffic::default();
        self.previous = Traffic::default();
        self.series.clear();
        self.sampled = Some(Instant::now());
        self.log(0, "started", address);
    }

    pub fn stop(&mut self) {
        self.started_at = None;
        self.log(0, "stopped", "");
    }

    pub fn sample(&mut self) {
        let now = Instant::now();
        if let Some(last) = self.sampled.replace(now) {
            let seconds = now.duration_since(last).as_secs_f64();
            if self.series.len() == 60 {
                self.series.pop_front();
            }
            self.series.push_back(self.totals.rate(self.previous, seconds));
            self.previous = self.totals;
            for session in self.sessions.values_mut() {
                session.speed = session.totals.rate(session.previous, seconds);
                session.previous = session.totals;
            }
        }
    }

    pub fn snapshot(&self, after: u64) -> Snapshot {
        Snapshot {
            running: self.started_at.is_some(),
            started_at: self.started_at,
            sessions: self.sessions.values().cloned().collect(),
            totals: self.totals,
            series: self.series.clone(),
            events: self.events.iter().rev().take_while(|e| e.id > after).cloned().collect(),
        }
    }

    pub fn log(&mut self, session: u64, kind: &'static str, detail: impl Into<String>) {
        self.next_id += 1;
        let current = self.sessions.get(&session);
        let event = Event {
            id: self.next_id,
            time: Utc::now().timestamp_millis(),
            kind,
            user: current.map(|s| s.user.clone()).unwrap_or_default(),
            peer: current.map(|s| s.peer.clone()).unwrap_or_default(),
            detail: detail.into(),
        };
        if self.events.len() == 500 {
            self.events.pop_front();
        }
        self.events.push_back(event);
    }

    pub fn disconnect(&mut self, id: u64) {
        if let Some(s) = self.sessions.get(&id) {
            s.cancel.cancel();
            self.log(id, "kicked", "");
        }
    }

    pub fn revoke(&mut self, ids: &[u64]) {
        for s in self.sessions.values() {
            if s.account_id.is_some_and(|id| ids.contains(&id)) {
                s.cancel.cancel();
            }
        }
    }
}

// Its drop closes the session in the UI on EOF, QUIT, timeout or cancellation.
pub struct Connection {
    monitor: SharedMonitor,
    id: u64,
}

impl Connection {
    pub fn open(monitor: SharedMonitor, peer: SocketAddr, cancel: CancellationToken) -> Self {
        let mut m = monitor.lock();
        m.next_id += 1;
        let id = m.next_id;
        m.sessions.insert(id, Session {
            id,
            peer: peer.to_string(),
            account_id: None,
            user: String::new(),
            opened_at: Utc::now().timestamp_millis(),
            secure: false,
            activity: "login",
            path: String::new(),
            transferred: 0,
            size: None,
            totals: Traffic::default(),
            speed: Traffic::default(),
            previous: Traffic::default(),
            cancel,
        });
        m.log(id, "connected", "");
        drop(m);
        Self { monitor, id }
    }

    pub fn log(&self, kind: &'static str, detail: impl Into<String>) {
        self.monitor.lock().log(self.id, kind, detail);
    }

    pub fn secure(&self) {
        self.monitor.lock().sessions.get_mut(&self.id).unwrap().secure = true;
    }

    pub fn login(&self, user: &Account) -> bool {
        let mut monitor = self.monitor.lock();
        if user.max_sessions > 0 && monitor.sessions.values()
            .filter(|s| s.account_id == Some(user.id)).count() >= user.max_sessions as usize
        {
            return false;
        }
        let session = monitor.sessions.get_mut(&self.id).unwrap();
        session.account_id = Some(user.id);
        session.user = user.name.clone();
        session.activity = "idle";
        session.path = "/".into();
        monitor.log(self.id, "login", "");
        true
    }

    pub fn logout(&self) {
        let mut monitor = self.monitor.lock();
        let session = monitor.sessions.get_mut(&self.id).unwrap();
        session.account_id = None;
        session.user.clear();
        session.activity = "login";
        session.path.clear();
    }

    pub fn activity(&self, activity: &'static str, path: &str, size: Option<u64>) {
        let mut monitor = self.monitor.lock();
        let session = monitor.sessions.get_mut(&self.id).unwrap();
        session.activity = activity;
        session.path = path.to_owned();
        session.transferred = 0;
        session.size = size;
    }

    pub fn count(&self, bytes: u64, incoming: bool) {
        let mut monitor = self.monitor.lock();
        let session = monitor.sessions.get_mut(&self.id).unwrap();
        session.transferred += bytes;
        if incoming {
            session.totals.received += bytes;
            monitor.totals.received += bytes;
        } else {
            session.totals.sent += bytes;
            monitor.totals.sent += bytes;
        }
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        let mut monitor = self.monitor.lock();
        monitor.log(self.id, "disconnected", "");
        monitor.sessions.remove(&self.id);
    }
}
