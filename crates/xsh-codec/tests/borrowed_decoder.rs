#![cfg(feature = "full")]

use std::cell::Cell;
use std::io::{self, BufReader, Read, Write};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use xsh_codec::{Budget, Codec, Encode, Encoder, Error, ErrorKind, Limits, Metered, borrowed_decoder};

fn encoded(codec: Codec, bytes: &[u8]) -> Vec<u8> {
    let options = Encode::new(codec, None).unwrap();
    let mut encoder = Encoder::new(Some(&options), Vec::new()).unwrap();
    encoder.write_all(bytes).unwrap();
    encoder.finish().unwrap()
}

struct Borrowed<'a> {
    data: &'a [u8],
    reads: Rc<Cell<usize>>,
    fail_at_end: bool,
}

impl Read for Borrowed<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.reads.set(self.reads.get() + 1);
        if self.data.is_empty() && self.fail_at_end {
            return Err(io::Error::new(io::ErrorKind::ConnectionReset, "transport reset"));
        }
        self.data.read(buffer)
    }
}

#[test]
fn borrowed_non_send_sources_decode_and_propagate_transport_errors() {
    for codec in Codec::ALL {
        let packed = encoded(codec, b"borrowed payload");
        let reads = Rc::new(Cell::new(0));
        let mut source = Borrowed { data: &packed, reads: Rc::clone(&reads), fail_at_end: false };
        let mut decoder = borrowed_decoder(codec, BufReader::new(&mut source), 1 << 30).unwrap();
        let mut output = Vec::new();
        decoder.read_to_end(&mut output).unwrap();
        assert_eq!(output, b"borrowed payload", "{codec:?}");
        drop(decoder);
        assert!(reads.get() > 0);
        if codec == Codec::Lzma {
            continue;
        }

        let mut source = Borrowed { data: &packed[..packed.len() / 2], reads, fail_at_end: true };
        let result = borrowed_decoder(codec, BufReader::new(&mut source), 1 << 30)
            .and_then(|mut decoder| decoder.read_to_end(&mut Vec::new()).map_err(|error| Error::from_read(&error)));
        let error = result.unwrap_err();
        assert_eq!(error.io_kind(), Some(io::ErrorKind::ConnectionReset), "{codec:?}: {error}");
    }
}

#[test]
fn stopping_early_leaves_the_borrowed_transport_unread() {
    let payload: Vec<_> = (0..100_000_u32).flat_map(u32::to_le_bytes).collect();
    let packed = encoded(Codec::Gzip, &payload);
    let reads = Rc::new(Cell::new(0));
    let mut source = Borrowed { data: &packed, reads: Rc::clone(&reads), fail_at_end: false };
    let mut decoder = borrowed_decoder(Codec::Gzip, BufReader::with_capacity(32, &mut source), 1 << 30).unwrap();
    decoder.read_exact(&mut [0; 1]).unwrap();
    drop(decoder);
    assert!(!source.data.is_empty());
    let reads_at_drop = reads.get();
    source.read_exact(&mut [0; 1]).unwrap();
    assert_eq!(reads.get(), reads_at_drop + 1);
}

#[test]
fn borrowed_decoding_obeys_output_and_cancellation_budgets() {
    let packed = encoded(Codec::Gzip, b"more than four bytes");
    let budget = Budget::uncancelable(Limits { total_output: 4, ..Limits::default() });
    let decoder = borrowed_decoder(Codec::Gzip, BufReader::new(&packed[..]), budget.limits().workspace_bytes).unwrap();
    let error = Metered::new(decoder, budget).read_to_end(&mut Vec::new()).unwrap_err();
    assert_eq!(Error::from_read(&error).kind(), ErrorKind::Limit);

    let canceled = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&canceled);
    let budget = Budget::new(Limits::default(), move || flag.load(Ordering::Relaxed));
    let decoder = borrowed_decoder(Codec::Gzip, BufReader::new(&packed[..]), budget.limits().workspace_bytes).unwrap();
    let mut decoder = Metered::new(decoder, budget);
    canceled.store(true, Ordering::Relaxed);
    let error = decoder.read(&mut [0; 1]).unwrap_err();
    assert_eq!(Error::from_read(&error).kind(), ErrorKind::Canceled);
}

#[test]
fn concatenated_streams_and_zstd_skippable_frames_are_decoded() {
    for codec in [Codec::Bzip2, Codec::Xz, Codec::Zstd] {
        let mut packed = encoded(codec, b"first");
        if codec == Codec::Zstd {
            let frame = [0x50, 0x2a, 0x4d, 0x18, 3, 0, 0, 0, 1, 2, 3];
            packed.splice(0..0, frame);
            packed.extend(frame);
        }
        packed.extend(encoded(codec, b"second"));
        let mut decoder = borrowed_decoder(codec, BufReader::new(&packed[..]), 1 << 30).unwrap();
        let mut output = Vec::new();
        decoder.read_to_end(&mut output).unwrap();
        assert_eq!(output, b"firstsecond", "{codec:?}");
    }
}

#[test]
fn truncated_streams_fail_when_read_to_end() {
    for codec in [Codec::Bzip2, Codec::Xz, Codec::Zstd] {
        let packed = encoded(codec, b"a complete archive payload");
        let mut decoder = borrowed_decoder(codec, BufReader::new(&packed[..packed.len() - 1]), 1 << 30).unwrap();
        assert!(decoder.read_to_end(&mut Vec::new()).is_err(), "{codec:?}");
    }
}

#[test]
fn damaged_stream_checksums_fail_when_read_to_end() {
    for codec in [Codec::Bzip2, Codec::Xz, Codec::Zstd] {
        let mut packed = encoded(codec, b"checksum protected archive");
        let index = match codec {
            Codec::Bzip2 => packed.len() - 3,
            Codec::Xz => packed.len() - 10,
            Codec::Zstd => packed.len() - 1,
            _ => unreachable!(),
        };
        packed[index] ^= 0x40;
        let mut decoder = borrowed_decoder(codec, BufReader::new(&packed[..]), 1 << 30).unwrap();
        assert!(decoder.read_to_end(&mut Vec::new()).is_err(), "{codec:?}");
    }
}

#[test]
fn borrowed_xz_decoder_enforces_workspace_across_members() {
    fn member(bytes: &[u8], dictionary: u32) -> Vec<u8> {
        let mut options = lzma_rust2::XzOptions::with_preset(0);
        options.lzma_options.dict_size = dictionary;
        let mut writer = lzma_rust2::XzWriter::new(Vec::new(), options).unwrap();
        writer.write_all(bytes).unwrap();
        writer.finish().unwrap()
    }

    let mut packed = member(b"first", 1 << 16);
    packed.extend(member(b"second", 1 << 20));
    let mut decoder = borrowed_decoder(Codec::Xz, BufReader::new(&packed[..]), 1 << 17).unwrap();
    let error = decoder.read_to_end(&mut Vec::new()).unwrap_err();
    assert_eq!(Error::from_read(&error).kind(), ErrorKind::Limit);
}
