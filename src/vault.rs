use crate::crypto::{self, Key, Record};
use std::{
    sync::{LazyLock, Mutex, MutexGuard},
    time::{Duration, Instant},
};

#[derive(Debug, thiserror::Error)]
#[error("Vault unavailable")]
pub struct Failure;
impl From<rusqlite::Error> for Failure {
    fn from(_: rusqlite::Error) -> Self {
        Failure
    }
}

pub const SAMPLES: [(&str, usize); 3] = [
    ("rfc6238-sha1", 20),
    ("rfc6238-sha256", 32),
    ("rfc6238-sha512", 64),
];
pub struct Unlocked {
    pub key: Key,
    pub records: Vec<Record>,
}
impl Unlocked {
    pub fn verify(&self) -> Result<(), Failure> {
        if self.records.len() != SAMPLES.len() {
            return Err(Failure);
        }
        for ((id, len), record) in SAMPLES.iter().zip(&self.records) {
            if crypto::open(&self.key, id, record)?.len() != *len {
                return Err(Failure);
            }
        }
        Ok(())
    }
}

const IDLE: Duration = Duration::from_secs(300);
#[derive(Default)]
pub struct Session {
    pub active: Option<Unlocked>,
    quick: Option<Unlocked>,
    pub quick_pending: bool,
    last: Option<Instant>,
    pub generation: u64,
    pub import_generation: u64,
    pub import: Option<crate::import::Batch>,
    pending: bool,
}
impl Session {
    fn clear(&mut self) {
        crate::clipboard::clear(None);
        self.import = None;
        self.active = None;
        self.quick = None;
        self.quick_pending = false;
        self.last = None;
        self.generation = self.generation.wrapping_add(1);
    }
    pub fn for_window(&self, label: &str) -> Option<&Unlocked> {
        match label {
            "main" => self.active.as_ref(),
            "quick" => self.active.as_ref().or(self.quick.as_ref()),
            _ => None,
        }
    }
    pub fn dismiss_quick(&mut self) {
        if self.quick.take().is_some() || self.quick_pending {
            self.quick_pending = false;
            self.last = None;
            self.generation = self.generation.wrapping_add(1);
        }
    }
    fn expire(&mut self) {
        if self.last.is_some_and(|t| t.elapsed() >= IDLE) {
            self.clear()
        }
    }
    pub fn touch(&mut self) {
        if self.active.is_some() || self.quick.is_some() {
            self.last = Some(Instant::now())
        }
    }
    pub fn begin(&mut self) -> Result<u64, Failure> {
        if self.active.is_some() || self.quick.is_some() || self.pending {
            return Err(Failure);
        }
        self.pending = true;
        Ok(self.generation)
    }
    pub fn finish(
        &mut self,
        ticket: u64,
        result: Result<Unlocked, Failure>,
    ) -> Result<(), Failure> {
        self.pending = false;
        if ticket != self.generation {
            return Err(Failure);
        }
        if std::mem::take(&mut self.quick_pending) {
            self.quick = Some(result?)
        } else {
            self.active = Some(result?)
        }

        self.touch();
        Ok(())
    }
}
static SESSION: LazyLock<Mutex<Session>> = LazyLock::new(Mutex::default);
pub fn session() -> MutexGuard<'static, Session> {
    let mut state = SESSION.lock().unwrap_or_else(|err| err.into_inner());
    state.expire();
    state
}
pub fn lock() {
    session().clear()
}
pub fn start_timer() {
    std::thread::spawn(|| loop {
        std::thread::sleep(Duration::from_secs(1));
        drop(session());
    });
}

#[test]
fn popup_unlock_is_scoped_and_cancellable() {
    let fixture = || Unlocked {
        key: Key::new(Box::new([0; 32])),
        records: vec![],
    };
    let mut state = Session::default();
    let ticket = state.begin().unwrap();
    state.quick_pending = true;
    state.finish(ticket, Ok(fixture())).unwrap();
    assert!(state.for_window("main").is_none());
    assert!(state.for_window("quick").is_some());
    state.dismiss_quick();
    assert!(state.for_window("quick").is_none());
    let ticket = state.begin().unwrap();
    state.quick_pending = true;
    state.dismiss_quick();
    assert!(state.finish(ticket, Ok(fixture())).is_err());
    let ticket = state.begin().unwrap();
    state.finish(ticket, Ok(fixture())).unwrap();
    state.dismiss_quick();
    assert!(state.for_window("main").is_some());
}
#[test]
fn lock_cancels_pending_unlock_and_idle_expires() {
    let fixture = || Unlocked {
        key: Key::new(Box::new([1; 32])),
        records: vec![],
    };
    let mut state = Session::default();
    let ticket = state.begin().unwrap();
    assert!(state.begin().is_err());
    state.clear();
    assert!(state.finish(ticket, Ok(fixture())).is_err());
    assert!(state.active.is_none());
    let ticket = state.begin().unwrap();
    state.finish(ticket, Ok(fixture())).unwrap();
    assert!(state.active.is_some());
    state.last = Some(Instant::now() - IDLE);
    state.expire();
    assert!(state.active.is_none());
}
