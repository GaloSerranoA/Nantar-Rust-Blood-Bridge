use nantar_rust_core::{ADAPTERS, br_v1_engine_free, br_v1_engine_new, br_v1_engine_query};
use std::hint::black_box;
use std::time::{Duration, Instant};

const SAMPLES: usize = 15;

fn time_batch(count: u32, mut call: impl FnMut()) -> Duration {
    let start = Instant::now();
    for _ in 0..count {
        call();
    }
    start.elapsed() / count
}

fn sample(name: &str, cfg: &[u8], input: &[u8], count: u32) {
    let adapter = ADAPTERS.iter().find(|a| a.name == name).unwrap();
    let mut native = (adapter.open)(cfg).unwrap();
    let expected = native.query(input).unwrap();
    let mut out = vec![0u8; expected.len()];
    let mut id = 0;
    // SAFETY: names/config are borrowed and the handle output is a separate local.
    let rc =
        unsafe { br_v1_engine_new(name.as_ptr(), name.len(), cfg.as_ptr(), cfg.len(), &mut id) };
    assert_eq!(rc, 0);
    let mut n = 0;
    let mut query = |dest: &mut [u8]| {
        // SAFETY: the inputs remain live and outputs are separate throughout.
        let status = unsafe {
            br_v1_engine_query(
                id,
                input.as_ptr(),
                input.len(),
                dest.as_mut_ptr(),
                dest.len(),
                &mut n,
            )
        };
        assert_eq!(status, 0);
        assert_eq!(n as usize, dest.len());
    };
    query(&mut out);
    assert_eq!(expected, out);
    let mut direct = [Duration::ZERO; SAMPLES];
    let mut bridge = [Duration::ZERO; SAMPLES];
    for i in 0..SAMPLES {
        // Alternate order so each path gets both the first and second slot.
        let direct_call = || {
            black_box(native.query(black_box(input)).unwrap());
        };
        let bridge_call = || query(black_box(&mut out));
        if i % 2 == 0 {
            direct[i] = time_batch(count, direct_call);
            bridge[i] = time_batch(count, bridge_call);
        } else {
            bridge[i] = time_batch(count, bridge_call);
            direct[i] = time_batch(count, direct_call);
        }
        assert_eq!(expected, out);
    }
    direct.sort_unstable();
    bridge.sort_unstable();
    // SAFETY: the handle is live and no query is in flight.
    assert_eq!(unsafe { br_v1_engine_free(id) }, 0);
    println!(
        "{name}: {SAMPLES} × {count} calls, {} bytes, direct adapter {:?}, C ABI {:?} median per call",
        input.len(),
        direct[SAMPLES / 2],
        bridge[SAMPLES / 2],
    );
}

fn main() {
    sample(
        "rust-ast",
        b"",
        include_bytes!("../../rust-bridge/src/registry.rs"),
        8,
    );
    sample("js-compat", b"upper", b"Rust + Blood", 16_384);
    sample("blood-base64", b"", &[0x42; 4096], 8192);
}
