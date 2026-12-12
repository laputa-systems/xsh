use xsh::host::json::Value as JsonValue;
use super::Evaluator;
use crate::runtime::value::RuntimeError;
use crate::source::Span;
#[cfg(feature = "native-tests")]
use std::collections::BTreeMap;

/// The native-test double for the `linux` module. While installed, every
/// `linux.*` entry returns fixed values instead of touching the host and
/// appends one JSON line per call to `log`. Only the test harness installs it
/// (`test.linux_fake` and the scripts that test runs); no environment variable
/// or production flag reaches it.
#[cfg(feature = "native-tests")]
#[derive(Clone, Debug, Default)]
pub struct LinuxFake {
    values: BTreeMap<&'static str, String>,
    replayed: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

#[cfg(feature = "native-tests")]
impl LinuxFake {
    /// Settings a fake accepts: the call log path, the fixed values some
    /// queries report, `storage_fixture`, the file of recorded device
    /// command/response pairs that answers the storage transport primitives,
    /// and `netlink_fixture`, the file of recorded netlink exchanges that
    /// answers the netlink primitives.
    pub const KEYS: [&'static str; 10] = [
        "log",
        "storage_fixture",
        "netlink_fixture",
        "network_replay",
        "root_device",
        "sysctl_value",
        "file_attrs_flags",
        "file_version",
        "file_project",
        "hwclock_epoch_ms",
    ];

    pub fn set(&mut self, key: &str, value: impl Into<String>) -> Result<(), String> {
        let Some(key) = Self::KEYS.into_iter().find(|known| *known == key) else {
            return Err(format!(
                "unknown linux fake setting `{key}`; expected one of {}",
                Self::KEYS.join(", ")
            ));
        };
        let value = value.into();
        if key == "file_project" {
            let project = value.parse::<u32>().map_err(|_| "linux fake file_project must fit in u32".to_string())?;
            self.values.insert(key, project.to_string());
        } else {
            self.values.insert(key, value);
        }
        Ok(())
    }

    pub fn finish_replay(&self) -> Result<(), String> {
        match self.values.get("network_replay") {
            Some(path) => crate::modules::linux::net_prim_replay_unconsumed(
                std::path::Path::new(path),
                self.replayed.load(std::sync::atomic::Ordering::SeqCst),
            ),
            None => Ok(()),
        }
    }

    /// Like `finish_replay`, but only when the caller consumed at least one
    /// observation itself.
    pub fn finish_body_replay(&self) -> Result<(), String> {
        if self.replayed.load(std::sync::atomic::Ordering::SeqCst) == 0 {
            return Ok(());
        }
        self.finish_replay()
    }

    pub fn settings(&self) -> impl Iterator<Item = (&'static str, &str)> {
        self.values
            .iter()
            .map(|(key, value)| (*key, value.as_str()))
    }
}

impl Evaluator {
    #[cfg(feature = "native-tests")]
    pub fn with_linux_fake(mut self, fake: LinuxFake) -> Self {
        self.linux_fake = Some(std::sync::Arc::new(fake));
        self
    }

    /// One fake setting, or `None` when no fake is installed. Builds without
    /// `native-tests` have no fake at all.
    fn linux_fake_setting(&self, key: &str) -> Option<&str> {
        #[cfg(feature = "native-tests")]
        return self
            .linux_fake
            .as_deref()?
            .values
            .get(key)
            .map(String::as_str);
        #[cfg(not(feature = "native-tests"))]
        {
            let _ = key;
            None
        }
    }

    pub(in crate::runtime::eval) fn linux_fake_active(&self) -> bool {
        #[cfg(feature = "native-tests")]
        return self.linux_fake.is_some();
        #[cfg(not(feature = "native-tests"))]
        false
    }

    /// Runs a storage transport primitive. Under a fake it answers from the
    /// recorded fixture and logs the call; it never reaches a descriptor.
    pub(in crate::runtime::eval) fn linux_storage_call(
        &self,
        op: crate::modules::RuntimeOp,
        values: &[Option<crate::runtime::value::Value>],
        span: Span,
    ) -> Result<crate::runtime::value::Value, RuntimeError> {
        use crate::modules::linux::storage;
        let backend = if !self.linux_fake_active() {
            storage::Backend::Kernel
        } else {
            match self.linux_fake_setting("storage_fixture") {
                Some(path) => storage::Backend::Fixture(std::path::PathBuf::from(path)),
                None => storage::Backend::FixtureMissing,
            }
        };
        if self.linux_fake_active() {
            let fd = match values.first() {
                Some(Some(crate::runtime::value::Value::Int(fd))) => fd.to_string(),
                _ => String::new(),
            };
            let name = storage::label(op).expect("storage primitive expected");
            self.linux_fake_log(name, &[("fd", fd)], span)?;
        }
        storage::call(op, values, &backend, span)
    }

    /// Answers a netlink primitive from the recorded `netlink_fixture` and
    /// logs the call. `None` means the fake has no netlink fixture or the
    /// descriptor is not one the fake opened, so the real primitive runs.
    pub(in crate::runtime::eval) fn linux_netlink_fake_call(
        &self,
        op: crate::modules::RuntimeOp,
        values: &[Option<crate::runtime::value::Value>],
        span: Span,
    ) -> Option<Result<crate::runtime::value::Value, RuntimeError>> {
        if self.linux_network_replay_active() {
            return Some(self.linux_network_replay_call(op, values, span));
        }
        let fixture = self.linux_fake_setting("netlink_fixture")?;
        let mut log = |name: &str, fields: &[(&str, String)]| self.linux_fake_log(name, fields, span);
        crate::modules::linux::net_prim_fake_call(
            op,
            values,
            std::path::Path::new(fixture),
            &mut log,
            span,
        )
    }

    pub(in crate::runtime::eval) fn linux_network_replay_active(&self) -> bool {
        self.linux_fake_setting("network_replay").is_some()
    }

    pub(in crate::runtime::eval) fn linux_network_replay_call(
        &self,
        op: crate::modules::RuntimeOp,
        values: &[Option<crate::runtime::value::Value>],
        span: Span,
    ) -> Result<crate::runtime::value::Value, RuntimeError> {
        #[cfg(feature = "native-tests")]
        {
            let fake = self.linux_fake.as_deref().expect("network replay needs a linux fake");
            let fixture = self.linux_fake_setting("network_replay").expect("network replay is installed");
            let mut log = |name: &str, fields: &[(&str, String)]| self.linux_fake_log(name, fields, span);
            crate::modules::linux::net_prim_replay_call(
                op,
                values,
                std::path::Path::new(fixture),
                &fake.replayed,
                &mut log,
                span,
            )
        }
        #[cfg(not(feature = "native-tests"))]
        {
            let _ = (op, values);
            Err(RuntimeError::new("linux-netlink-replay", "network replay needs the native test build".to_string()).with_span(span))
        }
    }

    pub(in crate::runtime::eval) fn linux_fake_value(&self, key: &str, default: &str) -> String {
        self.linux_fake_setting(key).unwrap_or(default).to_string()
    }

    pub(in crate::runtime::eval) fn linux_fake_log(
        &self,
        op: &str,
        fields: &[(&str, String)],
        span: Span,
    ) -> Result<(), RuntimeError> {
        let Some(path) = self.linux_fake_setting("log") else {
            return Ok(());
        };
        append_fake_log(path, "linux-fake-log", op, fields, span)
    }

    pub(in crate::runtime::eval) fn linux_fake_log_with_bytes(
        &self,
        op: &str,
        fields: &[(&str, String)],
        byte_fields: &[(&str, &[u8])],
        span: Span,
    ) -> Result<(), RuntimeError> {
        let Some(path) = self.linux_fake_setting("log") else {
            return Ok(());
        };
        append_fake_log_with_bytes(path, "linux-fake-log", op, fields, byte_fields, span)
    }
}

/// Append one JSON line naming `op` and its `fields` to a test fake's call log,
/// creating missing parent directories. Failures raise `kind`.
pub(super) fn append_fake_log(
    path: &str,
    kind: &'static str,
    op: &str,
    fields: &[(&str, String)],
    span: Span,
) -> Result<(), RuntimeError> {
    append_fake_log_with_bytes(path, kind, op, fields, &[], span)
}

pub(super) fn append_fake_log_with_bytes(
    path: &str,
    kind: &'static str,
    op: &str,
    fields: &[(&str, String)],
    byte_fields: &[(&str, &[u8])],
    span: Span,
) -> Result<(), RuntimeError> {
    let path = std::path::PathBuf::from(path);
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|error| RuntimeError::host(kind, &error).with_span(span))?;
    }
    let mut json_fields = Vec::with_capacity(fields.len() + byte_fields.len() + 1);
    json_fields.push(("op".to_string(), JsonValue::from(op)));
    for (name, value) in fields {
        json_fields.push((
            (*name).to_string(),
            JsonValue::from(value.clone()),
        ));
    }
    for (name, bytes) in byte_fields {
        json_fields.push((
            (*name).to_string(),
            (
                bytes.iter().map(|byte| JsonValue::from(u64::from(*byte)))).collect::<JsonValue>(),
        ));
    }
    let line =
        xsh::host::json::encode(&(json_fields).into_iter().collect::<std::collections::BTreeMap<String, JsonValue>>().into_iter().collect::<JsonValue>()).expect("host JSON document must be encodable");
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|error| RuntimeError::host(kind, &error).with_span(span))?;
    writeln!(file, "{line}").map_err(|error| RuntimeError::host(kind, &error).with_span(span))
}
