use std::io::{Cursor, Read, Write};

use xsh_codec::{Codec, Encode, Encoder, borrowed_decoder};
#[cfg(not(feature = "full"))]
use xsh_codec::ErrorKind;

fn gzip(bytes: &[u8]) -> Vec<u8> {
    let request = Encode::new(Codec::Gzip, None).unwrap();
    let mut encoder = Encoder::new(Some(&request), Vec::new()).unwrap();
    encoder.write_all(bytes).unwrap();
    encoder.finish().unwrap()
}

#[test]
fn gzip_decodes_concatenated_members_and_rejects_truncation() {
    let mut encoded = gzip(b"first");
    encoded.extend(gzip(b"second"));
    let mut decoder = borrowed_decoder(Codec::Gzip, Cursor::new(&encoded), 0).unwrap();
    let mut output = Vec::new();
    decoder.read_to_end(&mut output).unwrap();
    assert_eq!(output, b"firstsecond");
    let mut decoder = borrowed_decoder(Codec::Gzip, Cursor::new(&encoded[..encoded.len() - 1]), 0).unwrap();
    assert!(decoder.read_to_end(&mut Vec::new()).is_err());
}

#[cfg(not(feature = "full"))]
#[test]
fn unavailable_codecs_are_rejected() {
    for codec in [Codec::Bzip2, Codec::Xz, Codec::Lzma, Codec::Zstd] {
        assert_eq!(Encode::new(codec, None).unwrap_err().kind(), ErrorKind::Unsupported);
        let error = match borrowed_decoder(codec, Cursor::new([]), 0) {
            Ok(_) => panic!("disabled codec was accepted"),
            Err(error) => error,
        };
        assert_eq!(error.kind(), ErrorKind::Unsupported);
    }
}
