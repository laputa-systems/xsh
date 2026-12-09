use super::{
    Evaluator, ControlFlow, LoweredValue, NativeArgumentValues, PathValue, RuntimeError, RuntimeOp,
    Span, Value, bytes_module, hash_module, lowered_bool_arg_or, lowered_int_arg,
    lowered_int_arg_or, lowered_path_arg, lowered_result_err_value, lowered_runtime_result,
    lowered_str_arg_owned,
};
use crate::runtime::value::StreamValue;
use std::io::Read;

struct StreamChunkReader<'a> {
    evaluator: &'a mut Evaluator,
    stream: &'a mut StreamValue,
    span: Span,
    chunk: Vec<u8>,
    position: usize,
    exhausted: bool,
    failure: Option<RuntimeError>,
}

impl Read for StreamChunkReader<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        while self.position >= self.chunk.len() {
            if self.exhausted || self.failure.is_some() {
                return Ok(0);
            }
            match self.evaluator.stream_next(self.stream, self.span) {
                Ok(Some(Value::Bytes(chunk))) => {
                    self.chunk = chunk;
                    self.position = 0;
                }
                Ok(Some(other)) => {
                    self.failure = Some(RuntimeError::new(
                        "type-error",
                        format!("hash.digest_stream chunks must be Bytes, found {}", other.type_name()),
                    ).with_span(self.span));
                    return Err(std::io::Error::other("hash.digest_stream chunk is not Bytes"));
                }
                Ok(None) => self.exhausted = true,
                Err(error) => {
                    self.failure = Some(error);
                    return Err(std::io::Error::other("hash.digest_stream pull failed"));
                }
            }
        }
        let count = buffer.len().min(self.chunk.len() - self.position);
        buffer[..count].copy_from_slice(&self.chunk[self.position..self.position + count]);
        self.position += count;
        Ok(count)
    }
}

impl Evaluator {
    pub(super) fn eval_lowered_hash_md5_values(
        &mut self, op: RuntimeOp, mut values: NativeArgumentValues, span: Span,
    ) -> Result<ControlFlow<LoweredValue, LoweredValue>, RuntimeError> {
        let value = {
            let algorithm = match op {
                RuntimeOp::HashMd5 => hash_module::HashAlgorithm::Md5,
                RuntimeOp::HashSha1 => hash_module::HashAlgorithm::Sha1,
                RuntimeOp::HashSha256 => hash_module::HashAlgorithm::Sha256,
                RuntimeOp::HashSha512 => hash_module::HashAlgorithm::Sha512,
                _ => unreachable!("checked hash digest op"),
            };
            match values.pop().expect("checked value length") {
                LoweredValue::Bytes(bytes) => {
                    LoweredValue::Digest(Box::new(hash_module::digest_bytes(algorithm, &bytes)))
                }
                LoweredValue::BytesView(bytes) => LoweredValue::Digest(Box::new(
                    hash_module::digest_bytes(algorithm, bytes.as_slice()),
                )),
                LoweredValue::Path(path) => lowered_runtime_result(
                    hash_module::digest_file(algorithm, &self.host_path(&path), span)
                        .map(Value::digest),
                    span,
                )?,
                LoweredValue::Str(text) => {
                    let path =
                        PathValue::from_text(text).map_err(|error| error.with_span(span))?;
                    lowered_runtime_result(
                        hash_module::digest_file(algorithm, &self.host_path(&path), span)
                            .map(Value::digest),
                        span,
                    )?
                }
                LoweredValue::StrView(text) => {
                    let path = PathValue::from_text(text.as_str())
                        .map_err(|error| error.with_span(span))?;
                    lowered_runtime_result(
                        hash_module::digest_file(algorithm, &self.host_path(&path), span)
                            .map(Value::digest),
                        span,
                    )?
                }
                other => {
                    return Err(RuntimeError::new(
                        "type-error",
                        format!(
                            "hash digest expected Bytes or Path, found {}",
                            other.type_name()
                        ),
                    )
                    .with_span(span));
                }
            }
        };
        Ok(ControlFlow::Continue(value))
    }

    pub(super) fn eval_lowered_bytes_copy_values(
        &mut self, mut values: NativeArgumentValues, span: Span,
    ) -> Result<ControlFlow<LoweredValue, LoweredValue>, RuntimeError> {
        let value = {
            let overwrite =
                lowered_bool_arg_or(values.get(6).cloned(), false, "bytes.copy", span)?;
            let seek = lowered_int_arg_or(values.get(5).cloned(), 0, "bytes.copy", span)?;
            let skip = lowered_int_arg_or(values.get(4).cloned(), 0, "bytes.copy", span)?;
            let count = match values.get(3).cloned() {
                Some(value) => Some(lowered_int_arg(Some(value), "bytes.copy", span)?),
                None => None,
            };
            let block_size =
                lowered_int_arg_or(values.get(2).cloned(), 512, "bytes.copy", span)?;
            let dest = lowered_path_arg(values.remove(1), "bytes.copy", span)?;
            let source = lowered_path_arg(values.remove(0), "bytes.copy", span)?;
            lowered_runtime_result(
                bytes_module::copy_blocks(
                    self.host_path(&source),
                    self.host_path(&dest),
                    block_size,
                    count,
                    skip,
                    seek,
                    overwrite,
                    span,
                ),
                span,
            )?
        };
        Ok(ControlFlow::Continue(value))
    }

    pub(super) fn eval_lowered_bytes_copy_file_values(
        &mut self, mut values: NativeArgumentValues, span: Span,
    ) -> Result<ControlFlow<LoweredValue, LoweredValue>, RuntimeError> {
        let value = {
            let truncate =
                lowered_bool_arg_or(values.get(6).cloned(), false, "bytes.copy_file", span)?;
            let create =
                lowered_bool_arg_or(values.get(5).cloned(), true, "bytes.copy_file", span)?;
            let length = match values.get(4).cloned() {
                Some(value) => Some(lowered_int_arg(Some(value), "bytes.copy_file", span)?),
                None => None,
            };
            let dest_offset =
                lowered_int_arg_or(values.get(3).cloned(), 0, "bytes.copy_file", span)?;
            let source_offset =
                lowered_int_arg_or(values.get(2).cloned(), 0, "bytes.copy_file", span)?;
            let dest = lowered_path_arg(values.remove(1), "bytes.copy_file", span)?;
            let source = lowered_path_arg(values.remove(0), "bytes.copy_file", span)?;
            lowered_runtime_result(
                bytes_module::copy_file(
                    self.host_path(&source),
                    self.host_path(&dest),
                    source_offset,
                    dest_offset,
                    length,
                    create,
                    truncate,
                    span,
                ),
                span,
            )?
        };
        Ok(ControlFlow::Continue(value))
    }

    pub(super) fn eval_lowered_hash_digest_stream_values(
        &mut self, mut values: NativeArgumentValues, span: Span,
    ) -> Result<ControlFlow<LoweredValue, LoweredValue>, RuntimeError> {
        let length = lowered_int_arg_or(values.get(2).cloned(), 0, "hash.digest_stream", span)?;
        let algorithm = lowered_str_arg_owned(values.get(1).cloned(), "", "hash.digest_stream", span)?;
        let mut stream = match values.remove(0) {
            LoweredValue::Stream(stream) => *stream,
            other => {
                return Err(RuntimeError::new(
                    "type-error",
                    format!("hash.digest_stream expected Stream[Bytes], found {}", other.type_name()),
                )
                .with_span(span));
            }
        };
        let mut reader = StreamChunkReader {
            evaluator: self,
            stream: &mut stream,
            span,
            chunk: Vec::new(),
            position: 0,
            exhausted: false,
            failure: None,
        };
        let digest = hash_module::named_digest_reader(&algorithm, length, &mut reader, span);
        let (exhausted, failure) = (reader.exhausted, reader.failure.take());
        let closed = if exhausted { Ok(()) } else { self.stream_cancel(&mut stream, span) };
        let outcome = match (failure, digest, closed) {
            (Some(error), _, _) if error.abort.is_some() => return Err(error),
            (Some(error), _, _) | (None, Err(error), _) => Err(error),
            (None, Ok(_), Err(error)) => Err(error),
            (None, Ok(_), Ok(())) if !exhausted => Err(RuntimeError::new(
                "hash-incomplete",
                "hash.digest_stream finished before its stream ended",
            )
            .with_span(span)),
            (None, Ok(digest), Ok(())) => Ok(digest),
        };
        let value = match outcome {
            Ok(digest) => lowered_runtime_result(Ok(Value::digest(digest)), span)?,
            Err(error) => lowered_result_err_value(error),
        };
        Ok(ControlFlow::Continue(value))
    }
}
