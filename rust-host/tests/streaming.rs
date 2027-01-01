use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD};
use nantar_blood_host::{Alphabet, Encoder, Write, encode};
use nantar_bridge::{BR_V1_LIMIT, BR_V1_MAX_INPUT, BR_V1_STATE};

#[test]
fn one_shot_and_streamed_bytes_match_independent_rust_encoder() {
    let data: Vec<u8> = (0..=255).cycle().take(4097).collect();
    for length in [0, 1, 2, 3, 4, 17, 191, 192, 193, 511, 3072, 4097] {
        let input = &data[..length];
        assert_eq!(encode(input).unwrap(), STANDARD.encode(input).as_bytes());
        for (mode, oracle) in [
            (Alphabet::Standard, &STANDARD),
            (Alphabet::Url, &URL_SAFE),
            (Alphabet::StandardNoPad, &STANDARD_NO_PAD),
            (Alphabet::UrlNoPad, &URL_SAFE_NO_PAD),
        ] {
            for chunk in [1, 2, 3, 4, 7, 96, 1024, 8192] {
                let mut enc = Encoder::new(mode).unwrap();
                let mut out = Vec::new();
                for part in input.chunks(chunk) {
                    out.extend(enc.update(part).unwrap());
                    assert!(enc.update(b"").unwrap().is_empty());
                }
                out.extend(enc.finish().unwrap());
                assert_eq!(
                    out,
                    oracle.encode(input).as_bytes(),
                    "{length} {mode:?} chunk {chunk}"
                );
                enc.close().unwrap();
            }
        }
    }
}

#[test]
fn short_updates_and_finalization_are_transactional() {
    let mut enc = Encoder::new(Alphabet::Standard).unwrap();
    assert_eq!(enc.update_into(b"a", &mut []).unwrap(), Write::Complete(0));
    let mut small = [0xa5; 3];
    assert_eq!(
        enc.update_into(b"bcd", &mut small).unwrap(),
        Write::Required(4)
    );
    assert_eq!(small, [0xa5; 3]);
    assert_eq!(enc.update(b"bcd").unwrap(), b"YWJj");
    assert_eq!(enc.finish_into(&mut small).unwrap(), Write::Required(4));
    assert_eq!(small, [0xa5; 3]);
    assert_eq!(enc.finish().unwrap(), b"ZA==");
    assert_eq!(enc.finish().unwrap_err().code, BR_V1_STATE);
    assert_eq!(enc.update(b"late").unwrap_err().code, BR_V1_STATE);
    enc.close().unwrap();
}

#[test]
fn portable_state_moves_between_native_threads() {
    let mut enc = Encoder::new(Alphabet::UrlNoPad).unwrap();
    assert!(enc.update(&[0xfb, 0xff]).unwrap().is_empty());
    let bytes = std::thread::spawn(move || {
        let mut out = enc.update(&[0xfe, 0]).unwrap();
        out.extend(enc.finish().unwrap());
        out
    })
    .join()
    .unwrap();
    assert_eq!(
        bytes,
        URL_SAFE_NO_PAD.encode([0xfb, 0xff, 0xfe, 0]).as_bytes()
    );
}

#[test]
fn over_limit_updates_do_not_consume_the_partial_triple() {
    let too_large = vec![0; BR_V1_MAX_INPUT as usize + 1];
    assert_eq!(encode(&too_large).unwrap_err().code, BR_V1_LIMIT);
    let mut enc = Encoder::new(Alphabet::Standard).unwrap();
    assert!(enc.update(b"a").unwrap().is_empty());
    assert_eq!(enc.update(&too_large).unwrap_err().code, BR_V1_LIMIT);
    assert_eq!(enc.update(b"bc").unwrap(), b"YWJj");
    assert!(enc.finish().unwrap().is_empty());
    enc.close().unwrap();
}

#[test]
fn implicit_drop_releases_registry_slots() {
    // More iterations than the u16 slot field can represent.
    for _ in 0..66_000 {
        drop(Encoder::new(Alphabet::Url).unwrap());
    }
}
