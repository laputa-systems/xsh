//! The sampling machinery behind [`super`]: a helper thread driving `SIGPROF` into the thread that
//! executes the program, a signal handler that only captures registers into a lock-free ring, and
//! offline frame-pointer unwinding.

use super::CURRENT_GLOBAL;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Slots in the per-thread sample ring. At 100 Hz this holds over a minute of samples.
const RING_CAP: usize = 8192;

/// The deepest stack an unwind keeps.
const MAX_FRAMES: usize = 64;

/// The most samples one session retains. At 100 Hz this is more than ten minutes of samples;
/// past it the sampler stops recording and counts the sample as dropped, so a long run's
/// memory stays bounded.
const MAX_SAMPLES: usize = 65_536;

/// The distance a saved frame pointer may sit above the frame that saved it.
const MAX_FRAME_SPAN: u64 = 64 * 1024 * 1024;

static RING_NEXT: AtomicU64 = AtomicU64::new(0);
static RING_DROPPED: AtomicU64 = AtomicU64::new(0);
static RING_PC: [AtomicU64; RING_CAP] = [const { AtomicU64::new(0) }; RING_CAP];
static RING_FP: [AtomicU64; RING_CAP] = [const { AtomicU64::new(0) }; RING_CAP];
static RING_SP: [AtomicU64; RING_CAP] = [const { AtomicU64::new(0) }; RING_CAP];
static RING_LR: [AtomicU64; RING_CAP] = [const { AtomicU64::new(0) }; RING_CAP];
static RING_CURRENT: [AtomicU64; RING_CAP] = [const { AtomicU64::new(0) }; RING_CAP];

static SAMPLING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static TARGET_THREAD: AtomicU64 = AtomicU64::new(0);
static STACK_LO: AtomicU64 = AtomicU64::new(0);
static STACK_HI: AtomicU64 = AtomicU64::new(0);
static TARGET_LOCK: Mutex<()> = Mutex::new(());

/// What one sampling session collected.
pub(super) struct Samples {
    /// Unwound pc chains, innermost frame first, and the compiled function current at the signal.
    pub frames: Vec<(u32, Vec<u64>)>,
    pub recorded: u64,
    pub dropped: u64,
}

struct Handle {
    sender: mpsc::Sender<()>,
    join: Option<std::thread::JoinHandle<Samples>>,
    previous: Option<libc::sigaction>,
}

impl Handle {
    /// Stops and joins the sampler thread, then restores the signal action the process had
    /// before the sampler was installed. Idempotent; runs on every exit path, including a
    /// dropped session that never reached `finish`.
    fn shutdown(&mut self) -> Option<Samples> {
        let _ = self.sender.send(());
        SAMPLING.store(false, Ordering::SeqCst);
        let samples = self.join.take().and_then(|join| join.join().ok());
        if let Some(previous) = self.previous.take() {
            // SAFETY: `previous` was returned by `sigaction(SIGPROF, &action, &mut previous)`
            // when the sampler was installed, so restoring it undoes that installation.
            unsafe { libc::sigaction(libc::SIGPROF, &previous, std::ptr::null_mut()) };
        }
        samples
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        let _ = self.shutdown();
    }
}

static HANDLE: OnceLock<Mutex<Option<Handle>>> = OnceLock::new();

#[cfg(any(
    all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64")),
    all(target_os = "macos", target_arch = "aarch64")
))]
fn supported() -> bool {
    true
}

#[cfg(not(any(
    all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64")),
    all(target_os = "macos", target_arch = "aarch64")
)))]
fn supported() -> bool {
    false
}

/// Installs the `SIGPROF` handler and starts the sampler thread.
pub(super) fn start(rate_hz: u32) -> bool {
    if !supported() {
        return false;
    }
    reset_ring();
    // SAFETY: `sigaction` is a plain C struct whose all-zero bit pattern is valid; its fields
    // are initialized below and `sigemptyset` fills the mask.
    let mut previous: libc::sigaction = unsafe { std::mem::zeroed() };
    // SAFETY: same as above; the handler, flags and mask are set before it is passed to the
    // kernel.
    let mut action: libc::sigaction = unsafe { std::mem::zeroed() };
    action.sa_sigaction = handle_sigprof as *const () as usize;
    action.sa_flags = libc::SA_SIGINFO | libc::SA_RESTART;
    // SAFETY: `action.sa_mask` is a valid, writable sigset_t owned by `action`.
    unsafe { libc::sigemptyset(&mut action.sa_mask) };
    // SAFETY: `action` holds a valid handler for SIGPROF and `previous` is a writable output.
    // A non-zero return means the handler was not installed, so sampling cannot start.
    if unsafe { libc::sigaction(libc::SIGPROF, &action, &mut previous) } != 0 {
        return false;
    }
    SAMPLING.store(true, Ordering::SeqCst);
    let (sender, receiver) = mpsc::channel::<()>();
    let spawned = std::thread::Builder::new()
        .name("xsh-native-sampler".into())
        .spawn(move || sampler_loop(rate_hz, receiver));
    let join = match spawned {
        Ok(join) => join,
        Err(_) => {
            SAMPLING.store(false, Ordering::SeqCst);
            // SAFETY: `previous` is the action returned by the install above; restoring it
            // undoes the handler installation after the thread failed to start.
            unsafe { libc::sigaction(libc::SIGPROF, &previous, std::ptr::null_mut()) };
            return false;
        }
    };
    let handle = Handle { sender, join: Some(join), previous: Some(previous) };
    let slot = HANDLE.get_or_init(|| Mutex::new(None));
    if let Ok(mut slot) = slot.lock() {
        *slot = Some(handle);
        true
    } else {
        // The lock is poisoned, so the handle is dropped here: `Drop` stops the thread and
        // restores the previous signal action.
        false
    }
}

/// Asks the sampler thread to stop, joins it and restores the previous signal action.
pub(super) fn stop() -> Samples {
    let slot = HANDLE.get_or_init(|| Mutex::new(None));
    let handle = slot.lock().ok().and_then(|mut slot| slot.take());
    let Some(mut handle) = handle else {
        SAMPLING.store(false, Ordering::SeqCst);
        return Samples { frames: Vec::new(), recorded: 0, dropped: 0 };
    };
    handle.shutdown().unwrap_or(Samples { frames: Vec::new(), recorded: 0, dropped: 0 })
}

fn reset_ring() {
    RING_NEXT.store(0, Ordering::Relaxed);
    RING_DROPPED.store(0, Ordering::Relaxed);
    TARGET_THREAD.store(0, Ordering::Relaxed);
    STACK_LO.store(0, Ordering::Relaxed);
    STACK_HI.store(0, Ordering::Relaxed);
}

/// Registers the calling thread, its stack bounds and its pthread handle as the sampled thread.
pub(super) fn bind_current_thread() {
    let Ok(_guard) = TARGET_LOCK.lock() else { return };
    // SAFETY: `pthread_self` takes no arguments and returns the calling thread's identifier.
    let thread = unsafe { libc::pthread_self() };
    let (lo, hi) = thread_stack_bounds();
    STACK_LO.store(lo, Ordering::Release);
    STACK_HI.store(hi, Ordering::Release);
    let raw = thread as usize as u64;
    if raw != 0 {
        TARGET_THREAD.store(raw, Ordering::Release);
    }
}

/// Clears the sampled thread before its execution slice ends.
pub(super) fn unbind_current_thread() {
    let Ok(_guard) = TARGET_LOCK.lock() else { return };
    TARGET_THREAD.store(0, Ordering::Release);
    STACK_LO.store(0, Ordering::Relaxed);
    STACK_HI.store(0, Ordering::Relaxed);
}

fn sampler_loop(rate_hz: u32, receiver: Receiver<()>) -> Samples {
    let interval = Duration::from_nanos((1_000_000_000u64 / u64::from(rate_hz)).max(1_000));
    let mut frames = Vec::new();
    let mut dropped = 0u64;
    loop {
        match receiver.recv_timeout(interval) {
            Ok(()) | Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => {}
        }
        // The lock stays held through the signal, the wait and the unwind: `unbind_current_thread`
        // also takes it, so the sampled thread cannot leave and release its stack while this
        // thread reads it.
        let Ok(_guard) = TARGET_LOCK.lock() else { continue };
        let raw = TARGET_THREAD.load(Ordering::Acquire);
        if raw == 0 {
            continue;
        }
        let before = RING_NEXT.load(Ordering::Acquire);
        // SAFETY: `raw` was stored by `bind_current_thread` from a live `pthread_t` of the
        // evaluation thread; that thread cannot unbind while this thread holds TARGET_LOCK, so
        // it stays alive through the signal and the unwind below.
        let _ = unsafe { pthread_kill(raw as libc::pthread_t, libc::SIGPROF) };
        let deadline = Instant::now() + Duration::from_millis(100);
        let mut spins = 0u32;
        while RING_NEXT.load(Ordering::Acquire) == before {
            if Instant::now() >= deadline {
                break;
            }
            if spins < 16 {
                spins += 1;
                std::hint::spin_loop();
            } else {
                // Sleep rather than spin: a busy host would otherwise schedule the sampler
                // against the sampled thread and inflate the measured overhead.
                std::thread::sleep(Duration::from_micros(200));
            }
        }
        if RING_NEXT.load(Ordering::Acquire) == before {
            dropped += 1;
            continue;
        }
        let slot = before as usize;
        if slot >= RING_CAP {
            dropped += 1;
            continue;
        }
        let pc = RING_PC[slot].load(Ordering::Relaxed);
        let fp = RING_FP[slot].load(Ordering::Relaxed);
        let sp = RING_SP[slot].load(Ordering::Relaxed);
        let lr = RING_LR[slot].load(Ordering::Relaxed);
        let current = RING_CURRENT[slot].load(Ordering::Relaxed);
        if pc == 0 {
            dropped += 1;
            continue;
        }
        if frames.len() >= MAX_SAMPLES {
            dropped += 1;
            continue;
        }
        let lo = STACK_LO.load(Ordering::Acquire);
        let hi = STACK_HI.load(Ordering::Acquire);
        let chain = unwind(pc, fp, sp, lr, lo, hi);
        frames.push((current as u32, chain));
    }
    let recorded = frames.len() as u64;
    let dropped = dropped.saturating_add(RING_DROPPED.load(Ordering::Relaxed));
    Samples { frames, recorded, dropped }
}

#[derive(Clone, Copy)]
struct Registers {
    pc: u64,
    fp: u64,
    sp: u64,
    lr: u64,
}

/// Records the interrupted thread's registers. Only atomics are touched here and no libc
/// call is made, so it clobbers neither the lock state nor `errno` and is async-signal-safe.
#[cfg(any(
    all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64")),
    all(target_os = "macos", target_arch = "aarch64")
))]
unsafe extern "C" fn handle_sigprof(_signal: libc::c_int, _info: *mut libc::c_void, context: *mut libc::c_void) {
    if !SAMPLING.load(Ordering::Relaxed) {
        return;
    }
    // SAFETY: the kernel passes a valid `ucontext_t*` for the interrupted thread with
    // SA_SIGINFO; `capture_registers` only reads its register fields.
    let Some(registers) = (unsafe { capture_registers(context) }) else {
        RING_DROPPED.fetch_add(1, Ordering::Relaxed);
        return;
    };
    let slot = RING_NEXT.load(Ordering::Relaxed);
    if slot >= RING_CAP as u64 {
        RING_DROPPED.fetch_add(1, Ordering::Relaxed);
        return;
    }
    let index = slot as usize;
    RING_PC[index].store(registers.pc, Ordering::Relaxed);
    RING_FP[index].store(registers.fp, Ordering::Relaxed);
    RING_SP[index].store(registers.sp, Ordering::Relaxed);
    RING_LR[index].store(registers.lr, Ordering::Relaxed);
    // The sampled thread publishes its current compiled function in a plain atomic so the
    // handler never touches thread-local storage.
    let current = CURRENT_GLOBAL.load(Ordering::Relaxed);
    RING_CURRENT[index].store(u64::from(current), Ordering::Relaxed);
    RING_NEXT.store(slot + 1, Ordering::Release);
}

#[cfg(not(any(
    all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64")),
    all(target_os = "macos", target_arch = "aarch64")
)))]
unsafe extern "C" fn handle_sigprof(_signal: libc::c_int, _info: *mut libc::c_void, _context: *mut libc::c_void) {}

unsafe extern "C" {
    fn pthread_kill(thread: libc::pthread_t, signal: libc::c_int) -> libc::c_int;
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
unsafe fn capture_registers(context: *mut libc::c_void) -> Option<Registers> {
    if context.is_null() {
        return None;
    }
    // SAFETY: the signal handler receives a live kernel-provided `ucontext_t*`; the borrow
    // ends before the handler returns and the handler runs on the interrupted thread.
    let context = unsafe { &*context.cast::<libc::ucontext_t>() };
    let gregs = &context.uc_mcontext.gregs;
    Some(Registers {
        pc: gregs[libc::REG_RIP as usize] as u64,
        fp: gregs[libc::REG_RBP as usize] as u64,
        sp: gregs[libc::REG_RSP as usize] as u64,
        lr: 0,
    })
}

#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
unsafe fn capture_registers(context: *mut libc::c_void) -> Option<Registers> {
    if context.is_null() {
        return None;
    }
    // SAFETY: the signal handler receives a live kernel-provided `ucontext_t*`; the borrow
    // ends before the handler returns and the handler runs on the interrupted thread.
    let context = unsafe { &*context.cast::<libc::ucontext_t>() };
    let machine = &context.uc_mcontext;
    Some(Registers {
        pc: machine.pc as u64,
        fp: machine.regs[29] as u64,
        sp: machine.sp as u64,
        lr: machine.regs[30] as u64,
    })
}

/// Darwin's `ucontext_t` carries a pointer to `__darwin_mcontext64` at byte 48, whose
/// `__darwin_arm_thread_state64` starts at byte 16; the program counter, frame pointer, link
/// register and stack pointer sit at offsets 256, 232, 240 and 248 of that state. Pointer
/// authentication bits are cleared by masking to the 48-bit user address space.
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
unsafe fn capture_registers(context: *mut libc::c_void) -> Option<Registers> {
    if context.is_null() {
        return None;
    }
    const MASK: u64 = 0x0000_ffff_ffff_ffff;
    let context = context.cast::<u8>();
    // SAFETY: libc's `ucontext_t` on Darwin stores the `mcontext_t` pointer at byte 48; the
    // pointer was set by the kernel before the handler ran. The handler owns the context for
    // its duration, so the read of the pointed-to machine state is valid and aligned.
    let machine = unsafe { *(context.add(48) as *const *const u8) };
    if machine.is_null() {
        return None;
    }
    // SAFETY: `machine` points to the kernel-provided `__darwin_mcontext64`, whose thread
    // state begins at byte 16 and holds 64-bit registers at the offsets read here. Reads are
    // 8-byte aligned because the state starts at a 16-byte-aligned address plus 16.
    let read = |offset: usize| unsafe { (*(machine.add(offset) as *const u64)) & MASK };
    Some(Registers { pc: read(16 + 256), fp: read(16 + 232), lr: read(16 + 240), sp: read(16 + 248) })
}

#[cfg(not(any(
    all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64")),
    all(target_os = "macos", target_arch = "aarch64")
)))]
unsafe fn capture_registers(_context: *mut libc::c_void) -> Option<Registers> {
    None
}

/// Walks the frame-pointer chain captured at the signal, returning the interrupted pc first.
///
/// Both supported ABI families keep the caller's frame pointer and the return address at
/// `[fp]` and `[fp + 8]`, with each caller's frame at a higher address. Values outside the
/// sampled thread's stack are discarded, so a stale or torn chain ends the walk instead of
/// following a wild pointer.
fn unwind(pc: u64, fp: u64, sp: u64, lr: u64, stack_lo: u64, stack_hi: u64) -> Vec<u64> {
    let mut frames = Vec::with_capacity(16);
    frames.push(pc);
    let in_stack = |address: u64| stack_lo != 0 && stack_hi > stack_lo && address >= stack_lo && address < stack_hi;
    let _ = sp;
    let mut current = fp;
    if !in_stack(current) {
        if lr != 0 {
            frames.push(lr);
        }
        return frames;
    }
    let mut depth = 0usize;
    while depth < MAX_FRAMES {
        if current % 8 != 0 || !in_stack(current) || current.saturating_add(16) > stack_hi {
            break;
        }
        // SAFETY: `current` is a frame pointer inside the sampled thread's stack and
        // `current + 16 <= stack_hi`, so both 8-byte slots are readable stack memory. Unaligned
        // reads keep the check sufficient without assuming a frame layout the compiler guarantees.
        let saved_fp = unsafe { std::ptr::read_unaligned(current as *const u64) };
        // SAFETY: same stack range as above; `current + 8` is inside the same bound.
        let return_address = unsafe { std::ptr::read_unaligned((current + 8) as *const u64) };
        if return_address != 0 {
            frames.push(return_address);
        }
        if saved_fp <= current || saved_fp - current > MAX_FRAME_SPAN || !in_stack(saved_fp) {
            break;
        }
        current = saved_fp;
        depth += 1;
    }
    if depth == 0 && lr != 0 {
        frames.push(lr);
    }
    frames
}

/// The address range of the calling thread's stack.
#[cfg(target_os = "macos")]
fn thread_stack_bounds() -> (u64, u64) {
    // SAFETY: `pthread_self` takes no arguments and returns the calling thread's identifier.
    let thread = unsafe { libc::pthread_self() };
    // SAFETY: Darwin's `pthread_get_stackaddr_np` accepts any live pthread handle and returns
    // the stack's top address for that thread.
    let top = unsafe { libc::pthread_get_stackaddr_np(thread) } as u64;
    // SAFETY: the size query takes the same live thread and returns the stack size in bytes.
    let size = unsafe { libc::pthread_get_stacksize_np(thread) } as u64;
    (top.saturating_sub(size), top)
}

/// The address range of the calling thread's stack, read from `/proc/self/maps`.
#[cfg(target_os = "linux")]
fn thread_stack_bounds() -> (u64, u64) {
    let marker = 0u8;
    let local = &marker as *const u8 as u64;
    let Ok(maps) = std::fs::read_to_string("/proc/self/maps") else { return (0, 0) };
    for line in maps.lines() {
        let Some((range, _)) = line.split_once(' ') else { continue };
        let Some((start, end)) = range.split_once('-') else { continue };
        let (Ok(start), Ok(end)) = (u64::from_str_radix(start, 16), u64::from_str_radix(end, 16)) else { continue };
        if local >= start && local < end {
            return (start, end);
        }
    }
    (0, 0)
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn thread_stack_bounds() -> (u64, u64) {
    (0, 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds a small synthetic frame chain on this thread's stack and checks the unwind order.
    #[test]
    fn frame_pointer_walk_reads_return_addresses_in_caller_order() {
        let mut frames = [0u64; 8];
        // Three records at increasing addresses, each [saved fp, return address].
        let base = frames.as_mut_ptr() as u64;
        frames[0] = base + 16;
        frames[1] = 0x1001;
        frames[2] = base + 32;
        frames[3] = 0x1002;
        frames[4] = 0;
        frames[5] = 0x1003;
        let lo = base;
        let hi = base + (frames.len() * 8) as u64;
        let pc = 0x2000u64;
        let unwound = unwind(pc, base, hi, 0, lo, hi);
        assert_eq!(unwound, [pc, 0x1001, 0x1002, 0x1003]);
        // A frame pointer outside the stack only yields the interrupted pc and the link register.
        let unwound = unwind(pc, 0x10, hi, 0x3000, lo, hi);
        assert_eq!(unwound, [pc, 0x3000]);
        // A self-referential frame pointer ends the walk instead of looping.
        frames[0] = base;
        std::hint::black_box(&frames);
        let unwound = unwind(pc, base, hi, 0, lo, hi);
        assert_eq!(unwound, [pc, 0x1001]);
    }

    #[test]
    fn the_test_binary_symbol_table_loads() {
        let table = super::super::SymbolTable::load();
        assert!(!table.symbols.is_empty(), "the test binary carries a symbol table");
    }

    #[inline(never)]
    fn load_bias_probe() -> u64 {
        load_bias_probe as *const () as usize as u64
    }

    #[test]
    fn a_runtime_code_address_resolves_through_the_load_bias() {
        let mut table = super::super::SymbolTable::load();
        let pc = load_bias_probe();
        let token = table.resolve(pc);
        assert!(!token.starts_with("unknown:"), "the running address {pc:x} must resolve through the load bias, not {token}");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_fallback_bias_places_a_live_address_inside_the_executable() {
        let bias = super::super::dl_iterate_phdr_bias();
        let pc = load_bias_probe();
        // The link-time address of this test binary's text is well below 2 GiB on every
        // supported target, so the difference stays small when the bias is a load bias.
        assert!(pc >= bias, "the bias {bias:x} must not exceed the running address {pc:x}");
        assert!(pc - bias < 2 * 1024 * 1024 * 1024, "the bias {bias:x} is not the load bias of {pc:x}");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_load_bias_comes_from_the_mapping_of_the_first_load() {
        use super::super::{ExecutableFile, FirstLoad};
        let dev = rustix::fs::makedev(8, 1);
        let load = |offset, vaddr| FirstLoad { offset, vaddr };
        let file = |path, dev, ino| ExecutableFile { path, dev, ino };
        let named = file(Some("/opt/xsh"), dev, 2634);
        let maps = [
            "550000000000-550000004000 r--p 00000000 08:01 100 /opt/lib/libc.so",
            "550000010000-550000014000 r--p 00000000 08:01 2634 /opt/xsh",
            "550000014000-550000024000 r-xp 00004000 08:01 2634 /opt/xsh",
            "550000024000-550000028000 r--p 00800000 08:01 2634 /opt/xsh",
            "7ffd0000-7ffd1000 rw-p 00000000 00:00 0 [stack]",
        ].join("\n");
        // A static-PIE executable is mapped away from the zero address of its first load.
        assert_eq!(super::super::executable_slide_from_maps(&maps, &named, load(0, 0), 4096), Some(0x550000010000));
        // A non-PIE executable is mapped at its link-time address.
        let exec = "00400000-00401000 r--p 00000000 08:01 2634 /opt/xsh";
        assert_eq!(super::super::executable_slide_from_maps(exec, &named, load(0, 0x400000), 4096), Some(0));
        // Another file at the same offset, and the executable at another offset, do not match.
        let other = "550000010000-550000014000 r--p 00000000 08:01 9999 /opt/xsh";
        assert_eq!(super::super::executable_slide_from_maps(other, &named, load(0, 0), 4096), None);
        let shifted = "550000010000-550000014000 r--p 00004000 08:01 2634 /opt/xsh";
        assert_eq!(super::super::executable_slide_from_maps(shifted, &named, load(0, 0), 4096), None);
        // Without file metadata the mapping's pathname names the executable, even when deleted.
        let deleted = "550000010000-550000014000 r--p 00000000 08:01 0 /opt/xsh (deleted)";
        assert_eq!(super::super::executable_slide_from_maps(deleted, &file(Some("/opt/xsh"), 0, 0), load(0, 0), 4096), Some(0x550000010000));
        // Without a metadata match or a UTF-8 path, no bias is taken from the mapping.
        assert_eq!(super::super::executable_slide_from_maps(deleted, &file(None, 0, 0), load(0, 0), 4096), None);
        // On a 16 KiB page, a segment at file offset and virtual address 0x1000 maps from the
        // start of a page-aligned run; a 4 KiB mask would look for offset 0x1000 instead.
        let arm = "550000004000-550000008000 r--p 00000000 08:01 2634 /opt/xsh";
        assert_eq!(super::super::executable_slide_from_maps(arm, &named, load(0x1000, 0x1000), 16384), Some(0x550000004000));
        assert_eq!(super::super::executable_slide_from_maps(arm, &named, load(0x1000, 0x1000), 4096), None);
        // A page size that is not a power of two is refused.
        assert_eq!(super::super::executable_slide_from_maps(&maps, &named, load(0, 0), 0), None);
    }
}
