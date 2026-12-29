/// An error that occurred during parsing or compiling a regular expression.
///
/// A parse error occurs when the syntax of the regex pattern is not
/// valid. Otherwise, a regex can still fail to build if it would
/// result in a machine that exceeds the configured size limit, via
/// [`RegexBuilder::size_limit`](crate::RegexBuilder::size_limit).
///
/// This error type provides no introspection capabilities. The only thing you
/// can do with it is convert it to a string as a human readable error message.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Error {
    msg: &'static str,
}

impl Error {
    pub(crate) fn new(msg: &'static str) -> Error {
        Error { msg }
    }
}

#[cfg(feature = "std")]
impl std::error::Error for Error {}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        write!(f, "{}", self.msg)
    }
}

/// Why a search ended without an answer.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SearchStopped {
    /// A pattern with look-around or backreferences took more steps than its
    /// haystack's length allows.
    BacktrackLimit,
    /// The caller's [`Interrupt`] asked the search to stop.
    Interrupted,
}

#[cfg(feature = "std")]
impl std::error::Error for SearchStopped {}

impl core::fmt::Display for SearchStopped {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        f.write_str(match self {
            SearchStopped::BacktrackLimit => {
                "look-around or backreference search exceeded its backtracking limit"
            }
            SearchStopped::Interrupted => "the search was interrupted",
        })
    }
}

const POLL_INTERVAL: usize = 8 * 1024;

impl core::fmt::Debug for Interrupt<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        f.debug_struct("Interrupt").field("left", &self.left).finish_non_exhaustive()
    }
}

/// Asks a caller between bounded amounts of work whether its search has to
/// stop. The amount left before the next question carries over from one
/// search to the next, so many short searches ask as often as a long one.
pub struct Interrupt<'a> {
    pub(crate) left: usize,
    stop: Option<&'a mut dyn FnMut() -> bool>,
}

impl<'a> Interrupt<'a> {
    /// Creates an interrupt that ends a search once `stop` returns true.
    pub fn new(stop: &'a mut dyn FnMut() -> bool) -> Interrupt<'a> {
        Interrupt { left: POLL_INTERVAL, stop: Some(stop) }
    }

    pub(crate) fn never() -> Interrupt<'a> {
        Interrupt { left: usize::MAX, stop: None }
    }

    pub(crate) fn polls(&self) -> bool {
        self.stop.is_some()
    }

    #[cold]
    pub(crate) fn poll(&mut self) -> Result<(), SearchStopped> {
        let Some(stop) = &mut self.stop else { return Ok(()) };
        if stop() {
            return Err(SearchStopped::Interrupted);
        }
        self.left = POLL_INTERVAL;
        Ok(())
    }
}
