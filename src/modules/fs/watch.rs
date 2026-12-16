use super::{LiveStream, RuntimeError, Span, StreamValue, Value};
use std::io;
use std::path::PathBuf;
use std::time::{Duration, Instant};

#[cfg(target_os = "linux")]
#[path = "watch/linux.rs"]
mod platform;
#[cfg(target_os = "macos")]
#[path = "watch/macos.rs"]
mod platform;

struct Targets {
    trees: Vec<PathBuf>,
    files: Vec<PathBuf>,
}

struct Watch {
    targets: Targets,
    queue: platform::Queue,
    timeout: Duration,
}

pub(crate) fn open(
    trees: Vec<PathBuf>,
    files: Vec<PathBuf>,
    timeout: Duration,
    span: Span,
) -> Result<StreamValue, RuntimeError> {
    if timeout.is_zero() || (trees.is_empty() && files.is_empty()) {
        return Err(RuntimeError::new("fs-watch", "expected a target and a positive timeout").with_span(span));
    }
    let targets = Targets { trees, files };
    let queue = platform::Queue::open(&targets)
        .map_err(|error| RuntimeError::host("fs-watch", &error).with_span(span))?;
    Ok(StreamValue::from_live("fs.watch", Watch { targets, queue, timeout }))
}

impl LiveStream for Watch {
    fn next(&mut self, span: Span) -> Result<Option<Value>, RuntimeError> {
        let start = Instant::now();
        loop {
            if let Some(signal) = crate::runtime::process::cancellation_requested_signal() {
                return Err(RuntimeError::new("canceled", format!("fs.watch interrupted by signal {signal}")).with_span(span));
            }
            let remaining = self.timeout.saturating_sub(start.elapsed());
            let wait = remaining.min(Duration::from_millis(100));
            match self.queue.changed(&self.targets, wait) {
                Ok(true) => return Ok(Some(Value::Bool(true))),
                Ok(false) if start.elapsed() >= self.timeout => return Ok(Some(Value::Bool(false))),
                Ok(false) => {}
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) => return Err(RuntimeError::host("fs-watch", &error).with_span(span)),
            }
        }
    }
}
