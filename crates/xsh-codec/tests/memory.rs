#![cfg(feature = "full")]

use xsh_codec::{ErrorKind, Framing};

const FRAMINGS: [Framing; 4] = [Framing::Gzip, Framing::Zlib, Framing::Raw, Framing::Zstd];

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
                let packed = framing.compress(&plain, level, b"").unwrap();
                let decoded = framing.decompress(&packed, length, b"").unwrap();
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
            let packed = framing.compress(&vec![0; length], 9, b"").unwrap();
            for limit in [0, length / 2, length - 1] {
                let error = framing.decompress(&packed, limit, b"").unwrap_err();
                assert_eq!(error.kind(), ErrorKind::Limit, "{framing:?} {length} {limit}");
            }
        }
    }
}

#[test]
fn damaged_input_is_corrupt_or_truncated() {
    let plain = sample(100_000);
    for framing in FRAMINGS {
        let packed = framing.compress(&plain, 6, b"").unwrap();
        for cut in [0, 1, packed.len() / 2, packed.len() - 1] {
            let error = framing.decompress(&packed[..cut], plain.len(), b"").unwrap_err();
            assert_eq!(error.kind(), ErrorKind::Truncated, "{framing:?} {cut}: {error}");
        }
        let trailing = [packed.as_slice(), b"longer than a gzip header"].concat();
        assert_eq!(framing.decompress(&trailing, plain.len(), b"").unwrap_err().kind(), ErrorKind::Corrupt, "{framing:?}");
    }
    for framing in [Framing::Gzip, Framing::Zlib, Framing::Zstd] {
        let mut packed = framing.compress(&plain, 6, b"").unwrap();
        let checksum = packed.len() - if framing == Framing::Gzip { 5 } else { 1 };
        packed[checksum] ^= 1;
        assert_eq!(framing.decompress(&packed, plain.len(), b"").unwrap_err().kind(), ErrorKind::Corrupt, "{framing:?}");
    }
}

#[test]
fn a_level_outside_the_range_is_an_options_error() {
    for framing in FRAMINGS {
        let outside = if framing == Framing::Zstd { [-131_073, 23] } else { [-1, 10] };
        for level in outside {
            assert_eq!(framing.compress(b"x", level, b"").unwrap_err().kind(), ErrorKind::Options);
        }
    }
}

#[test]
fn zstd_refers_back_into_its_prefix() {
    let prefix = sample(9_000_000);
    let mut plain = prefix[1_000..].to_vec();
    plain[4_000_000..4_000_100].fill(0);
    for level in [1, 19] {
        let packed = Framing::Zstd.compress(&plain, level, &prefix).unwrap();
        assert!(packed.len() < 2_000, "level {level}: {} bytes", packed.len());
        assert_eq!(Framing::Zstd.decompress(&packed, plain.len(), &prefix).unwrap(), plain);
        for wrong in [&b""[..], &prefix[..prefix.len() - 1]] {
            assert_eq!(Framing::Zstd.decompress(&packed, plain.len(), wrong).unwrap_err().kind(), ErrorKind::Corrupt);
        }
        assert_eq!(Framing::Zstd.decompress(&packed, plain.len() - 1, &prefix).unwrap_err().kind(), ErrorKind::Limit);
    }
}

#[test]
fn only_zstd_takes_a_prefix() {
    for framing in [Framing::Gzip, Framing::Zlib, Framing::Raw] {
        assert_eq!(framing.compress(b"x", 6, b"p").unwrap_err().kind(), ErrorKind::Options);
        let packed = framing.compress(b"x", 6, b"").unwrap();
        assert_eq!(framing.decompress(&packed, 1, b"p").unwrap_err().kind(), ErrorKind::Options);
    }
}
