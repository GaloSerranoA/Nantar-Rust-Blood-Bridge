use nantar_bridge::*;
use std::mem::{align_of, offset_of, size_of};
use std::sync::{
    Barrier,
    atomic::{AtomicUsize, Ordering},
};
use std::thread;

static START: Barrier = Barrier::new(2);
static DONE: Barrier = Barrier::new(2);
static DROPS: AtomicUsize = AtomicUsize::new(0);

struct Counter {
    calls: u64,
    mode: Vec<u8>,
}

impl Engine for Counter {
    fn query(&mut self, bytes: &[u8]) -> Result<Vec<u8>> {
        self.calls += 1;
        match bytes {
            b"panic" => panic!("deliberate query panic"),
            b"block" => {
                START.wait();
                DONE.wait();
            }
            b"error" => return Err(Error::input("β".repeat(999))),
            _ => {}
        }
        let mut result = self.calls.to_le_bytes().to_vec();
        result.extend_from_slice(bytes);
        Ok(result)
    }
}

impl Drop for Counter {
    fn drop(&mut self) {
        if self.mode == b"tracked" {
            DROPS.fetch_add(1, Ordering::SeqCst);
        }
        assert_ne!(self.mode, b"panic-on-drop", "deliberate destructor panic");
    }
}

fn open(config: &[u8]) -> Result<Box<dyn Engine>> {
    assert_ne!(config, b"panic-on-open", "deliberate constructor panic");
    Ok(Box::new(Counter {
        calls: 0,
        mode: config.to_vec(),
    }))
}

export_bridge!(&[Adapter {
    name: "counter",
    description: "counts calls",
    open
}]);

fn create(config: &[u8]) -> (i32, u64) {
    let mut id = u64::MAX;
    // SAFETY: two live inputs and independent u64 output.
    let status = unsafe {
        br_v1_engine_new(
            b"counter".as_ptr(),
            7,
            config.as_ptr(),
            config.len(),
            &mut id,
        )
    };
    (status, id)
}

fn query(id: u64, data: &[u8], out: &mut [u8]) -> (i32, u64) {
    let mut len = u64::MAX;
    // SAFETY: borrow rules ensure disjoint output and scalar count.
    let status = unsafe {
        br_v1_engine_query(
            id,
            data.as_ptr(),
            data.len(),
            out.as_mut_ptr(),
            out.len(),
            &mut len,
        )
    };
    (status, len)
}

fn close(id: u64) -> i32 {
    // SAFETY: all integer IDs, including invalid ones, are checked by the registry.
    unsafe { br_v1_engine_free(id) }
}

fn message() -> String {
    let mut bytes = vec![0; BR_V1_MAX_MESSAGE as usize];
    let mut len = 0;
    // SAFETY: exclusive initialized outputs.
    let rc = unsafe { br_v1_last_error(bytes.as_mut_ptr(), bytes.len(), &mut len) };
    assert_eq!(rc, BR_V1_OK);
    bytes.truncate(len as usize);
    String::from_utf8(bytes).unwrap()
}

#[test]
fn layout_matches_c_and_blood() {
    const {
        assert!(size_of::<BrV1Info>() == 24);
        assert!(align_of::<BrV1Info>() == 8);
        assert!(offset_of!(BrV1Info, version) == 0);
        assert!(offset_of!(BrV1Info, struct_size) == 4);
        assert!(offset_of!(BrV1Info, max_input) == 8);
        assert!(offset_of!(BrV1Info, max_output) == 16);
    }
    let mut info = BrV1Info::default();
    // SAFETY: exclusive output with the asserted ABI.
    assert_eq!(unsafe { br_v1_info(&mut info) }, 0);
    assert_eq!(info.version, BR_V1_VERSION);
    assert_eq!(info.struct_size, 24);
}

#[test]
fn short_buffer_never_executes_a_mutation_twice() {
    let (rc, id) = create(b"tracked");
    assert_eq!(rc, 0);
    assert_ne!(id, 0);
    let original = b"xy\0";
    let mut request = original.to_vec();
    let mut small = [0xaa; 10];
    assert_eq!(query(id, &request, &mut small), (BR_V1_SMALL, 11));
    assert_eq!(small, [0xaa; 10]);
    request[0] = b'z';
    let mut out = [0; 11];
    assert_eq!(query(id, &request, &mut out), (BR_V1_PENDING, 0));
    assert_eq!(query(id, original, &mut []), (BR_V1_SMALL, 11));
    assert_eq!(query(id, original, &mut out), (0, 11));
    assert_eq!(out, *b"\x01\0\0\0\0\0\0\0xy\0");
    assert_eq!(query(id, b"2", &mut []), (BR_V1_SMALL, 9));
    // SAFETY: a live integer ID, no pointers.
    assert_eq!(unsafe { br_v1_engine_discard(id) }, 0);
    assert_eq!(query(id, b"3", &mut out), (0, 9));
    assert_eq!(out[0], 3);
    assert_eq!(close(id), 0);
    assert_eq!(close(id), BR_V1_HANDLE);
    assert_eq!(query(id, b"", &mut out), (BR_V1_HANDLE, 0));
    assert_eq!(DROPS.load(Ordering::SeqCst), 1);
}

#[test]
fn no_panics_cross_the_boundary_or_leave_live_dangling_handles() {
    assert_eq!(create(b"panic-on-open"), (BR_V1_PANIC, 0));
    let (_, id) = create(b"");
    assert_eq!(query(id, b"panic", &mut []), (BR_V1_PANIC, 0));
    assert!(message().contains("panicked"));
    assert_eq!(query(id, b"", &mut []), (BR_V1_PANIC, 0));
    assert_eq!(close(id), 0);
    let (_, id) = create(b"panic-on-drop");
    assert_eq!(close(id), BR_V1_PANIC);
    assert_eq!(close(id), BR_V1_HANDLE);
    let (_, id) = create(b"");
    assert_eq!(query(id, b"ok", &mut [0; 10]), (0, 10));
    assert_eq!(close(id), 0);
}

#[test]
fn busy_handle_does_not_block_unrelated_work_or_lose_state() {
    let (_, id) = create(b"");
    let other = thread::spawn(move || query(id, b"block", &mut [0; 13]));
    START.wait();
    let during = query(id, b"", &mut []);
    let free = close(id);
    let (_, second) = create(b"");
    let ok = query(second, b"", &mut [0; 8]);
    DONE.wait();
    assert_eq!(other.join().unwrap(), (0, 13));
    assert_eq!(during, (BR_V1_BUSY, 0));
    assert_eq!(free, BR_V1_BUSY);
    assert_eq!(ok, (0, 8));
    assert_eq!(close(second), 0);
    assert_eq!(close(id), 0);
}

#[test]
fn last_error_is_thread_local_and_truncated_only_between_characters() {
    let (_, id) = create(b"");
    assert_eq!(query(id, b"error", &mut []), (BR_V1_INPUT, 0));
    thread::spawn(|| {
        assert_eq!(close(0), BR_V1_HANDLE);
        assert!(message().contains("closed"));
    })
    .join()
    .unwrap();
    assert_eq!(message(), "β".repeat(BR_V1_MAX_MESSAGE as usize / 2));
    assert_eq!(message(), "β".repeat(BR_V1_MAX_MESSAGE as usize / 2));
    assert_eq!(query(id, b"abc", &mut []), (BR_V1_SMALL, 11));
    assert_eq!(message(), "");
    assert_eq!(query(id, b"x", &mut []), (BR_V1_PENDING, 0));
    assert!(message().contains("pending"));
    assert_eq!(close(id), 0);
    assert_eq!(message(), "");
}

#[test]
fn stale_ids_stay_invalid_after_concurrent_allocations() {
    let handles: Vec<_> = (0..8)
        .map(|_| {
            thread::spawn(|| {
                (0..128)
                    .map(|_| {
                        let (rc, id) = create(b"");
                        assert_eq!(rc, 0);
                        assert_eq!(query(id, b"123", &mut [0; 11]), (0, 11));
                        assert_eq!(close(id), 0);
                        id
                    })
                    .collect::<Vec<_>>()
            })
        })
        .collect();
    let mut ids: Vec<_> = handles
        .into_iter()
        .flat_map(|h| h.join().unwrap())
        .collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), 1024);
    for id in ids {
        assert_eq!(close(id), BR_V1_HANDLE);
    }
}
