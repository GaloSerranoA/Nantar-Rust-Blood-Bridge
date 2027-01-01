use crate::*;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, TryLockError};

struct Pending {
    request: Vec<u8>,
    response: Vec<u8>,
}

struct Session {
    engine: Box<dyn Engine>,
    pending: Option<Pending>,
}

struct Handles {
    last: u64,
    live: BTreeMap<u64, Arc<Mutex<Session>>>,
}

pub struct Registry {
    adapters: &'static [Adapter],
    handles: Mutex<Handles>,
}

pub(crate) enum Delivery {
    Complete(Vec<u8>),
    Required(usize),
}

fn invalid_handle() -> Error {
    Error::new(BR_V1_HANDLE, "unknown or closed handle")
}

fn busy() -> Error {
    Error::new(BR_V1_BUSY, "handle is in use")
}

impl Registry {
    pub const fn new(adapters: &'static [Adapter]) -> Self {
        assert!(!adapters.is_empty(), "at least one adapter is required");
        let mut i = 0;
        while i < adapters.len() {
            let name = adapters[i].name.as_bytes();
            assert!(!name.is_empty(), "empty adapter name");
            let mut j = 0;
            while j < name.len() {
                let c = name[j];
                assert!(
                    c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b'.'),
                    "invalid adapter name"
                );
                j += 1;
            }
            let mut other = 0;
            while other < i {
                let candidate = adapters[other].name.as_bytes();
                if candidate.len() == name.len() {
                    let mut at = 0;
                    while at < name.len() && candidate[at] == name[at] {
                        at += 1;
                    }
                    assert!(at < name.len(), "duplicate adapter name");
                }
                other += 1;
            }
            i += 1;
        }
        Self {
            adapters,
            handles: Mutex::new(Handles {
                last: 0,
                live: BTreeMap::new(),
            }),
        }
    }

    pub(crate) fn catalog(&self) -> Result<Vec<u8>> {
        let mut text = String::new();
        for adapter in self.adapters {
            if adapter.description.contains(['\t', '\r', '\n', '\0']) {
                return Err(Error::config("invalid adapter description"));
            }
            text.push_str(adapter.name);
            text.push('\t');
            text.push_str(adapter.description);
            text.push('\n');
        }
        Ok(text.into_bytes())
    }

    pub(crate) fn open(&self, name: &[u8], config: &[u8]) -> Result<u64> {
        let adapter = self
            .adapters
            .iter()
            .find(|a| a.name.as_bytes() == name)
            .ok_or_else(|| Error::new(BR_V1_ADAPTER, "unknown adapter"))?;
        // Never run adapter code or a destructor with the registry locked.
        let session = Arc::new(Mutex::new(Session {
            engine: (adapter.open)(config)?,
            pending: None,
        }));
        let mut handles = self.handles.lock().expect("registry lock poisoned");
        let id = handles.last.checked_add(1).ok_or_else(Error::limit)?;
        handles.last = id;
        handles.live.insert(id, session);
        Ok(id)
    }

    fn with_session<T>(&self, id: u64, f: impl FnOnce(&mut Session) -> Result<T>) -> Result<T> {
        let entry = self
            .handles
            .lock()
            .expect("registry lock poisoned")
            .live
            .get(&id)
            .cloned()
            .ok_or_else(invalid_handle)?;
        let mut session = entry.try_lock().map_err(|err| match err {
            TryLockError::WouldBlock => busy(),
            TryLockError::Poisoned(_) => {
                Error::new(BR_V1_PANIC, "adapter panicked; close this handle")
            }
        })?;
        f(&mut session)
    }

    pub(crate) fn query(&self, id: u64, input: &[u8], cap: usize) -> Result<Delivery> {
        self.with_session(id, |session| {
            if let Some(last) = &session.pending {
                if last.request != input {
                    return Err(Error::new(
                        BR_V1_PENDING,
                        "retry the pending query or discard its result",
                    ));
                }
                if last.response.len() > cap {
                    return Ok(Delivery::Required(last.response.len()));
                }
                let prior = session.pending.take().expect("pending query");
                return Ok(Delivery::Complete(prior.response));
            }

            let response = session.engine.query(input)?;
            let size = response.len();
            if size > BR_V1_MAX_OUTPUT as usize {
                return Err(Error::limit());
            }
            if size > cap {
                // The ABI only lends the input. Keep our own copy until a matching retry.
                session.pending = Some(Pending {
                    request: input.to_vec(),
                    response,
                });
                return Ok(Delivery::Required(size));
            }
            Ok(Delivery::Complete(response))
        })
    }

    pub(crate) fn discard(&self, id: u64) -> Result<()> {
        self.with_session(id, |session| {
            session.pending = None;
            Ok(())
        })
    }

    pub(crate) fn close(&self, id: u64) -> Result<()> {
        let session = {
            let mut handles = self.handles.lock().expect("registry lock poisoned");
            let entry = handles.live.get(&id).ok_or_else(invalid_handle)?;
            // Only with_session can acquire a second Arc, under this same lock.
            if Arc::strong_count(entry) != 1 {
                return Err(busy());
            }
            handles.live.remove(&id).expect("registered session")
        };
        // Even a panicking destructor cannot leave a reusable, dangling handle.
        drop(session);
        Ok(())
    }
}
