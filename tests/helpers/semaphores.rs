//! A System V semaphore pair with one process blocked on each element, for the
//! tests of the kernel's waiter counts.
//!
//! `semaphore-keeper` starts both waiters, reports the state the kernel sees,
//! answers `snapshot`, and stops the waiters and removes the set on `DONE`, at
//! the end of input, after a failure, and on TERM, INT or HUP.
//! `semaphore-probe ID` reports whether a set still exists.

use std::ffi::OsString;
use std::io::{self, Read};
use std::os::fd::AsFd;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use rustix::process::{Pid, Signal};

use crate::keeper::{Control, Stop, as_identity, checked, conclude, reply, unblock_signals};
use crate::unprivileged;

const OWNER: u32 = 10001;

pub(crate) fn operate(id: i32, index: u16, change: i16) -> Result<(), String> {
    let mut operation = libc::sembuf {
        sem_num: index,
        sem_op: change,
        sem_flg: 0,
    };
    // SAFETY: the count matches the one live operation.
    checked(unsafe { libc::semop(id, &mut operation, 1) }, "semop").map(drop)
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Element {
    pub(crate) value: i32,
    waiting_for_increase: i32,
    waiting_for_zero: i32,
    pid: i32,
}

impl Element {
    fn read(id: i32, index: i32) -> Result<Self, String> {
        // SAFETY: these semctl commands take no fourth argument.
        let get = |command, name| checked(unsafe { libc::semctl(id, index, command) }, name);
        Ok(Self {
            value: get(libc::GETVAL, "GETVAL")?,
            waiting_for_increase: get(libc::GETNCNT, "GETNCNT")?,
            waiting_for_zero: get(libc::GETZCNT, "GETZCNT")?,
            pid: get(libc::GETPID, "GETPID")?,
        })
    }

    pub(crate) fn pair(id: i32) -> Result<[Self; 2], String> {
        Ok([Self::read(id, 0)?, Self::read(id, 1)?])
    }

    pub(crate) fn json(self) -> String {
        format!(
            "{{\"value\":{},\"waiting_for_increase\":{},\"waiting_for_zero\":{},\"pid\":{}}}",
            self.value, self.waiting_for_increase, self.waiting_for_zero, self.pid,
        )
    }
}

struct Keeper {
    id: Option<i32>,
    waiters: Vec<Child>,
}

impl Keeper {
    fn elements(id: i32) -> Result<[Element; 2], String> {
        as_identity(OWNER, OWNER, || Element::pair(id))
    }

    fn state(&self, id: i32, elements: [Element; 2]) -> String {
        let waiters: Vec<String> = self.waiters.iter().map(|waiter| waiter.id().to_string()).collect();
        format!(
            "{{\"pid\":{},\"owner_uid\":{OWNER},\"owner_gid\":{OWNER},\"semaphore_id\":{id},\
             \"waiters\":[{}],\"elements\":[{}]}}",
            std::process::id(),
            waiters.join(","),
            elements.map(Element::json).join(","),
        )
    }

    fn start_waiters(&mut self, control: &Control, id: i32) -> Result<(), Stop> {
        let program = std::env::current_exe().map_err(|error| error.to_string())?;
        for index in ["0", "1"] {
            let waiter = Command::new("/bin/setpriv")
                .args([format!("--reuid={OWNER}"), format!("--regid={OWNER}")])
                .args(["--clear-groups", "--bounding-set=-all", "--inh-caps=-all"])
                .args(["--ambient-caps=-all", "--no-new-privs", "--"])
                .arg(&program)
                .args(["semaphore-waiter", &id.to_string(), index])
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .spawn()
                .map_err(|error| format!("start waiter: {error}"))?;
            self.waiters.push(waiter);
        }
        let deadline = Instant::now() + Duration::from_secs(5);
        for waiter in &mut self.waiters {
            let mut output = waiter.stdout.take().ok_or("the waiter has no pipe".to_string())?;
            if !control.wait(Some(output.as_fd()), Some(deadline))? {
                return Err(Stop::Failed("waiter children did not report setup readiness".to_string()));
            }
            let mut ready = [0_u8; 1];
            let count = output.read(&mut ready).map_err(|error| error.to_string())?;
            if ready[..count] != *b"R" {
                return Err(Stop::Failed(format!("waiter {} exited before setup readiness", waiter.id())));
            }
        }
        Ok(())
    }

    /// Waits until the kernel counts both waiters, then checks its whole state.
    fn wait_for_kernel(&mut self, control: &Control, id: i32) -> Result<[Element; 2], Stop> {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            for waiter in &mut self.waiters {
                if waiter.try_wait().map_err(|error| error.to_string())?.is_some() {
                    return Err(Stop::Failed(format!("waiter {} exited before kernel readiness", waiter.id())));
                }
            }
            let elements = Self::elements(id)?;
            let counts = elements.map(|element| (element.waiting_for_increase, element.waiting_for_zero));
            if counts == [(1, 0), (0, 1)] {
                let last = [self.waiters[0].id() as i32, self.waiters[1].id() as i32];
                if elements.map(|element| (element.value, element.pid)) != [(0, last[0]), (1, last[1])] {
                    let found = elements.map(Element::json).join(",");
                    return Err(Stop::Failed(format!("kernel waiter state differs from the registered children: {found}")));
                }
                return Ok(elements);
            }
            if Instant::now() >= deadline {
                let found = elements.map(Element::json).join(",");
                return Err(Stop::Failed(format!("kernel did not report both blocked semaphore operations: {found}")));
            }
            control.wait(None, Some(Instant::now() + Duration::from_millis(5)))?;
        }
    }

    fn serve(&mut self, control: &mut Control) -> Result<(), Stop> {
        let id = as_identity(OWNER, OWNER, || {
            // SAFETY: semget takes only integers.
            let id = unsafe { libc::semget(libc::IPC_PRIVATE, 2, libc::IPC_CREAT | 0o600) };
            checked(id, "semget")
        })?;
        self.id = Some(id);
        self.start_waiters(control, id)?;
        let elements = self.wait_for_kernel(control, id)?;
        reply(&self.state(id, elements))?;
        loop {
            match control.request()?.as_deref() {
                None | Some("DONE") => return Ok(()),
                Some("snapshot") => reply(&self.state(id, Self::elements(id)?))?,
                Some(request) => {
                    return Err(Stop::Failed(format!("unknown fixture request {request:?}")));
                }
            }
        }
    }

    fn cleanup(&mut self) -> Result<(), String> {
        let waiters = self.stop_waiters();
        let removed = match self.id.take() {
            Some(id) => as_identity(OWNER, OWNER, || {
                // SAFETY: IPC_RMID ignores the fourth argument.
                checked(unsafe { libc::semctl(id, 0, libc::IPC_RMID) }, "IPC_RMID").map(drop)
            }),
            None => Ok(()),
        };
        waiters.and(removed)
    }

    fn stop_waiters(&mut self) -> Result<(), String> {
        for waiter in &self.waiters {
            if let Some(pid) = Pid::from_raw(waiter.id() as i32) {
                let _ = rustix::process::kill_process(pid, Signal::TERM);
            }
        }
        let deadline = Instant::now() + Duration::from_secs(1);
        for mut waiter in self.waiters.drain(..) {
            while waiter.try_wait().map_err(|error| error.to_string())?.is_none() {
                if Instant::now() >= deadline {
                    waiter.kill().map_err(|error| error.to_string())?;
                    waiter.wait().map_err(|error| error.to_string())?;
                    break;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        Ok(())
    }
}

pub(crate) fn keeper() -> Result<(), String> {
    let mut control = Control::start()?;
    let mut keeper = Keeper {
        id: None,
        waiters: Vec::new(),
    };
    let outcome = keeper.serve(&mut control);
    let cleanup = keeper.cleanup();
    conclude(outcome, cleanup)
}

fn number<T: std::str::FromStr>(
    args: &mut impl Iterator<Item = OsString>,
    name: &str,
) -> Result<T, String> {
    args.next()
        .and_then(|arg| arg.to_str()?.parse().ok())
        .ok_or_else(|| format!("{name} is required"))
}

/// `semaphore-waiter ID INDEX`, which the keeper starts as the owner: makes
/// itself the element's last process, writes `R`, then blocks until killed.
pub(crate) fn waiter(mut args: impl Iterator<Item = OsString>) -> Result<(), String> {
    unblock_signals()?;
    let id = number(&mut args, "semaphore ID")?;
    let index = number(&mut args, "semaphore index")?;
    unprivileged::capabilities(OWNER)?;
    operate(id, index, 1)?;
    let blocked = match index {
        0 => {
            operate(id, index, -1)?;
            -1
        }
        1 => 0,
        _ => return Err(format!("unsupported semaphore index {index}")),
    };
    rustix::io::write(io::stdout(), b"R").map_err(|error| format!("report readiness: {error}"))?;
    operate(id, index, blocked)?;
    Err("blocked semop unexpectedly completed".to_string())
}

pub(crate) fn probe(mut args: impl Iterator<Item = OsString>) -> Result<(), String> {
    let id: i32 = number(&mut args, "semaphore ID")?;
    // SAFETY: GETVAL takes no fourth argument.
    let value = unsafe { libc::semctl(id, 0, libc::GETVAL) };
    if value >= 0 {
        return reply(&format!("{{\"exists\":true,\"errno\":null,\"value\":{value}}}"));
    }
    let error = io::Error::last_os_error();
    if error.raw_os_error() != Some(libc::EINVAL) {
        return Err(format!("GETVAL: {error}"));
    }
    reply(&format!("{{\"exists\":false,\"errno\":{},\"value\":null}}", libc::EINVAL))
}
