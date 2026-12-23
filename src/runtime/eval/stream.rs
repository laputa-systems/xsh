#![allow(clippy::single_call_fn)]

use super::{Evaluator, ScopedProducerContext};
use crate::runtime::value::{
    LineScanStep, LiveStream, RuntimeError, ScriptStreamState, ScriptStreamStep, StreamValue, Value,
};
use crate::source::Span;
use std::sync::Arc;

struct AttachedScriptParent {
    state: ScriptStreamState,
    span: Span,
    scope_count: usize,
    consumer: Option<ScopedProducerContext>,
}

impl AttachedScriptParent {
    fn detach(&mut self, evaluator: &mut Evaluator) -> Result<(), RuntimeError> {
        evaluator.detach_owned_host_scopes(self.scope_count);
        if let Some(consumer) = self.consumer.take() {
            let context = evaluator.swap_producer_context(consumer);
            self.state.lock(self.span)?.replace_delegated_context(context);
        }
        Ok(())
    }
}

impl Evaluator {
    /// A delegated producer exposes only its script state to the pull loop, so
    /// match that state to a stream registration before crossing the boundary.
    fn validate_delegated_script_owner(
        &self,
        child: &ScriptStreamState,
        span: Span,
    ) -> Result<(), RuntimeError> {
        if self
            .owned_streams
            .values()
            .any(|owned| owned.script.as_ref().is_some_and(|state| state.same_as(child)))
        {
            return Ok(());
        }
        Err(RuntimeError::new(
            "stream-owner",
            "delegated stream belongs to another evaluator",
        )
        .with_span(span))
    }

    /// Whether pulling `stream` can read or write script bindings: a script
    /// producer runs XSH code and pending capture transfers walk scopes.
    /// Otherwise a consumer may pull without publishing its slots.
    pub(super) fn stream_pull_observes_bindings(&self, stream: &StreamValue) -> bool {
        stream.script().is_some()
            || !self.pending_stream_captures.is_empty()
            || self.pending_stream_capture_error.is_some()
    }

    /// The next item of a stream.
    ///
    /// A script producer is a suspended body, so pulling one resumes it against
    /// this evaluator; every other stream pulls its items from its own source.
    pub(super) fn stream_next(
        &mut self,
        stream: &mut StreamValue,
        span: Span,
    ) -> Result<Option<Value>, RuntimeError> {
        self.validate_stream_owner(stream, span)?;
        let result = if let Some(script) = stream.script() {
            self.pull_script_state(script.clone(), span).map_err(RuntimeError::pulled)
        } else {
            stream.next_live(span)
        };
        match (result, self.flush_pending_stream_captures()) {
            (Err(error), _) => Err(error),
            (Ok(value), Ok(())) => Ok(value),
            (Ok(_), Err(error)) => Err(error),
        }
    }

    /// Stops a script stream early, without draining it.
    ///
    /// A consumer that takes part of a stream (`take`, `first`, a `for` loop
    /// that breaks) leaves the producer's body suspended; this runs the defers
    /// it registered and closes the scopes it opened, exactly once. Streams with
    /// no script producer have nothing to stop.
    pub(super) fn stream_cancel(
        &mut self,
        stream: &mut StreamValue,
        span: Span,
    ) -> Result<(), RuntimeError> {
        self.validate_stream_owner(stream, span)?;
        let result = if let Some(script) = stream.script() {
            self.cancel_script_state(script.clone(), span)
        } else if let Some(source) = stream.source.as_ref() {
            source.cancel(span)
        } else {
            Ok(())
        };
        match (result, self.flush_pending_stream_captures()) {
            (Err(error), _) => Err(error),
            (Ok(()), result) => result,
        }
    }

    /// Descend through delegation iteratively, retaining ancestor scope context
    /// while a child runs and releasing every attachment before returning.
    fn pull_script_state(
        &mut self,
        root: ScriptStreamState,
        span: Span,
    ) -> Result<Option<Value>, RuntimeError> {
        let consumer_scope = self.current_scope_id();
        let mut parents: Vec<AttachedScriptParent> = Vec::new();
        let mut seen = rustc_hash::FxHashSet::default();
        let mut current = root.clone();
        let mut current_span = span;
        seen.insert(current.identity());
        loop {
            let step = current
                .lock(current_span)
                .and_then(|mut producer| producer.poll(self, current_span));
            let step = match (step, self.flush_pending_stream_captures()) {
                (Err(error), _) => Err(error),
                (Ok(_), Err(error)) => Err(error),
                (Ok(step), Ok(())) => Ok(step),
            };
            match step {
                Ok(ScriptStreamStep::Delegate {
                    child,
                    span: child_span,
                    scopes,
                    context,
                }) => {
                    if let Err(error) = self.validate_delegated_script_owner(&child, child_span) {
                        for parent in parents.iter_mut().rev() {
                            let _ = parent.detach(self);
                        }
                        let _ = current
                            .lock(child_span)
                            .map(|mut producer| producer.delegated_finished());
                        let _ = self.cancel_script_state(root, span);
                        return Err(error);
                    }
                    if !seen.insert(child.identity()) {
                        for parent in parents.iter_mut().rev() {
                            let _ = parent.detach(self);
                        }
                        let _ = self.cancel_script_state(root, span);
                        return Err(
                            RuntimeError::new("stream-state", "cyclic stream delegation")
                                .with_span(child_span),
                        );
                    }
                    self.reattach_owned_host_scopes(&scopes);
                    let consumer = context.map(|context| self.swap_producer_context(context));
                    parents.push(AttachedScriptParent {
                        state: current, span: current_span, scope_count: scopes.len(), consumer,
                    });
                    current = child;
                    current_span = child_span;
                }
                Ok(ScriptStreamStep::Yielded(value)) => {
                    let escaped = parents.iter().any(|parent| parent.consumer.is_some())
                        && Self::context_scope_runtime_value_escapes(&value);
                    // A delegated item crosses every retained producer boundary.
                    // Validate only this item, then stop child and parent frames on failure.
                    let mut validated = current
                        .lock(current_span)
                        .and_then(|producer| producer.validate_item(&value, current_span))
                        .and_then(|()| {
                            for parent in parents.iter().rev() {
                                parent.state.lock(parent.span)?.validate_item(&value, parent.span)?;
                            }
                            Ok(())
                        });
                    if !escaped && validated.is_ok() {
                        self.transfer_owned_host_resources_in_value(&value, consumer_scope);
                    }
                    for parent in parents.iter_mut().rev() {
                        validated = validated.and(parent.detach(self));
                    }
                    if escaped {
                        let _ = self.cancel_script_state(root, span);
                        return Err(RuntimeError::new(
                            "context-scope-escape",
                            "a delegated live producer or host handle cannot escape a context",
                        )
                        .with_span(current_span));
                    }
                    if let Err(error) = validated {
                        let _ = self.cancel_script_state(root, span);
                        return Err(error);
                    }
                    return Ok(Some(value));
                }
                Ok(ScriptStreamStep::Finished) => {
                    seen.remove(&current.identity());
                    let Some(mut parent) = parents.pop() else {
                        return Ok(None);
                    };
                    let finished = parent.detach(self).and_then(|()| {
                        parent.state.lock(parent.span).map(|mut producer| producer.delegated_finished())
                    });
                    if let Err(error) = finished {
                        for parent in parents.iter_mut().rev() {
                            let _ = parent.detach(self);
                        }
                        let _ = self.cancel_script_state(root, span);
                        return Err(error);
                    }
                    current = parent.state;
                    current_span = parent.span;
                }
                Err(error) => {
                    let escaped = parents.iter().any(|parent| parent.consumer.is_some())
                        && Self::context_scope_runtime_error_escapes(&error);
                    if !escaped {
                        self.transfer_owned_host_resources_in_runtime_error(&error, consumer_scope);
                    }
                    for parent in parents.iter_mut().rev() {
                        let _ = parent.detach(self);
                    }
                    // A delegated failure stops every suspended ancestor. The
                    // child's original error remains the primary failure.
                    let _ = self.cancel_script_state(root, span);
                    if escaped {
                        self.pending_traceback = None;
                        return Err(RuntimeError::new("context-scope-escape", "a delegated resource-bearing error cannot escape a context").with_span(current_span));
                    }
                    return Err(error);
                }
            }
        }
    }

    /// Remove child links before stopping frames, then unwind from the deepest
    /// child to its parent without growing the native stack.
    pub(super) fn cancel_script_state(
        &mut self,
        root: ScriptStreamState,
        span: Span,
    ) -> Result<(), RuntimeError> {
        let mut pending = Vec::new();
        let mut seen = rustc_hash::FxHashSet::default();
        let mut current = root;
        let mut first_error = None;
        loop {
            if !seen.insert(current.identity()) {
                break;
            }
            let delegation = current.lock(span).map(|mut producer| {
                let finished = producer.finished();
                let (child, scopes, context) = producer.take_delegated();
                (finished, child, scopes, context)
            });
            match delegation {
                Ok((finished, child, scopes, context)) => {
                    let count = if child.is_some() {
                        self.reattach_owned_host_scopes(&scopes);
                        scopes.len()
                    } else {
                        0
                    };
                    let consumer = if child.is_some() {
                        context.map(|context| self.swap_producer_context(context))
                    } else {
                        None
                    };
                    pending.push((AttachedScriptParent { state: current, span, scope_count: count, consumer }, finished));
                    let Some(child) = child else {
                        break;
                    };
                    current = child;
                }
                Err(error) => {
                    first_error.get_or_insert(error);
                    break;
                }
            }
        }
        for (mut parent, finished) in pending.into_iter().rev() {
            if let Err(error) = parent.detach(self) {
                first_error.get_or_insert(error);
            }
            if finished {
                continue;
            }
            if let Err(error) = parent.state
                .lock(span)
                .and_then(|mut producer| producer.cancel(self, span))
            {
                first_error.get_or_insert(error);
            }
        }
        match first_error {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }

    pub(super) fn collect_stream_values(
        &mut self,
        mut stream: StreamValue,
        span: Span,
    ) -> Result<Vec<Value>, RuntimeError> {
        self.validate_stream_owner(&stream, span)?;
        // Materialized prefix items come first, then the stream is drained to
        // exhaustion: a live source through `next_live`, a suspended producer by
        // resuming it against this evaluator.
        let mut values: Vec<Value> = std::mem::take(&mut stream.items)
            .into_iter()
            .map(|item| item.value)
            .collect();
        if stream.source.is_some() || stream.script().is_some() {
            while let Some(value) = self.stream_next(&mut stream, span)? {
                values.push(value);
                if values.len() & 1023 == 0 {
                    self.stage_checkpoint(span)?;
                }
            }
        }
        Ok(values)
    }
}

/// Live line stream over a file opened by `Path.lines()`. Yields each line as
/// `Str`, stripping a trailing `\r?\n`.
pub(super) struct FileLineStream {
    pub(super) reader: std::io::BufReader<std::fs::File>,
    pub(super) buffer: String,
}

impl LiveStream for FileLineStream {
    fn next(&mut self, span: Span) -> Result<Option<Value>, RuntimeError> {
        use std::io::BufRead;
        let available = self.reader.fill_buf().map_err(|error| {
            RuntimeError::host("fs-read", &error).with_span(span)
        })?;
        if available.is_empty() {
            return Ok(None);
        }
        if let Some(newline) = memchr::memchr(b'\n', available) {
            let line_end = if newline > 0 && available[newline - 1] == b'\r' {
                newline - 1
            } else {
                newline
            };
            let slice = &available[..line_end];
            let result = if slice.is_ascii() {
                // SAFETY: structure(none): reads no prepared IR; is_ascii() guarantees every byte is below 0x80, which is valid UTF-8.
                Ok(Value::Str(Arc::from(unsafe { std::str::from_utf8_unchecked(slice) })))
            } else {
                match std::str::from_utf8(slice) {
                    Ok(text) => Ok(Value::Str(Arc::from(text))),
                    Err(_) => {
                        let error = std::io::Error::new(
                            std::io::ErrorKind::InvalidData,
                            "stream did not contain valid UTF-8",
                        );
                        Err(RuntimeError::host("invalid-utf8", &error).with_span(span))
                    }
                }
            };
            self.reader.consume(newline + 1);
            return result.map(Some);
        }
        self.buffer.clear();
        let bytes = self.reader.read_line(&mut self.buffer).map_err(|error| {
            let kind = if error.kind() == std::io::ErrorKind::InvalidData {
                "invalid-utf8"
            } else {
                "fs-read"
            };
            RuntimeError::host(kind, &error).with_span(span)
        })?;
        if bytes == 0 {
            return Ok(None);
        }
        if self.buffer.ends_with('\n') {
            self.buffer.pop();
            if self.buffer.ends_with('\r') {
                self.buffer.pop();
            }
        }
        Ok(Some(Value::Str(self.buffer.as_str().into())))
    }

    fn scan_lines_matching(
        &mut self,
        span: Span,
        budget: usize,
        matcher: &mut dyn FnMut(&str) -> bool,
    ) -> Option<Result<LineScanStep, RuntimeError>> {
        use std::io::BufRead;
        for _ in 0..budget {
            let available = match self.reader.fill_buf() {
                Ok(buf) => buf,
                Err(error) => return Some(Err(RuntimeError::host("fs-read", &error).with_span(span))),
            };
            if available.is_empty() {
                return Some(Ok(LineScanStep::Eof));
            }
            if let Some(newline) = memchr::memchr(b'\n', available) {
                let line_end = if newline > 0 && available[newline - 1] == b'\r' {
                    newline - 1
                } else {
                    newline
                };
                let slice = &available[..line_end];
                let text = if slice.is_ascii() {
                    // SAFETY: structure(none): reads no prepared IR; is_ascii() guarantees every byte is below 0x80, which is valid UTF-8.
                    unsafe { std::str::from_utf8_unchecked(slice) }
                } else {
                    match std::str::from_utf8(slice) {
                        Ok(text) => text,
                        Err(_) => {
                            self.reader.consume(newline + 1);
                            let error = std::io::Error::new(
                                std::io::ErrorKind::InvalidData,
                                "stream did not contain valid UTF-8",
                            );
                            return Some(Err(RuntimeError::host("invalid-utf8", &error).with_span(span)));
                        }
                    }
                };
                if matcher(text) {
                    let line = Arc::from(text);
                    self.reader.consume(newline + 1);
                    return Some(Ok(LineScanStep::Matched(line)));
                }
                self.reader.consume(newline + 1);
                continue;
            }
            self.buffer.clear();
            let bytes = match self.reader.read_line(&mut self.buffer) {
                Ok(bytes) => bytes,
                Err(error) => {
                    let kind = if error.kind() == std::io::ErrorKind::InvalidData {
                        "invalid-utf8"
                    } else {
                        "fs-read"
                    };
                    return Some(Err(RuntimeError::host(kind, &error).with_span(span)));
                }
            };
            if bytes == 0 {
                return Some(Ok(LineScanStep::Eof));
            }
            if self.buffer.ends_with('\n') {
                self.buffer.pop();
                if self.buffer.ends_with('\r') {
                    self.buffer.pop();
                }
            }
            if matcher(&self.buffer) {
                return Some(Ok(LineScanStep::Matched(Arc::from(self.buffer.as_str()))));
            }
        }
        Some(Ok(LineScanStep::More))
    }
}

/// Live byte-line stream over a file opened by `Path.bytes_lines()`.
pub(super) struct FileBytesLineStream {
    pub(super) reader: std::io::BufReader<std::fs::File>,
    pub(super) buffer: Vec<u8>,
}

impl LiveStream for FileBytesLineStream {
    fn next(&mut self, span: Span) -> Result<Option<Value>, RuntimeError> {
        use std::io::BufRead;
        self.buffer.clear();
        let bytes = self
            .reader
            .read_until(b'\n', &mut self.buffer)
            .map_err(|error| RuntimeError::host("fs-read", &error).with_span(span))?;
        if bytes == 0 {
            return Ok(None);
        }
        if self.buffer.ends_with(b"\n") {
            self.buffer.pop();
            if self.buffer.ends_with(b"\r") {
                self.buffer.pop();
            }
        }
        Ok(Some(Value::Bytes(self.buffer.clone())))
    }
}

pub(super) fn platform_arg_max() -> usize {
    // SAFETY: structure(none): reads no prepared IR; sysconf reads a configuration value and touches no memory of ours.
    let value = unsafe { libc::sysconf(libc::_SC_ARG_MAX) };
    if value > 0 {
        value as usize
    } else {
        128 * 1024
    }
}
