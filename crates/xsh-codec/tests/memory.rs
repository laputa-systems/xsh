#![cfg(feature = "full")]

use xsh_codec::{ErrorKind, Framing};

const FRAMINGS: [Framing; 3] = [Framing::Gzip, Framing::Zlib, Framing::Raw];

fn sample(length: usize) -> Vec<u8> {
    let mut state = 0x9e37_79b9_u32;
    (0..length)
        .map(|index| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            if index % 3 == 0 { (state >> 24) as u8 } else { b'x' }
        })
        .collect()
}

#[test]
fn round_trips_match_at_every_level_and_at_the_exact_limit() {
    for framing in FRAMINGS {
        for length in [0, 1, 65_535, 65_536, 65_537, 300_000] {
            let plain = sample(length);
            for level in [0, 1, 6, 9] {
                let packed = framing.compress(&plain, level).unwrap();
                let decoded = framing.decompress(&packed, length).unwrap();
                assert_eq!(decoded, plain, "{framing:?} {length} {level}");
                assert!(decoded.capacity() <= length.max(8), "{framing:?} {length}");
            }
        }
    }
}

#[test]
fn output_past_the_limit_is_a_limit_error() {
    for framing in FRAMINGS {
        for length in [1, 65_536, 65_537, 3_000_000] {
            let packed = framing.compress(&vec![0; length], 9).unwrap();
            for limit in [0, length / 2, length - 1] {
                let error = framing.decompress(&packed, limit).unwrap_err();
                assert_eq!(error.kind(), ErrorKind::Limit, "{framing:?} {length} {limit}");
            }
        }
    }
}

#[test]
fn damaged_input_is_corrupt_or_truncated() {
    let plain = sample(100_000);
    for framing in FRAMINGS {
        let packed = framing.compress(&plain, 6).unwrap();
        for cut in [0, 1, packed.len() / 2, packed.len() - 1] {
            let error = framing.decompress(&packed[..cut], plain.len()).unwrap_err();
            assert_eq!(error.kind(), ErrorKind::Truncated, "{framing:?} {cut}: {error}");
        }
        let trailing = [packed.as_slice(), b"longer than a gzip header"].concat();
        assert_eq!(framing.decompress(&trailing, plain.len()).unwrap_err().kind(), ErrorKind::Corrupt, "{framing:?}");
    }
    for framing in [Framing::Gzip, Framing::Zlib] {
        let mut packed = framing.compress(&plain, 6).unwrap();
        let checksum = packed.len() - if framing == Framing::Gzip { 5 } else { 1 };
        packed[checksum] ^= 1;
        assert_eq!(framing.decompress(&packed, plain.len()).unwrap_err().kind(), ErrorKind::Corrupt, "{framing:?}");
    }
}

#[test]
fn a_level_outside_the_range_is_an_options_error() {
    for framing in FRAMINGS {
        for level in [-1, 10] {
            assert_eq!(framing.compress(b"x", level).unwrap_err().kind(), ErrorKind::Options);
        }
    }
}
