//! KVM operations that the guarded ioctl cannot express as a plain buffer:
//! guest memory slots, the dirty log, the run page of a vCPU, and running a
//! vCPU without blocking the evaluator.
//!
//! The mapped run page is the script's handle to a vCPU. A script can close,
//! reuse and duplicate descriptor numbers, so nothing here remembers one: the
//! handle holds its own descriptor. A running vCPU occupies a thread that ends
//! with the handle. Its registers may be touched only while it is stopped,
//! which the guarded ioctl enforces through [`while_stopped`].

use rustix::mm::{MapFlags, ProtFlags, mmap};
use rustix::net::{RecvFlags, SendFlags, recv, send};
use std::io;
use std::os::fd::{AsFd as _, AsRawFd as _, OwnedFd, RawFd};
use std::os::unix::net::UnixDatagram;
use std::os::unix::thread::JoinHandleExt as _;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, Once, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

const KVM_SET_USER_MEMORY_REGION: u32 = 0x4020_ae46;
const KVM_GET_DIRTY_LOG: u32 = 0x4010_ae42;
const KVM_RUN: u32 = 0xae80;
const KVM_GET_VCPU_MMAP_SIZE: u32 = 0xae04;
const KVM_MEM_LOG_DIRTY_PAGES: u32 = 1;
const KVM_MEM_READONLY: u32 = 2;
/// The offset of `immediate_exit` in `struct kvm_run`.
const IMMEDIATE_EXIT: usize = 1;
const PAGE: usize = 4096;
/// How long a stop waits before it interrupts the vCPU again. A signal that
/// arrives before the thread has entered the guest is lost.
const KICK_INTERVAL: Duration = Duration::from_millis(1);

/// The page count of the largest slot this process registered. The kernel
/// writes a dirty log as long as its slot, and it refuses a VM of another
/// process, so no log is longer than this. The lock is held across both
/// requests, or a slot could grow between sizing its log and filling it.
static LARGEST_SLOT: Mutex<u64> = Mutex::new(0);

/// The vCPUs of the live handles. A vCPU starts to run only under this lock.
static RUNNERS: Mutex<Vec<Arc<Runner>>> = Mutex::new(Vec::new());

#[repr(C)]
struct MemoryRegion {
    slot: u32,
    flags: u32,
    guest_address: u64,
    length: u64,
    host_address: u64,
}

#[repr(C)]
struct DirtyLog {
    slot: u32,
    padding: u32,
    bitmap: *mut u64,
}

pub(crate) struct Slot {
    pub(crate) number: u32,
    pub(crate) guest_address: u64,
    pub(crate) length: u64,
    pub(crate) log_dirty: bool,
    pub(crate) read_only: bool,
}

/// Registers the slot over the host memory at `host_address`, or deletes it when
/// its length is zero.
///
/// # Safety
///
/// The slot's length at `host_address` must stay mapped while the kernel uses
/// the slot; the caller records the registration that keeps it mapped.
pub(crate) unsafe fn set_memory(vm: RawFd, slot: &Slot, host_address: usize) -> io::Result<()> {
    let log_dirty = if slot.log_dirty { KVM_MEM_LOG_DIRTY_PAGES } else { 0 };
    let read_only = if slot.read_only { KVM_MEM_READONLY } else { 0 };
    let region = MemoryRegion {
        slot: slot.number,
        flags: log_dirty | read_only,
        guest_address: slot.guest_address,
        length: slot.length,
        host_address: host_address as u64,
    };
    stopped(while_stopped(vm, || {
        let mut largest = lock(&LARGEST_SLOT);
        *largest = slot.length.div_ceil(PAGE as u64).max(*largest);
        // SAFETY: the kernel reads the region during the call, and the caller keeps the memory it names mapped.
        check(unsafe { libc::ioctl(vm, KVM_SET_USER_MEMORY_REGION as _, &raw const region) })
    }))
}

/// Takes the dirty log of a slot with `pages` pages: one bit for each page,
/// lowest first. Reading it clears it.
pub(crate) fn dirty_log(vm: RawFd, slot: u32, pages: usize) -> io::Result<Vec<u8>> {
    stopped(while_stopped(vm, || {
        let registered = lock(&LARGEST_SLOT);
        let largest = usize::try_from(*registered).unwrap_or(usize::MAX);
        if pages > largest {
            return Err(io::Error::from_raw_os_error(libc::EINVAL));
        }
        let mut bitmap = vec![0_u64; largest.div_ceil(64)];
        let log = DirtyLog { slot, padding: 0, bitmap: bitmap.as_mut_ptr() };
        // SAFETY: the kernel writes one bit for each page of the slot, and the bitmap holds the largest slot, which the lock keeps from growing.
        check(unsafe { libc::ioctl(vm, KVM_GET_DIRTY_LOG as _, &raw const log) })?;
        let mut bytes: Vec<u8> = bitmap.iter().flat_map(|word| word.to_le_bytes()).collect();
        bytes.truncate(pages.div_ceil(8));
        Ok(bytes)
    }))
}

/// The length of a vCPU's run page. The kernel lets a longer mapping through and
/// faults when it is touched, so the length never comes from the script.
fn run_page_length(kvm: RawFd) -> io::Result<usize> {
    // SAFETY: the request takes no argument, and any descriptor that is not /dev/kvm refuses it.
    let length = unsafe { libc::ioctl(kvm, KVM_GET_VCPU_MMAP_SIZE as _, 0) };
    check(length)?;
    usize::try_from(length).ok().filter(|length| *length > 0).ok_or_else(|| io::Error::from_raw_os_error(libc::EINVAL))
}

/// Whether the descriptor is a vCPU, the one kind whose run page may be mapped.
fn is_vcpu(fd: RawFd) -> io::Result<bool> {
    let target = std::fs::read_link(format!("/proc/self/fd/{fd}"))?;
    Ok(target.as_os_str().as_encoded_bytes().starts_with(b"anon_inode:kvm-vcpu"))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// Stopped with nothing to report.
    Idle,
    Running,
    /// Stopped by an exit, or by this errno, that the script has not taken.
    Exited(i32),
}

struct State {
    phase: Phase,
    stopping: bool,
    /// An exit may have been taken since the vCPU was last entered. The kernel
    /// finishes the I/O of an exit only when the vCPU is entered again.
    unfinished: bool,
    closed: bool,
    thread: Option<JoinHandle<()>>,
}

struct Runner {
    vcpu: OwnedFd,
    page: usize,
    state: Mutex<State>,
    changed: Condvar,
    /// Holds one datagram while an exit waits. The script polls a duplicate, whose
    /// blocking mode it can change, so each call here asks not to block.
    bell: UnixDatagram,
    ringer: UnixDatagram,
}

/// A vCPU whose run page is mapped. Dropping it stops the vCPU, after which
/// the page may be unmapped.
pub(crate) struct Vcpu(Arc<Runner>);

/// The mapped run page of a vCPU.
pub(crate) struct RunPage {
    pub(crate) address: usize,
    pub(crate) length: usize,
    pub(crate) vcpu: Vcpu,
}

/// Maps the run page of a vCPU that has no other handle.
pub(crate) fn map_run_page(kvm: RawFd, vcpu: RawFd) -> io::Result<RunPage> {
    let vcpu = crate::script_descriptors::duplicate(vcpu, 3)?;
    if !is_vcpu(vcpu.as_raw_fd())? {
        return Err(io::Error::from_raw_os_error(libc::ENOTTY));
    }
    let length = stopped(while_stopped(kvm, || run_page_length(kvm)))?;
    let (bell, ringer) = UnixDatagram::pair()?;
    let mut runners = lock(&RUNNERS);
    for runner in runners.iter() {
        if same_file(vcpu.as_raw_fd(), &runner.vcpu)? {
            return Err(io::Error::from_raw_os_error(libc::EBUSY));
        }
    }
    let access = ProtFlags::READ | ProtFlags::WRITE;
    // SAFETY: a null address lets the kernel place the mapping, which is as long as the run page.
    let address = unsafe { mmap(std::ptr::null_mut(), length, access, MapFlags::SHARED, vcpu.as_fd(), 0) }? as usize;
    let state = State { phase: Phase::Idle, stopping: false, unfinished: true, closed: false, thread: None };
    let runner = Arc::new(Runner { vcpu, page: address, state: Mutex::new(state), changed: Condvar::new(), bell, ringer });
    runners.push(runner.clone());
    Ok(RunPage { address, length, vcpu: Vcpu(runner) })
}

/// Issues a request that would block until the guest exits if the descriptor
/// were a running vCPU. Returns None without issuing it when it is one.
pub(crate) fn while_stopped<T>(fd: RawFd, request: impl FnOnce() -> T) -> Option<T> {
    let runners = lock(&RUNNERS);
    for runner in runners.iter() {
        if lock(&runner.state).phase == Phase::Running
            && same_file(fd, &runner.vcpu).unwrap_or_else(|_| is_vcpu(fd).unwrap_or(true))
        {
            return None;
        }
    }
    Some(request())
}

fn stopped<T>(done: Option<io::Result<T>>) -> io::Result<T> {
    done.unwrap_or_else(|| Err(io::Error::from_raw_os_error(libc::EBUSY)))
}

/// Whether two descriptors name one open file. Every vCPU shares an inode, so
/// only the kernel can tell them apart.
fn same_file(left: RawFd, right: &OwnedFd) -> io::Result<bool> {
    const KCMP_FILE: libc::c_long = 0;
    let process = libc::c_long::from(rustix::process::getpid().as_raw_nonzero().get());
    // SAFETY: the call compares two descriptor numbers of this process and touches no memory.
    let order = unsafe {
        libc::syscall(
            libc::SYS_kcmp,
            process,
            process,
            KCMP_FILE,
            libc::c_long::from(left),
            libc::c_long::from(right.as_raw_fd()),
        )
    };
    if order >= 0 {
        return Ok(order == 0);
    }
    match io::Error::last_os_error() {
        error if error.raw_os_error() == Some(libc::EBADF) => Ok(false),
        error => Err(error),
    }
}

impl Vcpu {
    /// A new descriptor that is readable while an exit waits to be taken.
    pub(crate) fn exit_descriptor(&self) -> io::Result<OwnedFd> {
        crate::script_descriptors::duplicate(self.0.bell.as_raw_fd(), 3)
    }

    /// Resumes the vCPU. One that is running, or whose exit is not taken yet,
    /// stays as it is.
    pub(crate) fn run(&self) -> io::Result<()> {
        let _runners = lock(&RUNNERS);
        let mut state = lock(&self.0.state);
        if state.phase == Phase::Idle {
            if state.thread.is_none() {
                install_kick();
                let worker = self.0.clone();
                state.thread = Some(std::thread::Builder::new().name("kvm-vcpu".into()).spawn(move || worker.serve())?);
            }
            state.phase = Phase::Running;
            self.0.changed.notify_all();
        }
        Ok(())
    }

    /// Takes the exit of a stopped vCPU. Returns false when there is none, and
    /// the error of a run that failed.
    pub(crate) fn take_exit(&self) -> io::Result<bool> {
        let mut state = lock(&self.0.state);
        let Phase::Exited(errno) = state.phase else { return Ok(false) };
        let _ = recv(&self.0.bell, &mut [0_u8; 1][..], RecvFlags::DONTWAIT);
        state.phase = Phase::Idle;
        if errno != 0 {
            return Err(io::Error::from_raw_os_error(errno));
        }
        state.unfinished = true;
        Ok(true)
    }

    /// Stops the vCPU and finishes the I/O of the last exit taken. Returns true
    /// when an exit is waiting to be taken; the state of the vCPU is complete
    /// only after a stop that returns false.
    pub(crate) fn stop(&self) -> io::Result<bool> {
        let mut state = self.0.halt();
        if state.phase == Phase::Idle && state.unfinished {
            let exited = self.0.finish_exit()?;
            state.unfinished = false;
            if exited {
                state.phase = Phase::Exited(0);
                self.0.ring();
            }
        }
        Ok(state.phase != Phase::Idle)
    }
}

impl Drop for Vcpu {
    fn drop(&mut self) {
        let mut state = self.0.halt();
        state.closed = true;
        let thread = state.thread.take();
        self.0.changed.notify_all();
        drop(state);
        if let Some(thread) = thread {
            let _ = thread.join();
        }
        lock(&RUNNERS).retain(|runner| !Arc::ptr_eq(runner, &self.0));
    }
}

impl Runner {
    /// Waits until no thread is inside the vCPU.
    fn halt(&self) -> MutexGuard<'_, State> {
        let mut state = lock(&self.state);
        state.stopping = true;
        while state.phase == Phase::Running {
            if let Some(thread) = &state.thread {
                // SAFETY: only the drop of the handle joins the thread, and the thread ends only after that has marked the runner closed.
                unsafe { libc::pthread_kill(thread.as_pthread_t() as libc::pthread_t, kick_signal()) };
            }
            state = self.changed.wait_timeout(state, KICK_INTERVAL).unwrap_or_else(PoisonError::into_inner).0;
        }
        state.stopping = false;
        state
    }

    fn serve(&self) {
        block_other_signals();
        let mut state = lock(&self.state);
        loop {
            while state.phase != Phase::Running {
                if state.closed {
                    return;
                }
                state = self.changed.wait(state).unwrap_or_else(PoisonError::into_inner);
            }
            if state.stopping {
                state.phase = Phase::Idle;
                self.changed.notify_all();
                continue;
            }
            drop(state);
            // A script can set the byte, which would keep the guest from ever running.
            self.immediate_exit().store(0, Ordering::SeqCst);
            let entered = self.enter();
            state = lock(&self.state);
            let errno = entered.err().map_or(0, |error| error.raw_os_error().unwrap_or(libc::EIO));
            state.unfinished &= !matches!(errno, 0 | libc::EINTR | libc::EAGAIN);
            if !matches!(errno, libc::EINTR | libc::EAGAIN) {
                state.phase = Phase::Exited(errno);
                self.ring();
                self.changed.notify_all();
            }
        }
    }

    fn ring(&self) {
        let _ = send(&self.ringer, &[1], SendFlags::DONTWAIT | SendFlags::NOSIGNAL);
    }

    /// Enters the stopped vCPU only to finish the I/O of its last exit. Returns
    /// whether finishing it produced another exit.
    fn finish_exit(&self) -> io::Result<bool> {
        self.immediate_exit().store(1, Ordering::SeqCst);
        let entered = self.enter();
        self.immediate_exit().store(0, Ordering::SeqCst);
        match entered {
            Ok(()) => Ok(true),
            Err(error) if matches!(error.raw_os_error(), Some(libc::EINTR | libc::EAGAIN)) => Ok(false),
            Err(error) => Err(error),
        }
    }

    fn immediate_exit(&self) -> &AtomicU8 {
        // SAFETY: the byte lies in the run page, which stays mapped until the handle is dropped, and no thread uses the page after that.
        unsafe { AtomicU8::from_ptr((self.page as *mut u8).add(IMMEDIATE_EXIT)) }
    }

    fn enter(&self) -> io::Result<()> {
        // SAFETY: the request takes no argument, and the descriptor is a vCPU.
        check(unsafe { libc::ioctl(self.vcpu.as_raw_fd(), KVM_RUN as _, 0) })
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn kick_signal() -> libc::c_int {
    libc::SIGRTMAX() - 1
}

extern "C" fn ignore_kick(_signal: libc::c_int) {}

/// Gives the kick signal a handler that does nothing, so that it interrupts
/// KVM_RUN and ends no process. An exec resets it.
fn install_kick() {
    static INSTALLED: Once = Once::new();
    INSTALLED.call_once(|| {
        // SAFETY: an all-zero sigaction is valid: no flags and an empty mask.
        let mut action: libc::sigaction = unsafe { std::mem::zeroed() };
        action.sa_sigaction = ignore_kick as *const () as usize;
        // SAFETY: the action is initialized and its handler is async-signal-safe.
        let result = unsafe { libc::sigaction(kick_signal(), &raw const action, std::ptr::null_mut()) };
        assert_eq!(result, 0, "the kick signal takes a handler");
    });
}

/// Leaves every signal but the kick to the evaluator's threads.
fn block_other_signals() {
    // SAFETY: an all-zero sigset_t is valid storage for sigfillset to initialize.
    let mut mask: libc::sigset_t = unsafe { std::mem::zeroed() };
    // SAFETY: the mask is live storage.
    unsafe { libc::sigfillset(&raw mut mask) };
    // SAFETY: the mask is initialized and the signal number is valid.
    unsafe { libc::sigdelset(&raw mut mask, kick_signal()) };
    // SAFETY: the mask is initialized; this changes only the calling thread.
    unsafe { libc::pthread_sigmask(libc::SIG_SETMASK, &raw const mask, std::ptr::null_mut()) };
}

fn check(result: libc::c_int) -> io::Result<()> {
    if result < 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::Slot;
    use crate::modules::fs::{map_shared, SharedMapping};
    use crate::modules::guest_memory;
    use crate::source::{SourceId, Span};
    use std::fs::{File, OpenOptions};
    use std::os::fd::{AsRawFd, FromRawFd as _, OwnedFd};

    const KVM_CREATE_VM: u32 = 0xae01;
    const PAGE: u64 = 4096;
    const CLOSE_ERROR: &str = "the mapping holds guest memory registered by a KVM slot";

    fn test_span() -> Span {
        Span::new(SourceId::new(0), 0, 0)
    }

    fn mapped(directory: &tempfile::TempDir, name: &str, length: u64) -> (File, SharedMapping) {
        let path = directory.path().join(name);
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(path)
            .unwrap();
        file.set_len(length).unwrap();
        let mapping = map_shared(&file, length, test_span()).unwrap();
        (file, mapping)
    }

    fn slot(number: u32, guest_address: u64, length: u64) -> Slot {
        Slot { number, guest_address, length, log_dirty: false, read_only: false }
    }

    fn create_vm() -> Option<i32> {
        let kvm = OpenOptions::new().read(true).write(true).open("/dev/kvm").ok()?;
        // SAFETY: the request takes a machine type by value, and any other descriptor refuses it.
        let vm = unsafe { libc::ioctl(kvm.as_raw_fd(), KVM_CREATE_VM as _, 0) };
        (vm >= 0).then_some(vm)
    }

    #[test]
    fn deleting_a_slot_releases_a_mapping_pinned_by_a_real_vm() {
        let _guard = guest_memory::test_lock();
        let Some(vm) = create_vm() else {
            eprintln!("skipping: /dev/kvm is not available");
            return;
        };
        let directory = tempfile::tempdir().unwrap();
        let (_file, mut mapping) = mapped(&directory, "kvm-slot", 2 * PAGE);
        mapping.register(vm, &slot(0, 0, PAGE), 0, test_span()).unwrap();
        mapping.register(vm, &slot(1, PAGE, PAGE), PAGE, test_span()).unwrap();
        let error = mapping.close(test_span()).unwrap_err();
        assert_eq!(error.variant, "fs-map");
        assert_eq!(error.message, CLOSE_ERROR);
        mapping.register(vm, &slot(0, 0, 0), 0, test_span()).unwrap();
        assert!(mapping.close(test_span()).is_err());
        mapping.register(vm, &slot(1, PAGE, 0), 0, test_span()).unwrap();
        mapping.close(test_span()).unwrap();
        // SAFETY: the descriptor came from KVM_CREATE_VM and nothing else owns it.
        drop(unsafe { OwnedFd::from_raw_fd(vm) });
    }

    #[test]
    fn closing_a_real_vm_descriptor_releases_its_slots() {
        let _guard = guest_memory::test_lock();
        let Some(vm) = create_vm() else {
            eprintln!("skipping: /dev/kvm is not available");
            return;
        };
        let directory = tempfile::tempdir().unwrap();
        let (_file, mut mapping) = mapped(&directory, "kvm-close", PAGE);
        mapping.register(vm, &slot(0, 0, PAGE), 0, test_span()).unwrap();
        let error = mapping.close(test_span()).unwrap_err();
        assert_eq!(error.message, CLOSE_ERROR);
        // SAFETY: the descriptor came from KVM_CREATE_VM and nothing else owns it.
        unsafe { crate::script_descriptors::close(vm) };
        mapping.close(test_span()).unwrap();
    }
}
