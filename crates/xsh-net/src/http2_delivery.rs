//! What of the script's messages has reached the socket, read from the frames
//! themselves. A window the peer lowered can keep queued frames back while the
//! connection is idle, and the engine neither reports that nor what it discards
//! when the connection ends.
//!
//! Temporary: the first `laputa-h2-futures-lite` after 0.4.20-beta.2 answers
//! this with `SendStream::is_end_flushed` (laputa-systems/smolith#94), and this
//! file goes with that update.

use std::collections::BTreeMap;

const DATA: u8 = 0;
const HEADERS: u8 = 1;
const RST_STREAM: u8 = 3;
const CONTINUATION: u8 = 9;
const END_STREAM: u8 = 1;
const END_HEADERS: u8 = 4;
const HEADER_LEN: usize = 9;
/// What a client sends before its first frame.
const PREFACE_LEN: usize = 24;

/// Finds the frames in one direction of a connection.
#[derive(Debug)]
struct Frames {
    preface: usize,
    /// The frame header and the first four payload bytes, an RST_STREAM's code.
    start: [u8; HEADER_LEN + 4],
    seen: usize,
}

#[derive(Debug)]
struct Frame {
    kind: u8,
    flags: u8,
    stream: u32,
    length: usize,
    code: u32,
}

impl Frames {
    fn new(has_preface: bool) -> Self {
        Self { preface: if has_preface { PREFACE_LEN } else { 0 }, start: [0; HEADER_LEN + 4], seen: 0 }
    }

    /// Takes the next bytes and shows each frame whose last byte is among them.
    fn read(&mut self, mut bytes: &[u8], mut show: impl FnMut(Frame)) {
        let skipped = self.preface.min(bytes.len());
        self.preface -= skipped;
        bytes = &bytes[skipped..];
        while !bytes.is_empty() {
            let wanted = if self.seen < HEADER_LEN { HEADER_LEN } else { HEADER_LEN + self.length() };
            let taken = (wanted - self.seen).min(bytes.len());
            for (to, from) in self.start.iter_mut().skip(self.seen).zip(&bytes[..taken]) {
                *to = *from;
            }
            self.seen += taken;
            bytes = &bytes[taken..];
            if self.seen >= HEADER_LEN && self.seen == HEADER_LEN + self.length() {
                self.seen = 0;
                let [_, _, _, kind, flags, s0, s1, s2, s3, code @ ..] = self.start;
                show(Frame {
                    kind, flags,
                    stream: u32::from_be_bytes([s0 & 0x7f, s1, s2, s3]),
                    length: self.length(),
                    code: u32::from_be_bytes(code),
                });
            }
        }
    }

    fn length(&self) -> usize {
        u32::from_be_bytes([0, self.start[0], self.start[1], self.start[2]]) as usize
    }
}

/// What the engine was given for a stream that has not reached the socket.
#[derive(Debug, Default, Eq, PartialEq)]
struct Waiting {
    head: bool,
    data: usize,
    end: bool,
    /// The code of a reset by either side that came first.
    reset: Option<u32>,
    /// The script is done with the stream, so nobody asks for `reset`.
    abandoned: bool,
}

#[derive(Debug)]
pub struct Delivery {
    output: Frames,
    input: Frames,
    waiting: BTreeMap<u32, Waiting>,
    /// Whether an abandoned stream was reset with something left to send.
    discarded: bool,
    /// Frames the transport took since it was last flushed.
    written: Vec<Frame>,
    /// Whether the header block being written ends its stream.
    block_ends: bool,
}

impl Delivery {
    pub fn new(is_client: bool) -> Self {
        Self {
            output: Frames::new(is_client), input: Frames::new(!is_client),
            waiting: BTreeMap::new(), discarded: false, written: Vec::new(), block_ends: false,
        }
    }

    pub fn queue_head(&mut self, stream: u32, end: bool) {
        let waiting = self.waiting.entry(stream).or_default();
        waiting.head = true;
        waiting.end |= end;
    }

    /// Counts body bytes, and an end that comes with them or as trailers.
    pub fn queue(&mut self, stream: u32, data: usize, end: bool) {
        let waiting = self.waiting.entry(stream).or_default();
        waiting.data += data;
        waiting.end |= end;
    }

    /// Stops counting a stream that was reset, which discards what is queued.
    pub fn forget(&mut self, stream: u32) {
        self.waiting.remove(&stream);
    }

    /// Goes on counting a stream that the script has no more interest in.
    pub fn abandon(&mut self, stream: u32) {
        if let Some(waiting) = self.waiting.get_mut(&stream) {
            waiting.abandoned = true;
        }
    }

    pub fn is_waiting(&self, stream: u32) -> bool {
        self.waiting.contains_key(&stream)
    }

    pub fn is_complete(&self) -> bool {
        self.waiting.is_empty() && !self.discarded
    }

    /// The reset of a stream that still had something to send.
    pub fn reset(&self, stream: u32) -> Option<u32> {
        self.waiting.get(&stream)?.reset
    }

    pub fn wrote(&mut self, bytes: &[u8]) {
        let written = &mut self.written;
        self.output.read(bytes, |frame| {
            if matches!(frame.kind, DATA | HEADERS | CONTINUATION | RST_STREAM) {
                written.push(frame);
            }
        });
    }

    pub fn flushed(&mut self) {
        for frame in self.written.drain(..) {
            if frame.kind == RST_STREAM {
                // The engine resets a stream itself when the peer breaks a rule on it.
                was_reset(&mut self.waiting, &mut self.discarded, &frame);
                continue;
            }
            if frame.kind == HEADERS {
                self.block_ends = frame.flags & END_STREAM != 0;
            }
            let block_done = frame.kind != DATA && frame.flags & END_HEADERS != 0;
            let Some(waiting) = self.waiting.get_mut(&frame.stream) else {
                continue;
            };
            if frame.kind == DATA {
                waiting.data = waiting.data.saturating_sub(frame.length);
                waiting.end &= frame.flags & END_STREAM == 0;
            } else if block_done {
                waiting.head = false;
                waiting.end &= !self.block_ends;
            }
            if !waiting.head && waiting.data == 0 && !waiting.end {
                self.waiting.remove(&frame.stream);
            }
        }
    }

    pub fn received(&mut self, bytes: &[u8]) {
        let (waiting, discarded) = (&mut self.waiting, &mut self.discarded);
        self.input.read(bytes, |frame| {
            if frame.kind == RST_STREAM {
                was_reset(waiting, discarded, &frame);
            }
        });
    }
}

/// Notes the reset of a stream that still had something to send.
fn was_reset(streams: &mut BTreeMap<u32, Waiting>, discarded: &mut bool, frame: &Frame) {
    let Some(waiting) = streams.get_mut(&frame.stream) else {
        return;
    };
    if waiting.abandoned {
        streams.remove(&frame.stream);
        *discarded = true;
    } else {
        waiting.reset.get_or_insert(frame.code);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(kind: u8, flags: u8, stream: u8, payload: &[u8]) -> Vec<u8> {
        [&[0, 0, payload.len() as u8, kind, flags, 0, 0, 0, stream], payload].concat()
    }

    #[test]
    fn a_message_is_delivered_with_the_last_byte_of_its_end_and_a_flush() {
        let mut delivery = Delivery::new(false);
        delivery.queue_head(1, false);
        delivery.queue(1, 3, false);
        delivery.queue(1, 2, true);
        let output = [
            frame(HEADERS, 0, 1, b"h"), frame(CONTINUATION, END_HEADERS, 1, b"i"), frame(DATA, 0, 1, b"abc"),
            frame(4, 0, 0, &[]), frame(DATA, 0, 1, b"de"), frame(HEADERS, END_STREAM, 1, b"t"), frame(CONTINUATION, END_HEADERS, 1, &[]),
        ].concat();
        for byte in &output {
            delivery.flushed();
            assert!(delivery.is_waiting(1));
            delivery.wrote(&[*byte]);
        }
        // The transport holds the last byte, and has not passed it on.
        assert!(!delivery.is_complete());
        delivery.flushed();
        assert!(delivery.is_complete());
    }

    #[test]
    fn a_reset_counts_only_for_a_stream_with_something_left() {
        let mut delivery = Delivery::new(false);
        delivery.queue_head(3, true);
        delivery.received(&[b'P'; PREFACE_LEN]);
        for byte in [frame(RST_STREAM, 0, 1, &[0, 0, 0, 8]), frame(RST_STREAM, 0, 3, &[0, 0, 1, 7])].concat() {
            delivery.received(&[byte]);
        }
        assert_eq!((delivery.reset(1), delivery.reset(3)), (None, Some(263)));
        delivery.forget(3);
        assert!(delivery.is_complete());
    }

    #[test]
    fn a_reset_ends_the_count_of_an_abandoned_stream_and_is_not_complete() {
        let mut delivery = Delivery::new(true);
        delivery.queue_head(1, true);
        delivery.abandon(1);
        delivery.received(&frame(RST_STREAM, 0, 1, &[0, 0, 0, 8]));
        assert!(delivery.waiting.is_empty() && !delivery.is_complete());
    }
}
