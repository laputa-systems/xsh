//! A shared-memory segment that belongs to a user without any capability.

use std::io;

use crate::keeper::{Control, Stop, checked, conclude, reply};

const OWNER: u32 = 10002;

/// The five capability sets of this process by name, after a check that they
/// are empty, that all its user and group IDs are `id`, and that it has no
/// supplementary groups.
pub(crate) fn capabilities(id: u32) -> Result<Vec<(String, String)>, String> {
    let status = std::fs::read_to_string("/proc/self/status").map_err(|error| error.to_string())?;
    let mut sets = Vec::new();
    let expected = vec![id.to_string(); 4];
    for (name, value) in status.lines().filter_map(|line| line.split_once(':')) {
        let valid = match name {
            "Uid" | "Gid" => value.split_ascii_whitespace().eq(&expected),
            "Groups" => value.trim().is_empty(),
            "CapInh" | "CapPrm" | "CapEff" | "CapBnd" | "CapAmb" => {
                sets.push((name.to_string(), value.trim().to_string()));
                u64::from_str_radix(value.trim(), 16) == Ok(0)
            }
            _ => true,
        };
        if !valid {
            return Err(format!("expected an unprivileged process of {id}, found {name}:{value}"));
        }
    }
    if sets.len() != 5 {
        return Err("the kernel did not report all capability sets".to_string());
    }
    Ok(sets)
}

fn serve(control: &mut Control, id: i32, sets: &[(String, String)]) -> Result<(), Stop> {
    let sets: Vec<String> = sets.iter().map(|(name, value)| format!("\"{name}\":\"{value}\"")).collect();
    reply(&format!(
        "{{\"pid\":{},\"id\":{id},\"uid\":{OWNER},\"capabilities\":{{{}}}}}",
        std::process::id(),
        sets.join(","),
    ))?;
    match control.request()?.as_deref() {
        Some("DONE") => Ok(()),
        _ => Err(Stop::Failed("identity IPC keeper expected DONE".to_string())),
    }
}

/// `unprivileged-ipc-keeper` holds the segment until `DONE` and removes it on
/// every way out short of SIGKILL.
pub(crate) fn keeper() -> Result<(), String> {
    let sets = capabilities(OWNER)?;
    let mut control = Control::start()?;
    // SAFETY: shmget takes only integers.
    let id = unsafe { libc::shmget(libc::IPC_PRIVATE, 4096, libc::IPC_CREAT | 0o600) };
    let id = checked(id, "shmget")?;
    let outcome = serve(&mut control, id, &sets);
    // SAFETY: IPC_RMID ignores the status pointer.
    let removed = unsafe { libc::shmctl(id, libc::IPC_RMID, std::ptr::null_mut()) };
    let removed = if removed == 0 {
        Ok(())
    } else {
        Err(format!("IPC_RMID: {}", io::Error::last_os_error()))
    };
    conclude(outcome, removed)
}
