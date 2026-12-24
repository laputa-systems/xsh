use alloc::{vec, vec::Vec};

use crate::{
    error::{Interrupt, SearchStopped},
    int::{NonMaxUsize, U32},
    nfa::{State, StateID, NFA},
    utf8,
};

const BASE_STEPS: u64 = 1_000_000;

const STEPS_PER_BYTE: u64 = 200;

const NOT_ENTERED: usize = usize::MAX;

#[derive(Clone, Copy, Debug)]
enum Frame {
    Explore { sid: StateID, at: usize },
    RestoreSlot { slot: usize, offset: Option<NonMaxUsize> },
    RestoreEntered { sid: StateID, at: usize },
}

struct Backtracker<'a, 'i> {
    nfa: &'a NFA,
    haystack: &'a [u8],
    /// The steps left before the next poll, and those left after it.
    steps: u64,
    reserve: u64,
    interrupt: &'a mut Interrupt<'i>,
    slots: Vec<Option<NonMaxUsize>>,
    entered: Vec<usize>,
    stack: Vec<Frame>,
}

/// Searches for the leftmost match starting at or after `at`, writing its
/// capture offsets into `slots`.
pub(crate) fn search(
    nfa: &NFA,
    haystack: &[u8],
    at: usize,
    slots: &mut [Option<NonMaxUsize>],
    interrupt: &mut Interrupt<'_>,
) -> Result<bool, SearchStopped> {
    for slot in slots.iter_mut() {
        *slot = None;
    }
    let len = u64::try_from(haystack.len()).unwrap_or(u64::MAX);
    let limit = BASE_STEPS.saturating_add(STEPS_PER_BYTE.saturating_mul(len));
    let steps = limit.min(u64::try_from(interrupt.left).unwrap_or(u64::MAX));
    let mut backtracker = Backtracker {
        nfa,
        haystack,
        steps,
        reserve: limit - steps,
        interrupt,
        slots: vec![None; nfa.group_len().saturating_mul(2)],
        entered: vec![NOT_ENTERED; nfa.len()],
        stack: Vec::new(),
    };
    let found = backtracker.leftmost(at)?;
    if found {
        let copied = slots.len().min(backtracker.slots.len());
        slots[..copied].copy_from_slice(&backtracker.slots[..copied]);
    }
    if backtracker.interrupt.polls() {
        backtracker.interrupt.left =
            usize::try_from(backtracker.steps).unwrap_or(usize::MAX);
    }
    Ok(found)
}

impl Backtracker<'_, '_> {
    fn leftmost(&mut self, mut start: usize) -> Result<bool, SearchStopped> {
        while start <= self.haystack.len() {
            if self.nfa.is_start_anchored() && start > 0 {
                break;
            }
            if self.run(self.nfa.start(), start)?.is_some() {
                return Ok(true);
            }
            start += utf8::decode_lossy(&self.haystack[start..]).1.max(1);
        }
        Ok(false)
    }

    fn run(
        &mut self,
        sid: StateID,
        at: usize,
    ) -> Result<Option<usize>, SearchStopped> {
        let base = self.stack.len();
        self.stack.push(Frame::Explore { sid, at });
        while self.stack.len() > base {
            let Some(frame) = self.stack.pop() else { break };
            match frame {
                Frame::RestoreSlot { slot, offset } => {
                    self.slots[slot] = offset;
                }
                Frame::RestoreEntered { sid, at } => {
                    self.entered[sid.as_usize()] = at;
                }
                Frame::Explore { sid, at } => {
                    if let Some(end) = self.follow(sid, at)? {
                        return Ok(Some(end));
                    }
                }
            }
        }
        Ok(None)
    }

    fn spend(&mut self, steps: usize) -> Result<(), SearchStopped> {
        let steps = u64::try_from(steps).unwrap_or(u64::MAX);
        match self.steps.checked_sub(steps) {
            Some(left) => {
                self.steps = left;
                Ok(())
            }
            None => self.poll_and_spend(steps),
        }
    }

    #[cold]
    fn poll_and_spend(&mut self, steps: u64) -> Result<(), SearchStopped> {
        let left = self
            .steps
            .saturating_add(self.reserve)
            .checked_sub(steps)
            .ok_or(SearchStopped::BacktrackLimit)?;
        self.interrupt.poll()?;
        self.steps =
            left.min(u64::try_from(self.interrupt.left).unwrap_or(u64::MAX));
        self.reserve = left - self.steps;
        Ok(())
    }

    fn follow(
        &mut self,
        mut sid: StateID,
        mut at: usize,
    ) -> Result<Option<usize>, SearchStopped> {
        let nfa = self.nfa;
        let haystack = self.haystack;
        loop {
            self.spend(1)?;
            match *nfa.state(sid) {
                State::Fail => return Ok(None),
                State::Match => return Ok(Some(at)),
                State::Char { target, ch } => {
                    let (found, len) = utf8::decode_lossy(&haystack[at..]);
                    if len == 0 || found != ch {
                        return Ok(None);
                    }
                    at += len;
                    sid = target;
                }
                State::Ranges { target, ref ranges } => {
                    let (found, len) = utf8::decode_lossy(&haystack[at..]);
                    let in_ranges = ranges
                        .iter()
                        .any(|&(start, end)| start <= found && found <= end);
                    if len == 0 || !in_ranges {
                        return Ok(None);
                    }
                    at += len;
                    sid = target;
                }
                State::Set { target, ref set } => {
                    let (found, len) = utf8::decode_lossy(&haystack[at..]);
                    if len == 0 || !set.matches(found) {
                        return Ok(None);
                    }
                    at += len;
                    sid = target;
                }
                State::Goto { target, look } => {
                    if look.map_or(false, |look| !look.is_match(haystack, at))
                    {
                        return Ok(None);
                    }
                    sid = target;
                }
                State::Splits { ref targets, reverse } => {
                    if nfa.is_empty_loop(sid) {
                        let entered = self.entered[sid.as_usize()];
                        // As CPython does, leave a loop after an iteration
                        // that consumed nothing. The exit is patched last.
                        if entered == at {
                            let Some(&exit) = targets.last() else {
                                return Ok(None);
                            };
                            sid = exit;
                            continue;
                        }
                        self.stack
                            .push(Frame::RestoreEntered { sid, at: entered });
                        self.entered[sid.as_usize()] = at;
                    }
                    let first = if reverse {
                        let Some((&first, rest)) = targets.split_last() else {
                            return Ok(None);
                        };
                        self.stack.extend(
                            rest.iter()
                                .map(|&sid| Frame::Explore { sid, at }),
                        );
                        first
                    } else {
                        let Some((&first, rest)) = targets.split_first() else {
                            return Ok(None);
                        };
                        self.stack.extend(
                            rest.iter()
                                .rev()
                                .map(|&sid| Frame::Explore { sid, at }),
                        );
                        first
                    };
                    sid = first;
                }
                State::Capture { target, slot } => {
                    let slot = slot.as_usize();
                    self.stack.push(Frame::RestoreSlot {
                        slot,
                        offset: self.slots[slot],
                    });
                    self.slots[slot] = NonMaxUsize::new(at);
                    sid = target;
                }
                State::Backref { target, group, case_insensitive } => {
                    let group = group.as_usize();
                    let (Some(start), Some(end)) =
                        (self.slots[group * 2], self.slots[group * 2 + 1])
                    else {
                        return Ok(None);
                    };
                    let captured = &haystack[start.get()..end.get()];
                    self.spend(captured.len())?;
                    let Some(next) =
                        haystack.get(at..at.saturating_add(captured.len()))
                    else {
                        return Ok(None);
                    };
                    let equal = if case_insensitive {
                        next.eq_ignore_ascii_case(captured)
                    } else {
                        next == captured
                    };
                    if !equal {
                        return Ok(None);
                    }
                    at += captured.len();
                    sid = target;
                }
                State::Lookaround { target, start, behind, negate } => {
                    if !self.lookaround(start, at, behind, negate)? {
                        return Ok(None);
                    }
                    sid = target;
                }
            }
        }
    }

    fn lookaround(
        &mut self,
        start: StateID,
        at: usize,
        behind: Option<usize>,
        negate: bool,
    ) -> Result<bool, SearchStopped> {
        let mut from = at;
        for _ in 0..behind.unwrap_or(0) {
            if from == 0 {
                return Ok(negate);
            }
            from -= 1;
            while from > 0 && self.haystack[from] & 0xC0 == 0x80 {
                from -= 1;
            }
        }
        let base = self.stack.len();
        if self.run(start, from)?.is_none() {
            return Ok(negate);
        }
        let untried = self.stack.split_off(base);
        for frame in untried.iter().rev() {
            match *frame {
                Frame::RestoreEntered { sid, at } => {
                    self.entered[sid.as_usize()] = at;
                }
                Frame::RestoreSlot { slot, offset } if negate => {
                    self.slots[slot] = offset;
                }
                Frame::RestoreSlot { .. } | Frame::Explore { .. } => {}
            }
        }
        if !negate {
            self.stack.extend(
                untried
                    .into_iter()
                    .filter(|frame| matches!(frame, Frame::RestoreSlot { .. })),
            );
        }
        Ok(!negate)
    }
}
