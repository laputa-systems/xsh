use super::{
    Evaluator, ControlFlow, LoweredValue, NativeArgumentValues, RuntimeError, RuntimeOp, Span,
    fs_module, lowered_bool_arg_or, lowered_bytes_arg, lowered_bytes_or_str_owned, lowered_durability_arg, lowered_fs_root_dir,
    lowered_fs_root_read_result, lowered_int_arg, lowered_int_arg_or, lowered_optional_int_arg,
    lowered_memory_order_arg, lowered_path_arg, lowered_path_list_arg, lowered_range_mode_arg, lowered_record_arg, lowered_result_err_value,
    lowered_result_ok, lowered_root_id, lowered_runtime_result, lowered_runtime_stream_result,
    lowered_str_arg_owned,
    lowered_unit_result, lowered_value_from_runtime_any, pathbuf_from_path_value, record_int_field,
};

impl Evaluator {
    pub(super) fn eval_lowered_fs_executable_values(
        &mut self, mut values: NativeArgumentValues, span: Span,
    ) -> Result<ControlFlow<LoweredValue, LoweredValue>, RuntimeError> {
        let value = {
            match values.pop().expect("checked value length") {
                LoweredValue::Path(path) => {
                    match fs_module::executable(self.host_path(&path), span) {
                        Ok(executable) => lowered_result_ok(LoweredValue::Bool(executable)),
                        Err(error) => lowered_result_err_value(error),
                    }
                }
                LoweredValue::Int(mode) => LoweredValue::Bool(fs_module::mode_executable(mode)),
                other => {
                    return Err(RuntimeError::new(
                        "type-error",
                        format!(
                            "fs.executable expected Path or Int, found {}",
                            other.type_name()
                        ),
                    )
                    .with_span(span));
                }
            }
        };
        Ok(ControlFlow::Continue(value))
    }

    pub(super) fn eval_lowered_fs_close_root_values(
        &mut self, op: RuntimeOp, mut values: NativeArgumentValues, span: Span,
    ) -> Result<ControlFlow<LoweredValue, LoweredValue>, RuntimeError> {
        let value = {
            let root = values.pop().expect("checked value length");
            let closed_ok = op == RuntimeOp::FsCloseRootIfOpen;

            match lowered_root_id(&root, &self.resource_owner, span)
                .ok()
                .and_then(|id| {
                    id.checked_sub(1)
                        .and_then(|index| usize::try_from(index).ok())
                })
            {
                Some(index) => {
                    match self.take_host_capability(index) {
                        Some(super::super::HostCapability::Root(handle)) => match *handle {
                            super::super::FsRootHandle::Dir(_) => lowered_result_ok(LoweredValue::Unit),
                            super::super::FsRootHandle::TempDir(temp) => match temp.remove() {
                                Ok(()) => lowered_result_ok(LoweredValue::Unit),
                                Err(error) => lowered_result_err_value(
                                    RuntimeError::new(
                                        "fs-root",
                                        format!("could not remove temporary root: {error}"),
                                    )
                                    .with_host_facet(&error)
                                    .with_span(span),
                                ),
                            },
                        },
                        None if closed_ok => lowered_result_ok(LoweredValue::Unit),
                        None => lowered_result_err_value(
                            RuntimeError::new("fs-root", "root handle is not active").with_span(span),
                        ),
                        Some(super::super::HostCapability::File(_) | super::super::HostCapability::Map(_) | super::super::HostCapability::Lock(_) | super::super::HostCapability::Sqlite(_) | super::super::HostCapability::Socket(_)) => unreachable!("FsRoot identity names a root"),
                    }
                }
                None => lowered_result_err_value(
                    RuntimeError::new("fs-root", "root handle is not active").with_span(span),
                ),
            }
        };
        Ok(ControlFlow::Continue(value))
    }

    pub(super) fn eval_lowered_fs_root_read_result_values(
        &mut self, values: NativeArgumentValues, span: Span,
    ) -> Result<ControlFlow<LoweredValue, LoweredValue>, RuntimeError> {
        let value = {
            let max_bytes = lowered_int_arg_or(
                values.get(2).cloned(),
                1_048_576,
                "fs.root_read_result",
                span,
            )?;
            let path = lowered_path_arg(
                values.get(1).cloned().expect("checked value length"),
                "fs.root_read_result",
                span,
            )?;
            let root = values.first().cloned().expect("checked value length");
            let rel = pathbuf_from_path_value(&path);
            match lowered_fs_root_dir(&self.host_capabilities, &self.resource_owner, &root, span)
                .and_then(|dir| fs_module::rooted_read_result(dir, &rel, max_bytes, span))
            {
                Ok(result) => lowered_result_ok(lowered_fs_root_read_result(result)),
                Err(error) => lowered_result_err_value(error),
            }
        };
        Ok(ControlFlow::Continue(value))
    }

    pub(super) fn eval_lowered_fs_root_read_regular_values(
        &mut self, values: NativeArgumentValues, span: Span,
    ) -> Result<ControlFlow<LoweredValue, LoweredValue>, RuntimeError> {
        let value = {
            let max_bytes = lowered_int_arg_or(
                values.get(2).cloned(),
                1_048_576,
                "fs.root_read_regular",
                span,
            )?;
            let path = lowered_path_arg(
                values.get(1).cloned().expect("checked value length"),
                "fs.root_read_regular",
                span,
            )?;
            let root = values.first().cloned().expect("checked value length");
            let rel = pathbuf_from_path_value(&path);
            lowered_runtime_result(
                lowered_fs_root_dir(&self.host_capabilities, &self.resource_owner, &root, span)
                    .and_then(|dir| fs_module::rooted_read_regular(dir, &rel, max_bytes, span)),
                span,
            )?
        };
        Ok(ControlFlow::Continue(value))
    }

    pub(super) fn eval_lowered_fs_root_read_chunks_values(
        &mut self, values: NativeArgumentValues, span: Span,
    ) -> Result<ControlFlow<LoweredValue, LoweredValue>, RuntimeError> {
        let path = lowered_path_arg(
            values.get(1).cloned().expect("checked value length"),
            "FsRoot.read_chunks",
            span,
        )?;
        let root = values.first().expect("checked value length");
        let rel = pathbuf_from_path_value(&path);
        let value = lowered_runtime_stream_result(
            lowered_fs_root_dir(&self.host_capabilities, &self.resource_owner, root, span)
                .and_then(|dir| fs_module::rooted_read_chunks(dir, &rel, span)),
            span,
        )?;
        Ok(ControlFlow::Continue(value))
    }

    pub(super) fn eval_lowered_fs_root_read_text_values(
        &mut self, mut values: NativeArgumentValues, span: Span,
    ) -> Result<ControlFlow<LoweredValue, LoweredValue>, RuntimeError> {
        let value = {
            let path = lowered_path_arg(
                values.pop().expect("checked value length"),
                "fs.root_read_text",
                span,
            )?;
            let root = values.pop().expect("checked value length");
            let rel = pathbuf_from_path_value(&path);
            match lowered_fs_root_dir(&self.host_capabilities, &self.resource_owner, &root, span)
                .and_then(|dir| fs_module::rooted_read(dir, &rel, span))
            {
                Ok(bytes) => match String::from_utf8(bytes) {
                    Ok(text) => lowered_result_ok(LoweredValue::Str(text.into())),
                    Err(error) => lowered_result_err_value(
                        RuntimeError::new(
                            "invalid-utf8",
                            format!(
                                "file is not valid UTF-8 at byte {}",
                                error.utf8_error().valid_up_to()
                            ),
                        )
                        .with_span(span),
                    ),
                },
                Err(error) => lowered_result_err_value(error),
            }
        };
        Ok(ControlFlow::Continue(value))
    }

    pub(super) fn eval_lowered_fs_root_write_values(
        &mut self, op: RuntimeOp, mut values: NativeArgumentValues, span: Span,
    ) -> Result<ControlFlow<LoweredValue, LoweredValue>, RuntimeError> {
        let atomic = op == RuntimeOp::FsRootWriteAtomic;
        let operation = if atomic { "fs.root_write_atomic" } else { "fs.root_write" };
        let options = lowered_optional_int_arg(values.get(3), operation, span).and_then(|mode| {
            let mode = match mode {
                Some(mode) => Some(u32::try_from(mode).ok().filter(|mode| *mode <= 0o7777).ok_or_else(|| {
                    RuntimeError::new(operation, "mode is out of range").with_span(span)
                })?),
                None => None,
            };
            let replace = match values.get(4) {
                Some(value) => {
                    let text = lowered_str_arg_owned(Some(value.clone()), "any", operation, span)?;
                    fs_module::AtomicReplace::parse(&text, span)?
                }
                None => fs_module::AtomicReplace::Any,
            };
            let durability = super::lowered_durability_arg(values.get(5), operation, span)?;
            Ok((mode, replace, durability))
        });
        let (mode, replace, durability) = match options {
            Ok(options) => options,
            Err(error) if error.kind == "type-error" => return Err(error),
            Err(error) => return Ok(ControlFlow::Continue(lowered_result_err_value(error))),
        };
        values.truncate(3);
        let value = {
            let data = lowered_bytes_or_str_owned(
                values.pop().expect("checked value length"),
                operation,
                span,
            )?;
            let path =
                lowered_path_arg(values.pop().expect("checked value length"), operation, span)?;
            let root = values.pop().expect("checked value length");
            let rel = pathbuf_from_path_value(&path);
            let result = lowered_fs_root_dir(&self.host_capabilities, &self.resource_owner, &root, span)
                .and_then(|dir| {
                    if atomic {
                        fs_module::rooted_write_atomic(dir, &rel, &data, mode, replace, durability, span)
                    } else {
                        fs_module::rooted_write(dir, &rel, &data, span)
                    }
                });
            lowered_unit_result(result)
        };
        Ok(ControlFlow::Continue(value))
    }

    pub(super) fn eval_lowered_fs_root_metadata_values(
        &mut self, mut values: NativeArgumentValues, span: Span,
    ) -> Result<ControlFlow<LoweredValue, LoweredValue>, RuntimeError> {
        let value = {
            let path = lowered_path_arg(
                values.pop().expect("checked value length"),
                "fs.root_metadata",
                span,
            )?;
            let root = values.pop().expect("checked value length");
            let rel = pathbuf_from_path_value(&path);
            match lowered_fs_root_dir(&self.host_capabilities, &self.resource_owner, &root, span)
                .and_then(|dir| fs_module::rooted_metadata(dir, &rel, span))
            {
                Ok(record) => match lowered_value_from_runtime_any(&record) {
                    Some(value) => lowered_result_ok(value),
                    None => {
                        return Err(RuntimeError::new(
                            "type-error",
                            format!(
                                "fs.root_metadata produced unsupported {}",
                                record.type_name()
                            ),
                        )
                        .with_span(span));
                    }
                },
                Err(error) => lowered_result_err_value(error),
            }
        };
        Ok(ControlFlow::Continue(value))
    }

    pub(super) fn eval_lowered_fs_root_stat_values(
        &mut self, mut values: NativeArgumentValues, span: Span,
    ) -> Result<ControlFlow<LoweredValue, LoweredValue>, RuntimeError> {
        let value = {
            let follow_symlinks = lowered_bool_arg_or(
                values.get(2).cloned(),
                false,
                "fs.root_stat",
                span,
            )?;
            let path = lowered_path_arg(
                values.remove(1),
                "fs.root_stat",
                span,
            )?;
            let root = values.remove(0);
            let rel = pathbuf_from_path_value(&path);
            lowered_runtime_result(
                lowered_fs_root_dir(&self.host_capabilities, &self.resource_owner, &root, span)
                    .and_then(|dir| {
                        fs_module::rooted_stat(dir, &rel, follow_symlinks, span)
                    }),
                span,
            )?
        };
        Ok(ControlFlow::Continue(value))
    }

    pub(super) fn eval_lowered_fs_root_symlink_values(
        &mut self, values: NativeArgumentValues, span: Span,
    ) -> Result<ControlFlow<LoweredValue, LoweredValue>, RuntimeError> {
        let value = {
            let parents =
                lowered_bool_arg_or(values.get(3).cloned(), true, "fs.root_symlink", span)?;
            let overwrite =
                lowered_bool_arg_or(values.get(4).cloned(), false, "fs.root_symlink", span)?;
            let path = lowered_path_arg(
                values.get(2).cloned().expect("checked value length"),
                "fs.root_symlink",
                span,
            )?;
            let target = lowered_path_arg(
                values.get(1).cloned().expect("checked value length"),
                "fs.root_symlink",
                span,
            )?;
            let root = values.first().cloned().expect("checked value length");
            let rel = pathbuf_from_path_value(&path);
            let target_rel = pathbuf_from_path_value(&target);
            lowered_unit_result(
                lowered_fs_root_dir(&self.host_capabilities, &self.resource_owner, &root, span).and_then(
                    |dir| {
                        fs_module::rooted_symlink(
                            dir,
                            &target_rel,
                            &rel,
                            parents,
                            overwrite,
                            span,
                        )
                    },
                ),
            )
        };
        Ok(ControlFlow::Continue(value))
    }

    pub(super) fn eval_lowered_fs_root_install_file_values(
        &mut self, op: RuntimeOp, values: NativeArgumentValues, span: Span,
    ) -> Result<ControlFlow<LoweredValue, LoweredValue>, RuntimeError> {
        let value = {
            let parents = lowered_bool_arg_or(
                values.get(5).cloned(),
                true,
                "fs.root_install_file",
                span,
            )?;
            let overwrite = lowered_bool_arg_or(
                values.get(6).cloned(),
                false,
                "fs.root_install_file",
                span,
            )?;
            let mode = lowered_int_arg(values.get(4).cloned(), "fs.root_install_file", span)?;
            let dest = lowered_path_arg(
                values.get(3).cloned().expect("checked value length"),
                "fs.root_install_file",
                span,
            )?;
            let dest_root = values.get(2).cloned().expect("checked value length");
            let source = lowered_path_arg(
                values.get(1).cloned().expect("checked value length"),
                "fs.root_install_file",
                span,
            )?;
            let source_root = values.first().cloned().expect("checked value length");
            let dest_rel = pathbuf_from_path_value(&dest);
            let source_rel = pathbuf_from_path_value(&source);
            let options = fs_module::RootedInstallOptions {
                mode,
                parents,
                overwrite,
                span,
            };
            let result = match (
                lowered_fs_root_dir(&self.host_capabilities, &self.resource_owner, &source_root, span),
                lowered_fs_root_dir(&self.host_capabilities, &self.resource_owner, &dest_root, span),
            ) {
                (Ok(source_dir), Ok(dest_dir)) if op == RuntimeOp::FsRootInstallFileSha256 => {
                    fs_module::rooted_install_file_sha256(
                        source_dir, &source_rel, dest_dir, &dest_rel, options,
                    )
                    .map(|digest| LoweredValue::Digest(Box::new(digest)))
                }
                (Ok(source_dir), Ok(dest_dir)) => fs_module::rooted_install_file(
                    source_dir, &source_rel, dest_dir, &dest_rel, options,
                )
                .map(|()| LoweredValue::Unit),
                (Err(error), _) | (_, Err(error)) => Err(error),
            };
            match result {
                Ok(value) => lowered_result_ok(value),
                Err(error) => lowered_result_err_value(error),
            }
        };
        Ok(ControlFlow::Continue(value))
    }

    pub(super) fn eval_lowered_fs_copy_tree_values(
        &mut self, values: NativeArgumentValues, span: Span,
    ) -> Result<ControlFlow<LoweredValue, LoweredValue>, RuntimeError> {
        let value = {
            let follow_symlinks =
                lowered_bool_arg_or(values.get(4).cloned(), false, "fs.copy_tree", span)?;
            let overwrite =
                lowered_bool_arg_or(values.get(3).cloned(), false, "fs.copy_tree", span)?;
            let parents =
                lowered_bool_arg_or(values.get(2).cloned(), true, "fs.copy_tree", span)?;
            let dest = lowered_path_arg(
                values.get(1).cloned().expect("checked value length"),
                "fs.copy_tree",
                span,
            )?;
            let source = lowered_path_arg(
                values.first().cloned().expect("checked value length"),
                "fs.copy_tree",
                span,
            )?;
            lowered_runtime_result(
                fs_module::copy_tree(
                    self.host_path(&source),
                    self.host_path(&dest),
                    overwrite,
                    parents,
                    follow_symlinks,
                    span,
                ),
                span,
            )?
        };
        Ok(ControlFlow::Continue(value))
    }

    pub(super) fn eval_lowered_fs_remove_manifest_values(
        &mut self, values: NativeArgumentValues, span: Span,
    ) -> Result<ControlFlow<LoweredValue, LoweredValue>, RuntimeError> {
        let value = {
            let prune_dirs =
                lowered_bool_arg_or(values.get(3).cloned(), true, "fs.remove_manifest", span)?;
            let missing_ok =
                lowered_bool_arg_or(values.get(2).cloned(), false, "fs.remove_manifest", span)?;
            let manifest = lowered_path_list_arg(
                values.get(1).cloned().expect("checked value length"),
                "fs.remove_manifest",
                span,
            )?;
            let root = lowered_path_arg(
                values.first().cloned().expect("checked value length"),
                "fs.remove_manifest",
                span,
            )?;
            lowered_runtime_result(
                fs_module::remove_manifest(
                    self.host_path(&root),
                    manifest,
                    missing_ok,
                    prune_dirs,
                    span,
                ),
                span,
            )?
        };
        Ok(ControlFlow::Continue(value))
    }

    pub(super) fn eval_lowered_fs_install_values(
        &mut self, values: NativeArgumentValues, span: Span,
    ) -> Result<ControlFlow<LoweredValue, LoweredValue>, RuntimeError> {
        let value = {
            let overwrite =
                lowered_bool_arg_or(values.get(4).cloned(), false, "fs.install", span)?;
            let parents =
                lowered_bool_arg_or(values.get(3).cloned(), true, "fs.install", span)?;
            let mode = lowered_int_arg(values.get(2).cloned(), "fs.install", span)?;
            let dest = lowered_path_arg(
                values.get(1).cloned().expect("checked value length"),
                "fs.install",
                span,
            )?;
            let source = lowered_path_arg(
                values.first().cloned().expect("checked value length"),
                "fs.install",
                span,
            )?;
            lowered_unit_result(fs_module::install_file(
                self.host_path(&source),
                self.host_path(&dest),
                mode,
                parents,
                overwrite,
                None,
                None,
                span,
            ))
        };
        Ok(ControlFlow::Continue(value))
    }

    pub(super) fn eval_lowered_fs_install_as_values(
        &mut self, values: NativeArgumentValues, span: Span,
    ) -> Result<ControlFlow<LoweredValue, LoweredValue>, RuntimeError> {
        let value = {
            let overwrite =
                lowered_bool_arg_or(values.get(6).cloned(), false, "fs.install_as", span)?;
            let parents =
                lowered_bool_arg_or(values.get(5).cloned(), true, "fs.install_as", span)?;
            let group = lowered_record_arg(values.get(4).cloned(), "fs.install_as", span)?;
            let owner = lowered_record_arg(values.get(3).cloned(), "fs.install_as", span)?;
            let mode = lowered_int_arg(values.get(2).cloned(), "fs.install_as", span)?;
            let dest = lowered_path_arg(
                values.get(1).cloned().expect("checked value length"),
                "fs.install_as",
                span,
            )?;
            let source = lowered_path_arg(
                values.first().cloned().expect("checked value length"),
                "fs.install_as",
                span,
            )?;
            let owner_uid = record_int_field(&owner, "uid", "fs-install", span)?;
            let group_gid = record_int_field(&group, "gid", "fs-install", span)?;
            lowered_unit_result(fs_module::install_file(
                self.host_path(&source),
                self.host_path(&dest),
                mode,
                parents,
                overwrite,
                Some(owner_uid),
                Some(group_gid),
                span,
            ))
        };
        Ok(ControlFlow::Continue(value))
    }

    pub(super) fn eval_lowered_fs_set_times_values(
        &mut self, mut values: NativeArgumentValues, span: Span,
    ) -> Result<ControlFlow<LoweredValue, LoweredValue>, RuntimeError> {
        let value = {
            let operation = "fs.set_times";
            let times = fs_module::SetTimes {
                atime: fs_module::TimeRequest {
                    ns: lowered_optional_int_arg(values.get(1), operation, span)?,
                    sec: lowered_optional_int_arg(values.get(6), operation, span)?,
                    nsec: lowered_optional_int_arg(values.get(7), operation, span)?,
                    now: lowered_bool_arg_or(values.get(3).cloned(), false, operation, span)?,
                },
                mtime: fs_module::TimeRequest {
                    ns: lowered_optional_int_arg(values.get(2), operation, span)?,
                    sec: lowered_optional_int_arg(values.get(8), operation, span)?,
                    nsec: lowered_optional_int_arg(values.get(9), operation, span)?,
                    now: lowered_bool_arg_or(values.get(4).cloned(), false, operation, span)?,
                },
                follow_symlinks: lowered_bool_arg_or(
                    values.get(5).cloned(),
                    false,
                    operation,
                    span,
                )?,
            };
            let path = lowered_path_arg(values.remove(0), operation, span)?;
            lowered_unit_result(fs_module::set_times(self.host_path(&path), times, span))
        };
        Ok(ControlFlow::Continue(value))
    }

    pub(super) fn eval_lowered_fs_copy_file_values(
        &mut self, mut values: NativeArgumentValues, span: Span,
    ) -> Result<ControlFlow<LoweredValue, LoweredValue>, RuntimeError> {
        let value = {
            let operation = "fs.copy_file";
            let force = lowered_bool_arg_or(values.get(6).cloned(), false, operation, span)?;
            let mode = lowered_optional_int_arg(values.get(5), operation, span)?;
            let overwrite = lowered_bool_arg_or(values.get(4).cloned(), true, operation, span)?;
            let reflink =
                lowered_str_arg_owned(values.get(3).cloned(), "never", operation, span)?;
            let sparse =
                lowered_str_arg_owned(values.get(2).cloned(), "auto", operation, span)?;
            let dest = lowered_path_arg(values.remove(1), operation, span)?;
            let source = lowered_path_arg(values.remove(0), operation, span)?;
            let policies =
                fs_module::Policy::parse(&sparse, "sparse", span).and_then(|sparse| {
                    fs_module::Policy::parse(&reflink, "reflink", span)
                        .map(|reflink| (sparse, reflink))
                });
            match policies {
                Err(error) => lowered_result_err_value(error),
                Ok((sparse, reflink)) => {
                    let (source, dest) = (self.host_path(&source), self.host_path(&dest));
                    let copied = fs_module::copy_file_with(
                        source,
                        dest,
                        fs_module::CopyFile {
                            force,
                            sparse,
                            reflink,
                            overwrite,
                            mode,
                        },
                        &mut || self.signal_ending_wait(),
                        span,
                    );
                    lowered_runtime_result(copied, span)?
                }
            }
        };
        Ok(ControlFlow::Continue(value))
    }

    /// Waits as `time.sleep` does, so a deadline or a cancellation ends the
    /// wait. The outer error unwinds the script; the inner one is the call's
    /// own `Err`. Dropping `file` closes the only descriptor of the lock.
    pub(super) fn lock_file<F: std::os::fd::AsFd>(
        &mut self, file: F, shared: bool, nonblocking: bool, span: Span,
    ) -> Result<Result<F, RuntimeError>, RuntimeError> {
        let since = std::time::Instant::now();
        loop {
            match fs_module::try_lock_file(&file, shared, span) {
                Ok(true) => return Ok(Ok(file)),
                Ok(false) if nonblocking => return Ok(Err(fs_module::lock_held_elsewhere(span))),
                Ok(false) => {}
                Err(error) => return Ok(Err(error)),
            }
            self.service_pending_signal(span)?;
            self.blocking_wait_abort(span)?;
            std::thread::sleep(self.idle_wait(since));
        }
    }

    pub(super) fn eval_lowered_fs_lock_handle_values(
        &mut self, op: RuntimeOp, values: NativeArgumentValues, span: Span,
    ) -> Result<ControlFlow<LoweredValue, LoweredValue>, RuntimeError> {
        let value = {
            let Some(LoweredValue::FsLock(lock)) = values.first() else {
                return Err(RuntimeError::new("type-error", "expected FsLock").with_span(span));
            };
            if !std::sync::Arc::ptr_eq(&lock.owner, &self.resource_owner) {
                return Ok(ControlFlow::Continue(lowered_result_err_value(
                    RuntimeError::new("fs-lock", "lock handle is not active").with_span(span),
                )));
            }
            let Some(index) = lock.id
                .checked_sub(1)
                .and_then(|index| usize::try_from(index).ok())
            else {
                return Ok(ControlFlow::Continue(lowered_result_err_value(
                    RuntimeError::new("fs-lock", "lock handle is not active").with_span(span),
                )));
            };
            if op == RuntimeOp::FsRewriteLocked {
                let Some(data) = values.get(1) else {
                    return Err(RuntimeError::new("type-error", "expected Bytes").with_span(span));
                };
                let data = lowered_bytes_arg(data, "fs.rewrite_locked", span)?;
                let result = match self.host_capabilities.get(&index).map(|entry| &entry.value) {
                    Some(super::super::HostCapability::Lock(file)) => {
                        fs_module::rewrite_locked_file(file, lock.shared, data, span)
                    }
                    _ => Err(RuntimeError::new("fs-lock", "lock handle is not active").with_span(span)),
                };
                return Ok(ControlFlow::Continue(lowered_unit_result(result)));
            }
            if op == RuntimeOp::FsLockIdentity {
                let result = match self.host_capabilities.get(&index).map(|entry| &entry.value) {
                    Some(super::super::HostCapability::Lock(file)) => fs_module::lock_identity(file, span),
                    _ => Err(RuntimeError::new("fs-lock", "lock handle is not active").with_span(span)),
                };
                return Ok(ControlFlow::Continue(lowered_runtime_result(result, span)?));
            }
            let file = match self.take_host_capability(index) {
                Some(super::super::HostCapability::Lock(file)) => file,
                Some(super::super::HostCapability::Root(_) | super::super::HostCapability::File(_) | super::super::HostCapability::Map(_) | super::super::HostCapability::Sqlite(_) | super::super::HostCapability::Socket(_)) => unreachable!("FsLock identity names a lock"),
                None => {
                    if op == RuntimeOp::FsUnlockIfHeld {
                        return Ok(ControlFlow::Continue(lowered_result_ok(LoweredValue::Unit)));
                    }
                    return Ok(ControlFlow::Continue(lowered_result_err_value(
                        RuntimeError::new("fs-lock", "lock handle is not active").with_span(span),
                    )));
                }
            };
            lowered_unit_result(fs_module::unlock_file(&file, span))
        };
        Ok(ControlFlow::Continue(value))
    }

    pub(super) fn eval_lowered_fs_file_values(
        &mut self, op: RuntimeOp, values: NativeArgumentValues, span: Span,
    ) -> Result<ControlFlow<LoweredValue, LoweredValue>, RuntimeError> {
        let value = {
            let Some(LoweredValue::FsFile(file_handle)) = values.first() else {
                return Err(RuntimeError::new("type-error", "expected FsFile").with_span(span));
            };
            if !std::sync::Arc::ptr_eq(&file_handle.owner, &self.resource_owner) {
                return Ok(ControlFlow::Continue(lowered_result_err_value(
                    RuntimeError::new("fs-file", "file handle is not active").with_span(span),
                )));
            }
            let Some(index) = file_handle.id
                .checked_sub(1)
                .and_then(|index| usize::try_from(index).ok())
            else {
                return Ok(ControlFlow::Continue(lowered_result_err_value(
                    RuntimeError::new("fs-file", "file handle is not active").with_span(span),
                )));
            };
            if op == RuntimeOp::FsFileClose || op == RuntimeOp::FsFileCloseIfOpen {
                let closed_ok = op == RuntimeOp::FsFileCloseIfOpen;
                return match self.take_host_capability(index) {
                    Some(super::super::HostCapability::File(file)) => {
                        Ok(ControlFlow::Continue(lowered_unit_result(fs_module::close_file(file, span))))
                    }
                    None if closed_ok => Ok(ControlFlow::Continue(lowered_result_ok(LoweredValue::Unit))),
                    None => Ok(ControlFlow::Continue(lowered_result_err_value(
                        RuntimeError::new("fs-file", "file handle is not active").with_span(span),
                    ))),
                    Some(super::super::HostCapability::Root(_) | super::super::HostCapability::Map(_) | super::super::HostCapability::Lock(_) | super::super::HostCapability::Sqlite(_) | super::super::HostCapability::Socket(_)) => unreachable!("FsFile identity names an open file"),
                };
            }
            let operation = match op {
                RuntimeOp::FsSetRange => "fs.set_range",
                RuntimeOp::FsRangeBlocked => "fs.range_blocked",
                RuntimeOp::FsFileReadAt => "read_at",
                RuntimeOp::FsFileWriteAt => "write_at",
                RuntimeOp::FsFileSize => "size",
                RuntimeOp::FsFileIdentity => "identity",
                RuntimeOp::FsFileResize => "resize",
                RuntimeOp::FsFileSync => "sync",
                RuntimeOp::FsFileSyncData => "sync_data",
                _ => unreachable!("unexpected fs-file operation"),
            };
            let Some(super::super::HostCapability::File(file)) = self.host_capabilities.get(&index).map(|entry| &entry.value) else {
                return Ok(ControlFlow::Continue(lowered_result_err_value(
                    RuntimeError::new("fs-file", "file handle is not active").with_span(span),
                )));
            };
            if op == RuntimeOp::FsSetRange || op == RuntimeOp::FsRangeBlocked {
                let offset = lowered_int_arg(values.get(1).cloned(), operation, span)?;
                let length = lowered_int_arg(values.get(2).cloned(), operation, span)?;
                let mode = lowered_range_mode_arg(values.get(3), operation, span)?;
                if op == RuntimeOp::FsSetRange {
                    lowered_unit_result(fs_module::set_range(file, offset, length, mode, span))
                } else {
                    match fs_module::range_blocked(file, offset, length, mode, span) {
                        Ok(blocked) => lowered_result_ok(LoweredValue::Bool(blocked)),
                        Err(error) => lowered_result_err_value(error),
                    }
                }
            } else if op == RuntimeOp::FsFileReadAt {
                let offset = lowered_byte_count_arg(values.get(1).cloned(), "offset", operation, "fs-file", span)?;
                let length = lowered_byte_count_arg(values.get(2).cloned(), "length", operation, "fs-file", span)?;
                match fs_module::read_at(file, offset, length, span) {
                    Ok(bytes) => lowered_result_ok(LoweredValue::Bytes(bytes.into())),
                    Err(error) => lowered_result_err_value(error),
                }
            } else if op == RuntimeOp::FsFileWriteAt {
                let offset = lowered_byte_count_arg(values.get(1).cloned(), "offset", operation, "fs-file", span)?;
                let data: Vec<u8> = match values.get(2) {
                    Some(LoweredValue::Bytes(bytes)) => bytes.to_vec(),
                    Some(LoweredValue::BytesView(view)) => view.as_slice().to_vec(),
                    Some(LoweredValue::Str(text)) => text.as_bytes().to_vec(),
                    Some(LoweredValue::StrView(view)) => view.as_str().as_bytes().to_vec(),
                    Some(other) => {
                        return Err(RuntimeError::new(
                            "type-error",
                            format!("write_at expected Bytes or Str, found {}", other.type_name()),
                        )
                        .with_span(span));
                    }
                    None => return Err(RuntimeError::new("arity", "write_at expected data").with_span(span)),
                };
                lowered_unit_result(fs_module::write_at(file, offset, &data, span))
            } else if op == RuntimeOp::FsFileSize {
                match fs_module::file_size(file, span) {
                    Ok(size) => lowered_result_ok(LoweredValue::Int(size)),
                    Err(error) => lowered_result_err_value(error),
                }
            } else if op == RuntimeOp::FsFileIdentity {
                return Ok(ControlFlow::Continue(lowered_runtime_result(fs_module::fs_file_identity(file, span), span)?));
            } else if op == RuntimeOp::FsFileResize {
                let size = lowered_byte_count_arg(values.get(1).cloned(), "size", operation, "fs-file", span)?;
                lowered_unit_result(fs_module::resize(file, size, span))
            } else if op == RuntimeOp::FsFileSync {
                let durability = lowered_durability_arg(values.get(1), operation, span)?;
                lowered_unit_result(fs_module::sync_file(file, durability, span))
            } else {
                lowered_unit_result(fs_module::sync_data(file, span))
            }
        };
        Ok(ControlFlow::Continue(value))
    }

    pub(super) fn eval_lowered_fs_map_shared_values(
        &mut self, values: NativeArgumentValues, span: Span,
    ) -> Result<ControlFlow<LoweredValue, LoweredValue>, RuntimeError> {
        let value = {
            let length = lowered_byte_count_arg(
                values.get(1).cloned(),
                "length",
                "fs.map_shared",
                "fs-map",
                span,
            )?;
            let Some(LoweredValue::FsFile(file_handle)) = values.first() else {
                return Err(RuntimeError::new("type-error", "expected FsFile").with_span(span));
            };
            if !std::sync::Arc::ptr_eq(&file_handle.owner, &self.resource_owner) {
                return Ok(ControlFlow::Continue(lowered_result_err_value(
                    RuntimeError::new("fs-file", "file handle is not active").with_span(span),
                )));
            }
            let Some(index) = file_handle
                .id
                .checked_sub(1)
                .and_then(|index| usize::try_from(index).ok())
            else {
                return Ok(ControlFlow::Continue(lowered_result_err_value(
                    RuntimeError::new("fs-file", "file handle is not active").with_span(span),
                )));
            };
            let mapped = match self.host_capabilities.get(&index).map(|entry| &entry.value) {
                Some(super::super::HostCapability::File(file)) => {
                    fs_module::map_shared(file, length, span)
                }
                _ => {
                    return Ok(ControlFlow::Continue(lowered_result_err_value(
                        RuntimeError::new("fs-file", "file handle is not active").with_span(span),
                    )));
                }
            };
            match mapped {
                Ok(mapping) => {
                    let id = self.push_host_capability(super::super::HostCapability::Map(mapping));
                    lowered_result_ok(LoweredValue::SharedMap(super::super::SharedMapValue {
                        id,
                        owner: self.resource_owner.clone(),
                    }))
                }
                Err(error) => lowered_result_err_value(error),
            }
        };
        Ok(ControlFlow::Continue(value))
    }

    #[cfg(target_os = "linux")]
    pub(super) fn eval_lowered_kvm_map_vcpu(
        &mut self, values: NativeArgumentValues, span: Span,
    ) -> Result<LoweredValue, RuntimeError> {
        const OP: &str = "linux.kvm_map_vcpu";
        let kvm = lowered_descriptor_arg(values.first().cloned(), OP, span)?;
        let vcpu = lowered_descriptor_arg(values.get(1).cloned(), OP, span)?;
        Ok(match fs_module::map_vcpu(kvm, vcpu, span) {
            Ok(mapping) => {
                let id = self.push_host_capability(super::super::HostCapability::Map(mapping));
                lowered_result_ok(LoweredValue::SharedMap(super::super::SharedMapValue {
                    id,
                    owner: self.resource_owner.clone(),
                }))
            }
            Err(error) => lowered_result_err_value(error),
        })
    }

    #[cfg(target_os = "linux")]
    pub(super) fn eval_lowered_kvm_set_memory(
        &mut self, values: NativeArgumentValues, span: Span,
    ) -> Result<LoweredValue, RuntimeError> {
        const OP: &str = "linux.kvm_set_memory";
        let count = |index: usize, name| lowered_byte_count_arg(values.get(index).cloned(), name, OP, "linux-kvm", span);
        let vm = lowered_descriptor_arg(values.first().cloned(), OP, span)?;
        let number = u32::try_from(count(1, "slot")?)
            .map_err(|_| RuntimeError::new("invalid-argument", "slot is out of range").with_span(span))?;
        let slot = crate::modules::linux::kvm::Slot {
            number,
            guest_address: count(2, "guest_address")?,
            length: count(5, "length")?,
            log_dirty: lowered_bool_arg_or(values.get(6).cloned(), false, OP, span)?,
            read_only: lowered_bool_arg_or(values.get(7).cloned(), false, OP, span)?,
        };
        let offset = count(4, "offset")?;
        let registered = self.lowered_active_map(values.get(3), span)?
            .and_then(|mapping| mapping.register(vm, &slot, offset, span));
        Ok(lowered_unit_result(registered))
    }

    #[cfg(target_os = "linux")]
    pub(super) fn eval_lowered_kvm_vcpu(
        &mut self, op: RuntimeOp, values: NativeArgumentValues, span: Span,
    ) -> Result<LoweredValue, RuntimeError> {
        let vcpu = match self.lowered_active_map(values.first(), span)?.and_then(|mapping| mapping.vcpu(span)) {
            Ok(vcpu) => vcpu,
            Err(error) => return Ok(lowered_result_err_value(error)),
        };
        let done = match op {
            RuntimeOp::LinuxKvmExitDescriptor => {
                vcpu.exit_descriptor().map(|descriptor| LoweredValue::Int(std::os::fd::IntoRawFd::into_raw_fd(descriptor).into()))
            }
            RuntimeOp::LinuxKvmRun => vcpu.run().map(|()| LoweredValue::Unit),
            RuntimeOp::LinuxKvmTakeExit => vcpu.take_exit().map(LoweredValue::Bool),
            RuntimeOp::LinuxKvmStop => vcpu.stop().map(LoweredValue::Bool),
            _ => unreachable!("unexpected vCPU operation"),
        };
        Ok(match done {
            Ok(value) => lowered_result_ok(value),
            Err(error) => lowered_result_err_value(RuntimeError::host("linux-kvm", &error).with_span(span)),
        })
    }

    /// The mapping a SharedMap names, or the error of one that is closed.
    #[cfg(target_os = "linux")]
    fn lowered_active_map(
        &self, value: Option<&LoweredValue>, span: Span,
    ) -> Result<Result<&fs_module::SharedMapping, RuntimeError>, RuntimeError> {
        let Some(LoweredValue::SharedMap(handle)) = value else {
            return Err(RuntimeError::new("type-error", "expected SharedMap").with_span(span));
        };
        let mapping = std::sync::Arc::ptr_eq(&handle.owner, &self.resource_owner)
            .then(|| handle.id.checked_sub(1).and_then(|index| usize::try_from(index).ok()))
            .flatten()
            .and_then(|index| self.host_capabilities.get(&index));
        Ok(match mapping {
            Some(super::super::OwnedHostCapability { value: super::super::HostCapability::Map(mapping), .. }) => Ok(mapping),
            _ => Err(RuntimeError::new("fs-map", "shared map is not active").with_span(span)),
        })
    }

    pub(super) fn eval_lowered_fs_map_values(
        &mut self, op: RuntimeOp, values: NativeArgumentValues, span: Span,
    ) -> Result<ControlFlow<LoweredValue, LoweredValue>, RuntimeError> {
        let value = {
            let Some(LoweredValue::SharedMap(map_handle)) = values.first() else {
                return Err(RuntimeError::new("type-error", "expected SharedMap").with_span(span));
            };
            if !std::sync::Arc::ptr_eq(&map_handle.owner, &self.resource_owner) {
                return Ok(ControlFlow::Continue(lowered_result_err_value(
                    RuntimeError::new("fs-map", "shared map is not active").with_span(span),
                )));
            }
            let Some(index) = map_handle
                .id
                .checked_sub(1)
                .and_then(|index| usize::try_from(index).ok())
            else {
                return Ok(ControlFlow::Continue(lowered_result_err_value(
                    RuntimeError::new("fs-map", "shared map is not active").with_span(span),
                )));
            };
            if op == RuntimeOp::FsMapClose || op == RuntimeOp::FsMapCloseIfOpen {
                let closed_ok = op == RuntimeOp::FsMapCloseIfOpen;
                let closed = match self.host_capabilities.get_mut(&index).map(|entry| &mut entry.value) {
                    Some(super::super::HostCapability::Map(mapping)) => Some(mapping.close(span)),
                    Some(
                        super::super::HostCapability::Root(_)
                        | super::super::HostCapability::File(_)
                        | super::super::HostCapability::Lock(_)
                        | super::super::HostCapability::Sqlite(_)
                        | super::super::HostCapability::Socket(_),
                    ) => unreachable!("SharedMap identity names a mapping"),
                    None => None,
                };
                return Ok(ControlFlow::Continue(match closed {
                    Some(Ok(())) => {
                        // The mapping is unmapped; release the capability that owned it.
                        let _ = self.take_host_capability(index);
                        lowered_result_ok(LoweredValue::Unit)
                    }
                    // A refused close leaves the mapping live so it can be closed later.
                    Some(Err(error)) => lowered_result_err_value(error),
                    None if closed_ok => lowered_result_ok(LoweredValue::Unit),
                    None => lowered_result_err_value(
                        RuntimeError::new("fs-map", "shared map is not active").with_span(span),
                    ),
                }));
            }
            let Some(super::super::HostCapability::Map(mapping)) = self
                .host_capabilities
                .get(&index)
                .map(|entry| &entry.value)
            else {
                return Ok(ControlFlow::Continue(lowered_result_err_value(
                    RuntimeError::new("fs-map", "shared map is not active").with_span(span),
                )));
            };
            let operation = match op {
                RuntimeOp::FsMapLen => "length",
                RuntimeOp::FsMapReadAt => "read_at",
                RuntimeOp::FsMapWriteAt => "write_at",
                RuntimeOp::FsMapLoadU16 => "load_u16",
                RuntimeOp::FsMapLoadU32 => "load_u32",
                RuntimeOp::FsMapStoreU16 => "store_u16",
                RuntimeOp::FsMapStoreU32 => "store_u32",
                RuntimeOp::FsMapFence => "fence",
                _ => unreachable!("unexpected shared map operation"),
            };
            if op == RuntimeOp::FsMapLen {
                match i64::try_from(mapping.len()) {
                    Ok(length) => lowered_result_ok(LoweredValue::Int(length)),
                    Err(_) => lowered_result_err_value(
                        RuntimeError::new(
                            "fs-map",
                            "mapped length exceeds a signed 64-bit byte count",
                        )
                        .with_span(span),
                    ),
                }
            } else if op == RuntimeOp::FsMapReadAt {
                let offset = lowered_byte_count_arg(
                    values.get(1).cloned(),
                    "offset",
                    operation,
                    "fs-map",
                    span,
                )?;
                let length = lowered_byte_count_arg(
                    values.get(2).cloned(),
                    "length",
                    operation,
                    "fs-map",
                    span,
                )?;
                match mapping.read_bytes(offset, length, span) {
                    Ok(bytes) => lowered_result_ok(LoweredValue::Bytes(bytes.into())),
                    Err(error) => lowered_result_err_value(error),
                }
            } else if op == RuntimeOp::FsMapWriteAt {
                let offset = lowered_byte_count_arg(
                    values.get(1).cloned(),
                    "offset",
                    operation,
                    "fs-map",
                    span,
                )?;
                let data: Vec<u8> = match values.get(2) {
                    Some(LoweredValue::Bytes(bytes)) => bytes.to_vec(),
                    Some(LoweredValue::BytesView(view)) => view.as_slice().to_vec(),
                    Some(other) => {
                        return Err(RuntimeError::new(
                            "type-error",
                            format!("write_at expected Bytes, found {}", other.type_name()),
                        )
                        .with_span(span));
                    }
                    None => {
                        return Err(
                            RuntimeError::new("arity", "write_at expected data").with_span(span)
                        );
                    }
                };
                lowered_unit_result(mapping.write_bytes(offset, &data, span))
            } else if op == RuntimeOp::FsMapLoadU16 {
                let offset = lowered_byte_count_arg(
                    values.get(1).cloned(),
                    "offset",
                    operation,
                    "fs-map",
                    span,
                )?;
                let order = lowered_memory_order_arg(values.get(2), operation, span)?;
                match mapping.load_u16(offset, order, span) {
                    Ok(halfword) => lowered_result_ok(LoweredValue::Int(i64::from(halfword))),
                    Err(error) => lowered_result_err_value(error),
                }
            } else if op == RuntimeOp::FsMapLoadU32 {
                let offset = lowered_byte_count_arg(
                    values.get(1).cloned(),
                    "offset",
                    operation,
                    "fs-map",
                    span,
                )?;
                let order = lowered_memory_order_arg(values.get(2), operation, span)?;
                match mapping.load_u32(offset, order, span) {
                    Ok(word) => lowered_result_ok(LoweredValue::Int(i64::from(word))),
                    Err(error) => lowered_result_err_value(error),
                }
            } else if op == RuntimeOp::FsMapStoreU16 {
                let offset = lowered_byte_count_arg(
                    values.get(1).cloned(),
                    "offset",
                    operation,
                    "fs-map",
                    span,
                )?;
                let stored = lowered_byte_count_arg(
                    values.get(2).cloned(),
                    "value",
                    operation,
                    "fs-map",
                    span,
                )?;
                let order = lowered_memory_order_arg(values.get(3), operation, span)?;
                lowered_unit_result(mapping.store_u16(offset, stored, order, span))
            } else if op == RuntimeOp::FsMapStoreU32 {
                let offset = lowered_byte_count_arg(
                    values.get(1).cloned(),
                    "offset",
                    operation,
                    "fs-map",
                    span,
                )?;
                let stored = lowered_byte_count_arg(
                    values.get(2).cloned(),
                    "value",
                    operation,
                    "fs-map",
                    span,
                )?;
                let order = lowered_memory_order_arg(values.get(3), operation, span)?;
                lowered_unit_result(mapping.store_u32(offset, stored, order, span))
            } else {
                let order = lowered_memory_order_arg(values.get(1), operation, span)?;
                lowered_unit_result(fs_module::fence_map(order, span))
            }
        };
        Ok(ControlFlow::Continue(value))
    }
}

#[cfg(target_os = "linux")]
fn lowered_descriptor_arg(value: Option<LoweredValue>, operation: &str, span: Span) -> Result<i32, RuntimeError> {
    i32::try_from(lowered_int_arg(value, operation, span)?).ok().filter(|fd| *fd >= 0).ok_or_else(|| {
        RuntimeError::new("invalid-argument", "fd must be a non-negative descriptor number").with_span(span)
    })
}

fn lowered_byte_count_arg(
    value: Option<LoweredValue>,
    name: &str,
    operation: &str,
    kind: &'static str,
    span: Span,
) -> Result<u64, RuntimeError> {
    let value = lowered_int_arg(value, operation, span)?;
    u64::try_from(value).map_err(|_| {
        RuntimeError::new(kind, format!("{name} must not be negative")).with_span(span)
    })
}
