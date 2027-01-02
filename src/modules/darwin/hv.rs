//! Hypervisor.framework on Apple Silicon.
//!
//! The framework binds a vCPU and its registers to the thread that created it,
//! so each vCPU owns a worker thread that creates it, runs it and serves every
//! register and timer request. A script sees only the opaque integer handles
//! the registry hands out; every pointer stays in this module.

use super::{Exit, Failure, GicConfig, Kind, PAGE_SIZE, Perms, RegisterKind, GPR_NAMES, SIMD_NAMES, sys_regs};
use crate::modules::fs::SharedMapping;
use crate::modules::guest_memory::{self, Owner};
use core::arch::aarch64::uint8x16_t;
use rustix::net::{RecvFlags, SendFlags, recv, send};
use std::collections::BTreeMap;
use std::ffi::c_void;
use std::io;
use std::os::fd::{AsRawFd, OwnedFd};
use std::os::unix::net::UnixDatagram;
use std::sync::{Arc, Condvar, LazyLock, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;

type HvReturn = i32;
type HvVcpu = u64;

const HV_SUCCESS: HvReturn = 0;
const HV_ERROR: HvReturn = 0xfae9_4001u32 as i32;
const HV_BUSY: HvReturn = 0xfae9_4002u32 as i32;
const HV_BAD_ARGUMENT: HvReturn = 0xfae9_4003u32 as i32;
const HV_ILLEGAL_GUEST_STATE: HvReturn = 0xfae9_4004u32 as i32;
const HV_NO_RESOURCES: HvReturn = 0xfae9_4005u32 as i32;
const HV_NO_DEVICE: HvReturn = 0xfae9_4006u32 as i32;
const HV_DENIED: HvReturn = 0xfae9_4007u32 as i32;
const HV_EXISTS: HvReturn = 0xfae9_4008u32 as i32;
const HV_UNSUPPORTED: HvReturn = 0xfae9_400fu32 as i32;

const HV_MEMORY_READ: u64 = 1 << 0;
const HV_MEMORY_WRITE: u64 = 1 << 1;
const HV_MEMORY_EXEC: u64 = 1 << 2;

const HV_EXIT_REASON_CANCELED: u32 = 0;
const HV_EXIT_REASON_EXCEPTION: u32 = 1;
const HV_EXIT_REASON_VTIMER_ACTIVATED: u32 = 2;

const HV_INTERRUPT_TYPE_IRQ: u32 = 0;
const HV_INTERRUPT_TYPE_FIQ: u32 = 1;

/// `HV_GIC_INT_EL1_VIRTUAL_TIMER` from `hv_gic_types.h`.
const HV_GIC_INT_EL1_VIRTUAL_TIMER: u32 = 27;

/// `hv_vcpu_exit_exception_t`.
#[repr(C)]
#[derive(Clone, Copy)]
struct RawExitException {
    syndrome: u64,
    virtual_address: u64,
    physical_address: u64,
}

/// `hv_vcpu_exit_t`.
#[repr(C)]
#[derive(Clone, Copy)]
struct RawExit {
    reason: u32,
    exception: RawExitException,
}

#[link(name = "Hypervisor", kind = "framework")]
unsafe extern "C" {
    fn hv_vm_create(config: *mut c_void) -> HvReturn;
    fn hv_vm_destroy() -> HvReturn;
    fn hv_vm_get_max_vcpu_count(max: *mut u32) -> HvReturn;
    fn hv_vm_map(addr: *mut c_void, ipa: u64, size: usize, flags: u64) -> HvReturn;
    fn hv_vm_unmap(ipa: u64, size: usize) -> HvReturn;
    fn hv_vcpu_create(vcpu: *mut HvVcpu, exit: *mut *mut RawExit, config: *mut c_void) -> HvReturn;
    fn hv_vcpu_destroy(vcpu: HvVcpu) -> HvReturn;
    fn hv_vcpu_run(vcpu: HvVcpu) -> HvReturn;
    fn hv_vcpus_exit(vcpus: *mut HvVcpu, count: u32) -> HvReturn;
    fn hv_vcpu_get_reg(vcpu: HvVcpu, reg: u32, value: *mut u64) -> HvReturn;
    fn hv_vcpu_set_reg(vcpu: HvVcpu, reg: u32, value: u64) -> HvReturn;
    fn hv_vcpu_get_simd_fp_reg(vcpu: HvVcpu, reg: u32, value: *mut uint8x16_t) -> HvReturn;
    fn hv_vcpu_set_simd_fp_reg(vcpu: HvVcpu, reg: u32, value: uint8x16_t) -> HvReturn;
    fn hv_vcpu_get_sys_reg(vcpu: HvVcpu, reg: u16, value: *mut u64) -> HvReturn;
    fn hv_vcpu_set_sys_reg(vcpu: HvVcpu, reg: u16, value: u64) -> HvReturn;
    fn hv_vcpu_set_pending_interrupt(vcpu: HvVcpu, kind: u32, pending: bool) -> HvReturn;
    fn hv_vcpu_get_vtimer_mask(vcpu: HvVcpu, masked: *mut bool) -> HvReturn;
    fn hv_vcpu_set_vtimer_mask(vcpu: HvVcpu, masked: bool) -> HvReturn;
    fn hv_vcpu_get_vtimer_offset(vcpu: HvVcpu, offset: *mut u64) -> HvReturn;
    fn hv_vcpu_set_vtimer_offset(vcpu: HvVcpu, offset: u64) -> HvReturn;
    fn hv_vcpu_get_exec_time(vcpu: HvVcpu, time: *mut u64) -> HvReturn;
}

unsafe extern "C" {
    fn os_release(object: *mut c_void);
}

/// The GIC v3 entry points, which exist only on macOS 15 and later. They are
/// resolved at run time so the module reports Unsupported instead of keeping
/// an older system from starting.
struct GicApi {
    config_create: unsafe extern "C" fn() -> *mut c_void,
    config_set_distributor_base: unsafe extern "C" fn(*mut c_void, u64) -> HvReturn,
    config_set_redistributor_base: unsafe extern "C" fn(*mut c_void, u64) -> HvReturn,
    create: unsafe extern "C" fn(*mut c_void) -> HvReturn,
    set_spi: unsafe extern "C" fn(u32, bool) -> HvReturn,
    get_distributor_reg: unsafe extern "C" fn(u16, *mut u64) -> HvReturn,
    set_distributor_reg: unsafe extern "C" fn(u16, u64) -> HvReturn,
    get_redistributor_reg: unsafe extern "C" fn(HvVcpu, u32, *mut u64) -> HvReturn,
    set_redistributor_reg: unsafe extern "C" fn(HvVcpu, u32, u64) -> HvReturn,
    get_icc_reg: unsafe extern "C" fn(HvVcpu, u16, *mut u64) -> HvReturn,
    set_icc_reg: unsafe extern "C" fn(HvVcpu, u16, u64) -> HvReturn,
    get_distributor_size: unsafe extern "C" fn(*mut usize) -> HvReturn,
    get_distributor_base_alignment: unsafe extern "C" fn(*mut usize) -> HvReturn,
    get_redistributor_size: unsafe extern "C" fn(*mut usize) -> HvReturn,
    get_redistributor_region_size: unsafe extern "C" fn(*mut usize) -> HvReturn,
    get_redistributor_base_alignment: unsafe extern "C" fn(*mut usize) -> HvReturn,
    get_spi_interrupt_range: unsafe extern "C" fn(*mut u32, *mut u32) -> HvReturn,
    get_intid: unsafe extern "C" fn(u32, *mut u32) -> HvReturn,
}

fn resolve(name: &'static [u8]) -> Option<*const c_void> {
    // SAFETY: the name is NUL-terminated, and the Hypervisor framework is
    // linked into this process.
    let symbol = unsafe { libc::dlsym(libc::RTLD_DEFAULT, name.as_ptr().cast()) };
    (!symbol.is_null()).then_some(symbol)
}

fn gic_api() -> Option<&'static GicApi> {
    static API: LazyLock<Option<GicApi>> = LazyLock::new(|| {
        macro_rules! entry {
            ($name:literal, $ty:ty) => {
                // SAFETY: the symbol has the C signature of the Hypervisor
                // framework entry of this name.
                unsafe { std::mem::transmute::<*const c_void, $ty>(resolve(concat!($name, "\0").as_bytes())?) }
            };
        }
        Some(GicApi {
            config_create: entry!("hv_gic_config_create", unsafe extern "C" fn() -> *mut c_void),
            config_set_distributor_base: entry!("hv_gic_config_set_distributor_base", unsafe extern "C" fn(*mut c_void, u64) -> HvReturn),
            config_set_redistributor_base: entry!("hv_gic_config_set_redistributor_base", unsafe extern "C" fn(*mut c_void, u64) -> HvReturn),
            create: entry!("hv_gic_create", unsafe extern "C" fn(*mut c_void) -> HvReturn),
            set_spi: entry!("hv_gic_set_spi", unsafe extern "C" fn(u32, bool) -> HvReturn),
            get_distributor_reg: entry!("hv_gic_get_distributor_reg", unsafe extern "C" fn(u16, *mut u64) -> HvReturn),
            set_distributor_reg: entry!("hv_gic_set_distributor_reg", unsafe extern "C" fn(u16, u64) -> HvReturn),
            get_redistributor_reg: entry!("hv_gic_get_redistributor_reg", unsafe extern "C" fn(HvVcpu, u32, *mut u64) -> HvReturn),
            set_redistributor_reg: entry!("hv_gic_set_redistributor_reg", unsafe extern "C" fn(HvVcpu, u32, u64) -> HvReturn),
            get_icc_reg: entry!("hv_gic_get_icc_reg", unsafe extern "C" fn(HvVcpu, u16, *mut u64) -> HvReturn),
            set_icc_reg: entry!("hv_gic_set_icc_reg", unsafe extern "C" fn(HvVcpu, u16, u64) -> HvReturn),
            get_distributor_size: entry!("hv_gic_get_distributor_size", unsafe extern "C" fn(*mut usize) -> HvReturn),
            get_distributor_base_alignment: entry!("hv_gic_get_distributor_base_alignment", unsafe extern "C" fn(*mut usize) -> HvReturn),
            get_redistributor_size: entry!("hv_gic_get_redistributor_size", unsafe extern "C" fn(*mut usize) -> HvReturn),
            get_redistributor_region_size: entry!("hv_gic_get_redistributor_region_size", unsafe extern "C" fn(*mut usize) -> HvReturn),
            get_redistributor_base_alignment: entry!("hv_gic_get_redistributor_base_alignment", unsafe extern "C" fn(*mut usize) -> HvReturn),
            get_spi_interrupt_range: entry!("hv_gic_get_spi_interrupt_range", unsafe extern "C" fn(*mut u32, *mut u32) -> HvReturn),
            get_intid: entry!("hv_gic_get_intid", unsafe extern "C" fn(u32, *mut u32) -> HvReturn),
        })
    });
    API.as_ref()
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn frame_failure(code: HvReturn) -> Failure {
    let number = i64::from(code as u32);
    let detail = match code {
        HV_DENIED => "Hypervisor.framework denied access: the executable needs the com.apple.security.hypervisor entitlement, or the host refused the VM",
        HV_UNSUPPORTED => "Hypervisor.framework does not support this feature on this host",
        HV_BAD_ARGUMENT => "Hypervisor.framework rejected an argument",
        HV_ILLEGAL_GUEST_STATE => "Hypervisor.framework refused an illegal guest state",
        HV_EXISTS => "Hypervisor.framework reports the resource already exists",
        HV_NO_RESOURCES => "Hypervisor.framework ran out of host resources",
        HV_NO_DEVICE => "Hypervisor.framework has no such device",
        HV_BUSY => "Hypervisor.framework reports the resource is busy",
        HV_ERROR => "Hypervisor.framework reported a failure",
        _ => "Hypervisor.framework reported an unknown return code",
    };
    let kind = match code {
        HV_DENIED => Kind::Denied,
        HV_UNSUPPORTED => Kind::Unsupported,
        HV_BAD_ARGUMENT | HV_ILLEGAL_GUEST_STATE => Kind::Invalid,
        HV_BUSY => Kind::Busy,
        _ => Kind::Host,
    };
    Failure { kind, detail: format!("{detail} (code {number:#x})"), code: Some(number) }
}

fn checked(code: HvReturn) -> Result<(), Failure> {
    if code == HV_SUCCESS { Ok(()) } else { Err(frame_failure(code)) }
}

impl Failure {
    fn io(detail: &str, error: &io::Error) -> Self {
        Self { kind: Kind::Host, detail: format!("{detail}: {error}"), code: error.raw_os_error().map(i64::from) }
    }
}

struct Registry {
    next_handle: i64,
    vm: Option<Arc<Vm>>,
    handles: BTreeMap<i64, Handle>,
}

#[derive(Clone)]
enum Handle {
    Vm(Arc<Vm>),
    Vcpu(Arc<Vcpu>),
}

static REGISTRY: LazyLock<Mutex<Registry>> = LazyLock::new(|| {
    Mutex::new(Registry { next_handle: 1, vm: None, handles: BTreeMap::new() })
});

struct Vm {
    id: i64,
    inner: Mutex<VmInner>,
}

#[derive(Default)]
struct VmInner {
    vcpus: BTreeMap<i64, Arc<Vcpu>>,
    maps: Vec<GuestMap>,
    next_slot: u32,
    gic: GicState,
}

#[derive(Clone, Copy, Default, Eq, PartialEq)]
enum GicState {
    #[default]
    Absent,
    Created,
    Released,
}

struct GuestMap {
    ipa: u64,
    length: u64,
    host_start: usize,
    slot: u32,
}

impl GuestMap {
    fn ipa_end(&self) -> u64 {
        self.ipa + self.length
    }

    fn host_end(&self) -> usize {
        self.host_start + self.length as usize
    }
}

struct Vcpu {
    handle: i64,
    vm_handle: i64,
    shared: Arc<VcpuShared>,
}

struct VcpuShared {
    /// Serializes requests to the worker thread.
    op: Mutex<()>,
    state: Mutex<VcpuState>,
    changed: Condvar,
    bell: UnixDatagram,
    ringer: UnixDatagram,
    thread: Mutex<Option<JoinHandle<()>>>,
}

struct VcpuState {
    id: Option<HvVcpu>,
    phase: Phase,
    exit: Option<Result<Exit, HvReturn>>,
    create_error: Option<HvReturn>,
    request: Option<Request>,
    reply: Option<Result<Payload, Failure>>,
    finished: bool,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Phase {
    Idle,
    Running,
    Exited,
    Closed,
}

enum Request {
    Run,
    Op(Op),
}

enum Op {
    GetReg(u32),
    SetReg(u32, u64),
    GetSysReg(u16),
    SetSysReg(u16, u64),
    GetSimdReg(u32),
    SetSimdReg(u32, [u8; 16]),
    SetPendingInterrupt(u32, bool),
    GetVtimerMask,
    SetVtimerMask(bool),
    GetVtimerOffset,
    SetVtimerOffset(u64),
    GetExecTime,
    GetGicRedistributorReg(u32),
    SetGicRedistributorReg(u32, u64),
    GetGicIccReg(u16),
    SetGicIccReg(u16, u64),
    Destroy,
}

enum Payload {
    Unit,
    Int(u64),
    Bool(bool),
    Bytes([u8; 16]),
}

fn lookup_vm(handle: i64) -> Result<Arc<Vm>, Failure> {
    let registry = lock(&REGISTRY);
    match registry.handles.get(&handle) {
        Some(Handle::Vm(vm)) => Ok(vm.clone()),
        Some(Handle::Vcpu(_)) => Err(Failure::invalid("the handle is a vCPU, not a VM")),
        // Handles are allocated in increasing order and never reused, so a
        // missing handle below the next one was destroyed.
        None if handle > 0 && handle < registry.next_handle => Err(Failure::closed()),
        None => Err(Failure::invalid("unknown handle")),
    }
}

fn lookup_vcpu(handle: i64) -> Result<Arc<Vcpu>, Failure> {
    let registry = lock(&REGISTRY);
    match registry.handles.get(&handle) {
        Some(Handle::Vcpu(vcpu)) => Ok(vcpu.clone()),
        Some(Handle::Vm(_)) => Err(Failure::invalid("the handle is a VM, not a vCPU")),
        None if handle > 0 && handle < registry.next_handle => Err(Failure::closed()),
        None => Err(Failure::invalid("unknown handle")),
    }
}

fn exit_from_raw(exit: &RawExit) -> Exit {
    match exit.reason {
        HV_EXIT_REASON_CANCELED => Exit::Canceled,
        HV_EXIT_REASON_EXCEPTION => Exit::Exception {
            syndrome: exit.exception.syndrome,
            virtual_address: exit.exception.virtual_address,
            physical_address: exit.exception.physical_address,
        },
        HV_EXIT_REASON_VTIMER_ACTIVATED => Exit::VtimerActivated,
        _ => Exit::Unknown,
    }
}

fn handled(code: HvReturn, payload: Payload) -> Result<Payload, Failure> {
    if code == HV_SUCCESS { Ok(payload) } else { Err(frame_failure(code)) }
}

fn execute(id: HvVcpu, op: Op) -> Result<Payload, Failure> {
    // SAFETY: every call runs on the vCPU's own thread while the vCPU exists
    // and is not running, and each pointer names a live stack local.
    unsafe {
        match op {
            Op::GetReg(reg) => {
                let mut value = 0u64;
                handled(hv_vcpu_get_reg(id, reg, &raw mut value), Payload::Int(value))
            }
            Op::SetReg(reg, value) => handled(hv_vcpu_set_reg(id, reg, value), Payload::Unit),
            Op::GetSysReg(reg) => {
                let mut value = 0u64;
                handled(hv_vcpu_get_sys_reg(id, reg, &raw mut value), Payload::Int(value))
            }
            Op::SetSysReg(reg, value) => handled(hv_vcpu_set_sys_reg(id, reg, value), Payload::Unit),
            Op::GetSimdReg(reg) => {
                let mut value: uint8x16_t = std::mem::zeroed();
                let rc = hv_vcpu_get_simd_fp_reg(id, reg, &raw mut value);
                handled(rc, Payload::Bytes(std::mem::transmute::<uint8x16_t, [u8; 16]>(value)))
            }
            Op::SetSimdReg(reg, value) => {
                let vector: uint8x16_t = std::mem::transmute::<[u8; 16], uint8x16_t>(value);
                handled(hv_vcpu_set_simd_fp_reg(id, reg, vector), Payload::Unit)
            }
            Op::SetPendingInterrupt(kind, pending) => {
                handled(hv_vcpu_set_pending_interrupt(id, kind, pending), Payload::Unit)
            }
            Op::GetVtimerMask => {
                let mut masked = false;
                handled(hv_vcpu_get_vtimer_mask(id, &raw mut masked), Payload::Bool(masked))
            }
            Op::SetVtimerMask(masked) => handled(hv_vcpu_set_vtimer_mask(id, masked), Payload::Unit),
            Op::GetVtimerOffset => {
                let mut offset = 0u64;
                handled(hv_vcpu_get_vtimer_offset(id, &raw mut offset), Payload::Int(offset))
            }
            Op::SetVtimerOffset(offset) => handled(hv_vcpu_set_vtimer_offset(id, offset), Payload::Unit),
            Op::GetExecTime => {
                let mut time = 0u64;
                handled(hv_vcpu_get_exec_time(id, &raw mut time), Payload::Int(time))
            }
            Op::GetGicRedistributorReg(reg) => {
                let api = gic_api().ok_or_else(gic_unavailable)?;
                let mut value = 0u64;
                handled((api.get_redistributor_reg)(id, reg, &raw mut value), Payload::Int(value))
            }
            Op::SetGicRedistributorReg(reg, value) => {
                let api = gic_api().ok_or_else(gic_unavailable)?;
                handled((api.set_redistributor_reg)(id, reg, value), Payload::Unit)
            }
            Op::GetGicIccReg(reg) => {
                let api = gic_api().ok_or_else(gic_unavailable)?;
                let mut value = 0u64;
                handled((api.get_icc_reg)(id, reg, &raw mut value), Payload::Int(value))
            }
            Op::SetGicIccReg(reg, value) => {
                let api = gic_api().ok_or_else(gic_unavailable)?;
                handled((api.set_icc_reg)(id, reg, value), Payload::Unit)
            }
            Op::Destroy => handled(hv_vcpu_destroy(id), Payload::Unit),
        }
    }
}

fn serve(shared: Arc<VcpuShared>) {
    let mut id: HvVcpu = 0;
    let mut exit: *mut RawExit = std::ptr::null_mut();
    // SAFETY: this thread owns the vCPU from here until hv_vcpu_destroy, and
    // the pointers name live locals the framework writes on success.
    let created = unsafe { hv_vcpu_create(&raw mut id, &raw mut exit, std::ptr::null_mut()) };
    {
        let mut state = lock(&shared.state);
        if created != HV_SUCCESS {
            state.create_error = Some(created);
            state.finished = true;
            shared.changed.notify_all();
            return;
        }
        state.id = Some(id);
        shared.changed.notify_all();
    }
    loop {
        let request = {
            let mut state = lock(&shared.state);
            loop {
                if let Some(request) = state.request.take() {
                    break request;
                }
                if state.finished {
                    return;
                }
                state = shared.changed.wait(state).unwrap_or_else(PoisonError::into_inner);
            }
        };
        match request {
            Request::Run => {
                // SAFETY: the vCPU was created on this thread and is not destroyed yet.
                let rc = unsafe { hv_vcpu_run(id) };
                let outcome = if rc == HV_SUCCESS {
                    // SAFETY: `exit` points to the exit record Hypervisor.framework
                    // owns for this vCPU, valid until hv_vcpu_destroy; it was
                    // written by the run that just returned on this thread.
                    Ok(exit_from_raw(unsafe { &*exit }))
                } else {
                    Err(rc)
                };
                let mut state = lock(&shared.state);
                state.exit = Some(outcome);
                state.phase = Phase::Exited;
                // A full datagram queue still means an exit is waiting.
                let _ = send(&shared.ringer, &[1], SendFlags::DONTWAIT);
                shared.changed.notify_all();
            }
            Request::Op(op) => {
                let destroy = matches!(op, Op::Destroy);
                let result = execute(id, op);
                let destroyed = destroy && result.is_ok();
                let mut state = lock(&shared.state);
                state.reply = Some(result);
                if destroyed {
                    state.phase = Phase::Closed;
                    state.finished = true;
                }
                shared.changed.notify_all();
                if destroyed {
                    return;
                }
            }
        }
    }
}

impl VcpuShared {
    /// Runs one operation on the vCPU's worker thread, when it is stopped.
    fn request(&self, op: Op) -> Result<Payload, Failure> {
        let _guard = lock(&self.op);
        let mut state = lock(&self.state);
        if state.finished || state.phase == Phase::Closed {
            return Err(Failure::closed());
        }
        if state.phase == Phase::Running {
            return Err(Failure::invalid("the vCPU is running; call hv_stop or take its exit first"));
        }
        state.reply = None;
        state.request = Some(Request::Op(op));
        self.changed.notify_all();
        while state.reply.is_none() {
            if state.finished && state.request.is_none() {
                return Err(Failure::closed());
            }
            state = self.changed.wait(state).unwrap_or_else(PoisonError::into_inner);
        }
        state.reply.take().expect("the settled request keeps its reply")
    }
}

impl Vcpu {
    fn spawn(vm_handle: i64, handle: i64) -> Result<Arc<Vcpu>, Failure> {
        let (bell, ringer) = UnixDatagram::pair().map_err(|error| Failure::io("creating the exit descriptor", &error))?;
        // A full queue makes a send fail with EAGAIN; never raise SIGPIPE.
        if let Err(error) = rustix::net::sockopt::set_socket_nosigpipe(&ringer, true) {
            return Err(Failure::io(
                "marking the exit socket NOSIGPIPE",
                &io::Error::from_raw_os_error(error.raw_os_error()),
            ));
        }
        let shared = Arc::new(VcpuShared {
            op: Mutex::new(()),
            state: Mutex::new(VcpuState {
                id: None,
                phase: Phase::Idle,
                exit: None,
                create_error: None,
                request: None,
                reply: None,
                finished: false,
            }),
            changed: Condvar::new(),
            bell,
            ringer,
            thread: Mutex::new(None),
        });
        let worker = shared.clone();
        let thread = std::thread::Builder::new()
            .name("hvf-vcpu".into())
            .spawn(move || serve(worker))
            .map_err(|error| Failure::io("starting the vCPU thread", &error))?;
        *lock(&shared.thread) = Some(thread);
        let mut state = lock(&shared.state);
        while state.id.is_none() && state.create_error.is_none() {
            state = shared.changed.wait(state).unwrap_or_else(PoisonError::into_inner);
        }
        if let Some(code) = state.create_error {
            drop(state);
            if let Some(thread) = lock(&shared.thread).take() {
                let _ = thread.join();
            }
            return Err(frame_failure(code));
        }
        drop(state);
        Ok(Arc::new(Vcpu { handle, vm_handle, shared }))
    }
}

/// Stops a running vCPU and waits until its thread has recorded the exit.
fn stop_vcpu(vcpu: &Vcpu) -> Result<(), Failure> {
    let _guard = lock(&vcpu.shared.op);
    let mut state = lock(&vcpu.shared.state);
    if state.phase != Phase::Running {
        return Ok(());
    }
    let id = state.id.ok_or_else(Failure::closed)?;
    let mut list = [id];
    // SAFETY: the vCPU id is live, and Hypervisor.framework accepts
    // hv_vcpus_exit from any thread.
    let rc = unsafe { hv_vcpus_exit(list.as_mut_ptr(), 1) };
    if rc != HV_SUCCESS {
        return Err(frame_failure(rc));
    }
    while state.phase == Phase::Running {
        state = vcpu.shared.changed.wait(state).unwrap_or_else(PoisonError::into_inner);
    }
    // If the run had already produced its own exit when hv_vcpus_exit landed,
    // the cancel stayed pending for the next entry. Consume it now so a later
    // hv_resume enters the guest instead of reporting a spurious Canceled.
    let latched = matches!(state.exit, Some(outcome) if !matches!(outcome, Ok(Exit::Canceled)));
    if state.phase == Phase::Exited && latched {
        let saved = state.exit.take();
        state.phase = Phase::Running;
        state.request = Some(Request::Run);
        vcpu.shared.changed.notify_all();
        while state.phase == Phase::Running {
            state = vcpu.shared.changed.wait(state).unwrap_or_else(PoisonError::into_inner);
        }
        state.exit = saved;
        state.phase = Phase::Exited;
    }
    Ok(())
}

fn destroy_vcpu(vcpu: &Arc<Vcpu>) -> Result<(), Failure> {
    stop_vcpu(vcpu)?;
    vcpu.shared.request(Op::Destroy)?;
    if let Some(thread) = lock(&vcpu.shared.thread).take() {
        let _ = thread.join();
    }
    {
        let mut state = lock(&vcpu.shared.state);
        state.phase = Phase::Closed;
        state.finished = true;
        state.exit = None;
    }
    let vm = {
        let mut registry = lock(&REGISTRY);
        registry.handles.remove(&vcpu.handle);
        match registry.handles.get(&vcpu.vm_handle) {
            Some(Handle::Vm(vm)) => Some(vm.clone()),
            _ => None,
        }
    };
    if let Some(vm) = vm {
        lock(&vm.inner).vcpus.remove(&vcpu.handle);
    }
    Ok(())
}

fn payload_int(payload: Payload) -> u64 {
    match payload {
        Payload::Int(value) => value,
        _ => unreachable!("an Int register request returns an Int payload"),
    }
}

fn payload_bool(payload: Payload) -> bool {
    match payload {
        Payload::Bool(value) => value,
        _ => unreachable!("a Bool register request returns a Bool payload"),
    }
}

fn payload_bytes(payload: Payload) -> [u8; 16] {
    match payload {
        Payload::Bytes(value) => value,
        _ => unreachable!("a SIMD register request returns a Bytes payload"),
    }
}

pub(crate) fn page_size() -> Result<u64, Failure> {
    Ok(PAGE_SIZE)
}

pub(crate) fn register_names(kind: RegisterKind) -> Result<Vec<&'static str>, Failure> {
    Ok(match kind {
        RegisterKind::General => GPR_NAMES.to_vec(),
        RegisterKind::System => sys_regs::SYS_REGS.iter().map(|(name, _)| *name).collect(),
        RegisterKind::Simd => SIMD_NAMES.to_vec(),
    })
}

pub(crate) fn max_vcpu_count() -> Result<i64, Failure> {
    let mut count = 0u32;
    // SAFETY: the pointer names a live local the framework writes on success.
    checked(unsafe { hv_vm_get_max_vcpu_count(&raw mut count) })?;
    Ok(i64::from(count))
}

pub(crate) fn vm_create() -> Result<i64, Failure> {
    let mut registry = lock(&REGISTRY);
    if registry.vm.is_some() {
        return Err(Failure::new(Kind::Busy, "this process already has a VM; destroy it first"));
    }
    // SAFETY: a null configuration selects the default one.
    let rc = unsafe { hv_vm_create(std::ptr::null_mut()) };
    checked(rc)?;
    let id = registry.next_handle;
    registry.next_handle += 1;
    let vm = Arc::new(Vm { id, inner: Mutex::new(VmInner::default()) });
    registry.handles.insert(id, Handle::Vm(vm.clone()));
    registry.vm = Some(vm);
    Ok(id)
}

pub(crate) fn vm_destroy(handle: i64) -> Result<(), Failure> {
    let vm = lookup_vm(handle)?;
    let vcpus: Vec<Arc<Vcpu>> = lock(&vm.inner).vcpus.values().cloned().collect();
    let mut first_failure = None;
    let mut remaining = Vec::new();
    for vcpu in vcpus {
        if let Err(failure) = destroy_vcpu(&vcpu) {
            if first_failure.is_none() {
                first_failure = Some(failure);
            }
            remaining.push(vcpu);
        }
    }
    if !remaining.is_empty() {
        // A vCPU that could not be destroyed still owns the VM.
        return Err(first_failure.expect("a remaining vCPU keeps its failure"));
    }
    let maps = {
        let mut inner = lock(&vm.inner);
        inner.gic = GicState::Absent;
        std::mem::take(&mut inner.maps)
    };
    for map in maps {
        // SAFETY: the mapping was made by this VM and has not been unmapped.
        let rc = unsafe { hv_vm_unmap(map.ipa, map.length as usize) };
        guest_memory::drop_slot(Owner::Vm(vm.id), map.slot);
        if rc != HV_SUCCESS && first_failure.is_none() {
            first_failure = Some(frame_failure(rc));
        }
    }
    guest_memory::close_vm(Owner::Vm(vm.id));
    // SAFETY: this process owns the one VM, and every vCPU it had is destroyed.
    let rc = unsafe { hv_vm_destroy() };
    if rc == HV_SUCCESS {
        let mut registry = lock(&REGISTRY);
        registry.handles.remove(&handle);
        if registry.vm.as_ref().is_some_and(|current| current.id == vm.id) {
            registry.vm = None;
        }
    } else if first_failure.is_none() {
        first_failure = Some(frame_failure(rc));
    }
    match first_failure {
        Some(failure) => Err(failure),
        None => Ok(()),
    }
}

fn page_multiple(name: &str, value: i64) -> Result<u64, Failure> {
    let value = u64::try_from(value).map_err(|_| Failure::invalid(format!("{name} must not be negative")))?;
    if value == 0 || value % PAGE_SIZE != 0 {
        return Err(Failure::invalid(format!(
            "{name} must be a positive multiple of the {PAGE_SIZE}-byte page size"
        )));
    }
    Ok(value)
}

/// A guest physical address or host offset: zero or a multiple of the page size.
fn ipa_multiple(name: &str, value: i64) -> Result<u64, Failure> {
    let value = u64::try_from(value).map_err(|_| Failure::invalid(format!("{name} must not be negative")))?;
    if value % PAGE_SIZE != 0 {
        return Err(Failure::invalid(format!("{name} must be a multiple of the {PAGE_SIZE}-byte page size")));
    }
    Ok(value)
}

pub(crate) fn vm_map(
    handle: i64,
    mapping: &SharedMapping,
    offset: i64,
    length: i64,
    ipa: i64,
    perms: Perms,
) -> Result<(), Failure> {
    let vm = lookup_vm(handle)?;
    let offset = ipa_multiple("offset", offset)?;
    let length = page_multiple("length", length)?;
    let ipa = ipa_multiple("ipa", ipa)?;
    let ipa_end = ipa.checked_add(length).ok_or_else(|| Failure::invalid("ipa and length wrap the guest address space"))?;
    let span = crate::source::Span::new(crate::source::SourceId::new(0), 0, 0);
    let (host_start, count) = mapping.host_range(offset, length, span).map_err(|error| Failure::invalid(error.message.clone()))?;
    if host_start % PAGE_SIZE as usize != 0 {
        return Err(Failure::invalid(format!("the host address is not aligned to the {PAGE_SIZE}-byte page size")));
    }
    let host_end = host_start.checked_add(count).ok_or_else(|| Failure::invalid("the host range wraps"))?;
    {
        let mut inner = lock(&vm.inner);
        for existing in &inner.maps {
            if ipa < existing.ipa_end() && existing.ipa < ipa_end {
                return Err(Failure::invalid(format!(
                    "the guest range {ipa:#x}..{ipa_end:#x} overlaps the live mapping {:#x}..{:#x}",
                    existing.ipa,
                    existing.ipa_end(),
                )));
            }
            if host_start < existing.host_end() && existing.host_start < host_end {
                return Err(Failure::invalid(format!(
                    "the host range overlaps the live mapping at guest address {:#x}",
                    existing.ipa,
                )));
            }
        }
        let mut flags = 0u64;
        if perms.read { flags |= HV_MEMORY_READ; }
        if perms.write { flags |= HV_MEMORY_WRITE; }
        if perms.exec { flags |= HV_MEMORY_EXEC; }
        let slot = inner.next_slot;
        inner.next_slot += 1;
        guest_memory::register_slot(Owner::Vm(vm.id), slot, mapping.id(), offset, length);
        // SAFETY: the host range is mapped and pinned by the registration
        // recorded above, and every argument was checked against the page size
        // and the VM's live mappings.
        let rc = unsafe { hv_vm_map(host_start as *mut c_void, ipa, length as usize, flags) };
        if rc != HV_SUCCESS {
            guest_memory::drop_slot(Owner::Vm(vm.id), slot);
            return Err(frame_failure(rc));
        }
        inner.maps.push(GuestMap { ipa, length, host_start, slot });
    }
    Ok(())
}

pub(crate) fn vm_unmap(handle: i64, ipa: i64, length: i64) -> Result<(), Failure> {
    let vm = lookup_vm(handle)?;
    let ipa = ipa_multiple("ipa", ipa)?;
    let length = page_multiple("length", length)?;
    let mut inner = lock(&vm.inner);
    let Some(index) = inner.maps.iter().position(|map| map.ipa == ipa && map.length == length) else {
        return Err(Failure::invalid(format!(
            "no live mapping covers exactly guest address {ipa:#x} and length {length:#x}; mappings are unmapped whole"
        )));
    };
    // SAFETY: the mapping is live in this VM.
    let rc = unsafe { hv_vm_unmap(ipa, length as usize) };
    if rc != HV_SUCCESS {
        return Err(frame_failure(rc));
    }
    let map = inner.maps.remove(index);
    guest_memory::drop_slot(Owner::Vm(vm.id), map.slot);
    Ok(())
}

pub(crate) fn vcpu_create(handle: i64) -> Result<i64, Failure> {
    let vm = lookup_vm(handle)?;
    let id = {
        let mut registry = lock(&REGISTRY);
        let id = registry.next_handle;
        registry.next_handle += 1;
        id
    };
    let vcpu = Vcpu::spawn(handle, id)?;
    lock(&REGISTRY).handles.insert(id, Handle::Vcpu(vcpu.clone()));
    lock(&vm.inner).vcpus.insert(id, vcpu);
    Ok(id)
}

pub(crate) fn vcpu_destroy(handle: i64) -> Result<(), Failure> {
    let vcpu = lookup_vcpu(handle)?;
    destroy_vcpu(&vcpu)
}

pub(crate) fn resume(handle: i64) -> Result<(), Failure> {
    let vcpu = lookup_vcpu(handle)?;
    let _guard = lock(&vcpu.shared.op);
    let mut state = lock(&vcpu.shared.state);
    match state.phase {
        Phase::Idle => {
            state.phase = Phase::Running;
            state.exit = None;
            state.request = Some(Request::Run);
            vcpu.shared.changed.notify_all();
            Ok(())
        }
        Phase::Running => Ok(()),
        Phase::Exited => Err(Failure::invalid("the vCPU has an exit that hv_take_exit has not taken")),
        Phase::Closed => Err(Failure::closed()),
    }
}

pub(crate) fn exited_fd(handle: i64) -> Result<OwnedFd, Failure> {
    let vcpu = lookup_vcpu(handle)?;
    crate::script_descriptors::duplicate(vcpu.shared.bell.as_raw_fd(), 3)
        .map_err(|error| Failure::io("opening the exit descriptor", &error))
}

pub(crate) fn take_exit(handle: i64) -> Result<Exit, Failure> {
    let vcpu = lookup_vcpu(handle)?;
    let _guard = lock(&vcpu.shared.op);
    let mut state = lock(&vcpu.shared.state);
    if state.phase == Phase::Closed || state.finished {
        return Err(Failure::closed());
    }
    if state.phase != Phase::Exited {
        return Err(Failure::invalid("the vCPU has no untaken exit"));
    }
    let Some(outcome) = state.exit.take() else {
        return Err(Failure::invalid("the vCPU has no untaken exit"));
    };
    state.phase = Phase::Idle;
    // One datagram is queued for each exit; drain them all so the descriptor
    // is quiet again until the next exit.
    while recv(&vcpu.shared.bell, &mut [0u8; 1][..], RecvFlags::DONTWAIT).is_ok() {}
    outcome.map_err(frame_failure)
}

pub(crate) fn stop(handle: i64) -> Result<(), Failure> {
    let vm = lookup_vm(handle)?;
    let vcpus: Vec<Arc<Vcpu>> = lock(&vm.inner).vcpus.values().cloned().collect();
    for vcpu in vcpus {
        stop_vcpu(&vcpu)?;
    }
    Ok(())
}

pub(crate) fn get_reg(handle: i64, reg: u32) -> Result<u64, Failure> {
    let vcpu = lookup_vcpu(handle)?;
    Ok(payload_int(vcpu.shared.request(Op::GetReg(reg))?))
}

pub(crate) fn set_reg(handle: i64, reg: u32, value: u64) -> Result<(), Failure> {
    let vcpu = lookup_vcpu(handle)?;
    vcpu.shared.request(Op::SetReg(reg, value)).map(|_| ())
}

pub(crate) fn get_sys_reg(handle: i64, reg: u16) -> Result<u64, Failure> {
    let vcpu = lookup_vcpu(handle)?;
    Ok(payload_int(vcpu.shared.request(Op::GetSysReg(reg))?))
}

pub(crate) fn set_sys_reg(handle: i64, reg: u16, value: u64) -> Result<(), Failure> {
    let vcpu = lookup_vcpu(handle)?;
    vcpu.shared.request(Op::SetSysReg(reg, value)).map(|_| ())
}

pub(crate) fn get_simd_reg(handle: i64, reg: u32) -> Result<[u8; 16], Failure> {
    let vcpu = lookup_vcpu(handle)?;
    Ok(payload_bytes(vcpu.shared.request(Op::GetSimdReg(reg))?))
}

pub(crate) fn set_simd_reg(handle: i64, reg: u32, value: [u8; 16]) -> Result<(), Failure> {
    let vcpu = lookup_vcpu(handle)?;
    vcpu.shared.request(Op::SetSimdReg(reg, value)).map(|_| ())
}

pub(crate) fn set_pending_interrupt(handle: i64, fiq: bool, pending: bool) -> Result<(), Failure> {
    let vcpu = lookup_vcpu(handle)?;
    let kind = if fiq { HV_INTERRUPT_TYPE_FIQ } else { HV_INTERRUPT_TYPE_IRQ };
    vcpu.shared.request(Op::SetPendingInterrupt(kind, pending)).map(|_| ())
}

pub(crate) fn get_vtimer_mask(handle: i64) -> Result<bool, Failure> {
    let vcpu = lookup_vcpu(handle)?;
    Ok(payload_bool(vcpu.shared.request(Op::GetVtimerMask)?))
}

pub(crate) fn set_vtimer_mask(handle: i64, masked: bool) -> Result<(), Failure> {
    let vcpu = lookup_vcpu(handle)?;
    vcpu.shared.request(Op::SetVtimerMask(masked)).map(|_| ())
}

pub(crate) fn get_vtimer_offset(handle: i64) -> Result<u64, Failure> {
    let vcpu = lookup_vcpu(handle)?;
    Ok(payload_int(vcpu.shared.request(Op::GetVtimerOffset)?))
}

pub(crate) fn set_vtimer_offset(handle: i64, offset: u64) -> Result<(), Failure> {
    let vcpu = lookup_vcpu(handle)?;
    vcpu.shared.request(Op::SetVtimerOffset(offset)).map(|_| ())
}

pub(crate) fn get_exec_time(handle: i64) -> Result<u64, Failure> {
    let vcpu = lookup_vcpu(handle)?;
    Ok(payload_int(vcpu.shared.request(Op::GetExecTime)?))
}

fn gic_unavailable() -> Failure {
    Failure::unsupported("this macOS release or host has no Hypervisor.framework GIC v3 device")
}

fn read_size(getter: unsafe extern "C" fn(*mut usize) -> HvReturn) -> Result<u64, Failure> {
    let mut value = 0usize;
    // SAFETY: the pointer names a live local the framework writes on success.
    checked(unsafe { getter(&raw mut value) })?;
    Ok(value as u64)
}

pub(crate) fn gic_config() -> Result<GicConfig, Failure> {
    let api = gic_api().ok_or_else(gic_unavailable)?;
    let distributor_size = read_size(api.get_distributor_size)?;
    let distributor_base_alignment = read_size(api.get_distributor_base_alignment)?;
    let redistributor_size = read_size(api.get_redistributor_size)?;
    let redistributor_region_size = read_size(api.get_redistributor_region_size)?;
    let redistributor_base_alignment = read_size(api.get_redistributor_base_alignment)?;
    let mut spi_base = 0u32;
    let mut spi_count = 0u32;
    // SAFETY: both pointers name live locals the framework writes on success.
    checked(unsafe { (api.get_spi_interrupt_range)(&raw mut spi_base, &raw mut spi_count) })?;
    let mut timer_irq = 0u32;
    // SAFETY: the pointer names a live local the framework writes on success.
    checked(unsafe { (api.get_intid)(HV_GIC_INT_EL1_VIRTUAL_TIMER, &raw mut timer_irq) })?;
    Ok(GicConfig {
        distributor_size,
        distributor_base_alignment,
        redistributor_size,
        redistributor_region_size,
        redistributor_base_alignment,
        spi_base,
        spi_count,
        timer_irq,
    })
}

fn gic_base(name: &str, value: i64, alignment: u64) -> Result<u64, Failure> {
    let value = u64::try_from(value).map_err(|_| Failure::invalid(format!("{name} must not be negative")))?;
    if alignment == 0 || value % alignment != 0 {
        return Err(Failure::invalid(format!("{name} must be aligned to {alignment} bytes")));
    }
    Ok(value)
}

pub(crate) fn gic_create(handle: i64, distributor_base: i64, redistributor_base: i64) -> Result<(), Failure> {
    let vm = lookup_vm(handle)?;
    let api = gic_api().ok_or_else(gic_unavailable)?;
    let config = gic_config()?;
    let distributor = gic_base("distributor_base", distributor_base, config.distributor_base_alignment)?;
    let redistributor = gic_base("redistributor_base", redistributor_base, config.redistributor_base_alignment)?;
    let distributor_end = distributor
        .checked_add(config.distributor_size)
        .ok_or_else(|| Failure::invalid("the distributor region wraps"))?;
    let redistributor_end = redistributor
        .checked_add(config.redistributor_region_size)
        .ok_or_else(|| Failure::invalid("the redistributor region wraps"))?;
    if distributor < redistributor_end && redistributor < distributor_end {
        return Err(Failure::invalid("the distributor and redistributor regions overlap"));
    }
    let mut inner = lock(&vm.inner);
    match inner.gic {
        GicState::Created => return Err(Failure::invalid("the VM already has a GIC")),
        GicState::Released => return Err(Failure::invalid("the VM's GIC was already created and released")),
        GicState::Absent => {}
    }
    if !inner.vcpus.is_empty() {
        return Err(Failure::invalid("create the GIC before any vCPU"));
    }
    for existing in &inner.maps {
        let ipa = existing.ipa;
        let end = existing.ipa_end();
        if distributor < end && ipa < distributor_end {
            return Err(Failure::invalid(format!("the distributor region overlaps guest memory at {ipa:#x}")));
        }
        if redistributor < end && ipa < redistributor_end {
            return Err(Failure::invalid(format!("the redistributor region overlaps guest memory at {ipa:#x}")));
        }
    }
    // SAFETY: the constructor returns an os_object the framework owns; every
    // use below passes it back and it is released once on every path.
    let cfg = unsafe { (api.config_create)() };
    if cfg.is_null() {
        return Err(Failure::new(Kind::Host, "Hypervisor.framework could not create a GIC configuration"));
    }
    // SAFETY: cfg names the live configuration object.
    let set_distributor = unsafe { (api.config_set_distributor_base)(cfg, distributor) };
    let set_redistributor = if set_distributor == HV_SUCCESS {
        // SAFETY: cfg names the live configuration object.
        unsafe { (api.config_set_redistributor_base)(cfg, redistributor) }
    } else {
        set_distributor
    };
    let created = if set_distributor == HV_SUCCESS && set_redistributor == HV_SUCCESS {
        // SAFETY: cfg names the live configuration object; the VM exists and
        // has no vCPU yet.
        unsafe { (api.create)(cfg) }
    } else {
        if set_distributor == HV_SUCCESS { set_redistributor } else { set_distributor }
    };
    // SAFETY: cfg is the configuration object created above and is not used again.
    unsafe { os_release(cfg) };
    checked(created)?;
    inner.gic = GicState::Created;
    Ok(())
}

pub(crate) fn gic_destroy(handle: i64) -> Result<(), Failure> {
    let vm = lookup_vm(handle)?;
    let mut inner = lock(&vm.inner);
    match inner.gic {
        GicState::Absent => Err(Failure::invalid("the VM has no GIC")),
        GicState::Released => Err(Failure::invalid("the GIC was already released")),
        GicState::Created => {
            // Hypervisor.framework has no destroy: the device ends with
            // hv_vm_destroy, so this releases XSH's claim only.
            inner.gic = GicState::Released;
            Ok(())
        }
    }
}

/// The GIC distributor register window and its 64-bit IROUTER range.
const DISTRIBUTOR_REG_END: u32 = 0x10000;
const IROUTER_REG_START: u32 = 0x6000;
const IROUTER_REG_END: u32 = 0x8000;
/// One redistributor frame: GICR RD_base and SGI_base.
const REDISTRIBUTOR_REG_END: u32 = 0x20000;
/// The `hv_gic_icc_reg_t` values of the ICC CPU-interface registers.
const ICC_REGS: [u16; 9] = [0xc230, 0xc643, 0xc644, 0xc648, 0xc663, 0xc664, 0xc665, 0xc666, 0xc667];

fn distributor_reg(reg: i64) -> Result<u16, Failure> {
    let reg = u32::try_from(reg).map_err(|_| {
        Failure::invalid(format!(
            "the GIC distributor register {reg} is outside 0..{DISTRIBUTOR_REG_END:#x}"
        ))
    })?;
    if reg >= DISTRIBUTOR_REG_END {
        return Err(Failure::invalid(format!(
            "the GIC distributor register {reg:#x} is outside 0..{DISTRIBUTOR_REG_END:#x}"
        )));
    }
    let alignment = if (IROUTER_REG_START..IROUTER_REG_END).contains(&reg) { 8 } else { 4 };
    if reg % alignment != 0 {
        return Err(Failure::invalid(format!(
            "the GIC distributor register {reg:#x} must be {alignment}-byte aligned"
        )));
    }
    Ok(reg as u16)
}

fn redistributor_reg(reg: i64) -> Result<u32, Failure> {
    let reg = u32::try_from(reg).map_err(|_| {
        Failure::invalid(format!(
            "the GIC redistributor register {reg} is outside the redistributor frame 0..{REDISTRIBUTOR_REG_END:#x}"
        ))
    })?;
    if reg >= REDISTRIBUTOR_REG_END {
        return Err(Failure::invalid(format!(
            "the GIC redistributor register {reg:#x} is outside the redistributor frame 0..{REDISTRIBUTOR_REG_END:#x}"
        )));
    }
    if reg % 4 != 0 {
        return Err(Failure::invalid(format!(
            "the GIC redistributor register {reg:#x} must be 4-byte aligned"
        )));
    }
    Ok(reg)
}

fn icc_reg(reg: i64) -> Result<u16, Failure> {
    let reg = u16::try_from(reg)
        .map_err(|_| Failure::invalid(format!("the GIC ICC register {reg} is not a known ICC system register")))?;
    if !ICC_REGS.contains(&reg) {
        return Err(Failure::invalid(format!(
            "the GIC ICC register {reg:#x} is not a known ICC system register"
        )));
    }
    Ok(reg)
}

pub(crate) fn gic_get_distributor_reg(reg: i64) -> Result<u64, Failure> {
    let reg = distributor_reg(reg)?;
    let api = gic_api().ok_or_else(gic_unavailable)?;
    let mut value = 0u64;
    // SAFETY: the pointer names a live local the framework writes on success.
    checked(unsafe { (api.get_distributor_reg)(reg, &raw mut value) })?;
    Ok(value)
}

pub(crate) fn gic_set_distributor_reg(reg: i64, value: u64) -> Result<(), Failure> {
    let reg = distributor_reg(reg)?;
    let api = gic_api().ok_or_else(gic_unavailable)?;
    // SAFETY: the GIC v3 entry points were resolved and the register offset is
    // inside the distributor window.
    checked(unsafe { (api.set_distributor_reg)(reg, value) })
}

pub(crate) fn gic_get_redistributor_reg(handle: i64, reg: i64) -> Result<u64, Failure> {
    let vcpu = lookup_vcpu(handle)?;
    let reg = redistributor_reg(reg)?;
    Ok(payload_int(vcpu.shared.request(Op::GetGicRedistributorReg(reg))?))
}

pub(crate) fn gic_set_redistributor_reg(handle: i64, reg: i64, value: u64) -> Result<(), Failure> {
    let vcpu = lookup_vcpu(handle)?;
    let reg = redistributor_reg(reg)?;
    vcpu.shared.request(Op::SetGicRedistributorReg(reg, value)).map(|_| ())
}

pub(crate) fn gic_get_icc_reg(handle: i64, reg: i64) -> Result<u64, Failure> {
    let vcpu = lookup_vcpu(handle)?;
    let reg = icc_reg(reg)?;
    Ok(payload_int(vcpu.shared.request(Op::GetGicIccReg(reg))?))
}

pub(crate) fn gic_set_icc_reg(handle: i64, reg: i64, value: u64) -> Result<(), Failure> {
    let vcpu = lookup_vcpu(handle)?;
    let reg = icc_reg(reg)?;
    vcpu.shared.request(Op::SetGicIccReg(reg, value)).map(|_| ())
}

fn set_spi_line(handle: i64, intid: i64, level: bool) -> Result<(), Failure> {
    let vm = lookup_vm(handle)?;
    let api = gic_api().ok_or_else(gic_unavailable)?;
    let config = gic_config()?;
    let inner = lock(&vm.inner);
    if inner.gic != GicState::Created {
        return Err(Failure::invalid("the VM has no GIC; create one with hv_gic_create"));
    }
    if !config.holds_spi(intid) {
        return Err(Failure::invalid(format!(
            "intid {intid} is outside the SPI range {}..{}",
            config.spi_base,
            u64::from(config.spi_base) + u64::from(config.spi_count),
        )));
    }
    let intid = u32::try_from(intid).map_err(|_| Failure::invalid("intid is out of range"))?;
    // SAFETY: the GIC exists and intid is inside the host's SPI range.
    checked(unsafe { (api.set_spi)(intid, level) })
}

pub(crate) fn set_spi(handle: i64, intid: i64, level: bool) -> Result<(), Failure> {
    set_spi_line(handle, intid, level)
}

pub(crate) fn set_irq(handle: i64, intid: i64, level: bool) -> Result<(), Failure> {
    // Hypervisor.framework drives only SPI lines from the host, so set_irq
    // shares the SPI path and refuses every other interrupt id.
    set_spi_line(handle, intid, level)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::darwin;
    use crate::source::{SourceId, Span};
    use std::fs::OpenOptions;

    fn span() -> Span {
        Span::new(SourceId::new(0), 0, 0)
    }

    #[test]
    fn unknown_handles_fail_as_invalid_before_any_framework_call() {
        let unknown = 9_000_001;
        assert_eq!(darwin::vm_destroy(unknown).unwrap_err().kind, Kind::Invalid);
        assert_eq!(darwin::vcpu_create(unknown).unwrap_err().kind, Kind::Invalid);
        assert_eq!(darwin::vcpu_destroy(unknown).unwrap_err().kind, Kind::Invalid);
        assert_eq!(darwin::resume(unknown).unwrap_err().kind, Kind::Invalid);
        assert_eq!(darwin::exited_fd(unknown).unwrap_err().kind, Kind::Invalid);
        assert_eq!(darwin::take_exit(unknown).unwrap_err().kind, Kind::Invalid);
        assert_eq!(darwin::stop(unknown).unwrap_err().kind, Kind::Invalid);
        assert_eq!(darwin::get_reg(unknown, 0).unwrap_err().kind, Kind::Invalid);
        assert_eq!(darwin::set_reg(unknown, 0, 1).unwrap_err().kind, Kind::Invalid);
        assert_eq!(darwin::get_sys_reg(unknown, 0).unwrap_err().kind, Kind::Invalid);
        assert_eq!(darwin::set_sys_reg(unknown, 0, 1).unwrap_err().kind, Kind::Invalid);
        assert_eq!(darwin::get_simd_reg(unknown, 0).unwrap_err().kind, Kind::Invalid);
        assert_eq!(darwin::set_simd_reg(unknown, 0, [0; 16]).unwrap_err().kind, Kind::Invalid);
        assert_eq!(darwin::set_pending_interrupt(unknown, false, true).unwrap_err().kind, Kind::Invalid);
        assert_eq!(darwin::get_vtimer_mask(unknown).unwrap_err().kind, Kind::Invalid);
        assert_eq!(darwin::set_vtimer_mask(unknown, true).unwrap_err().kind, Kind::Invalid);
        assert_eq!(darwin::get_vtimer_offset(unknown).unwrap_err().kind, Kind::Invalid);
        assert_eq!(darwin::set_vtimer_offset(unknown, 0).unwrap_err().kind, Kind::Invalid);
        assert_eq!(darwin::get_exec_time(unknown).unwrap_err().kind, Kind::Invalid);
        assert_eq!(darwin::gic_create(unknown, 0, 0).unwrap_err().kind, Kind::Invalid);
        assert_eq!(darwin::gic_destroy(unknown).unwrap_err().kind, Kind::Invalid);
        assert_eq!(darwin::gic_get_redistributor_reg(unknown, 0x10100).unwrap_err().kind, Kind::Invalid);
        assert_eq!(darwin::gic_set_redistributor_reg(unknown, 0x10100, 1).unwrap_err().kind, Kind::Invalid);
        assert_eq!(darwin::gic_get_icc_reg(unknown, 0xc230).unwrap_err().kind, Kind::Invalid);
        assert_eq!(darwin::gic_set_icc_reg(unknown, 0xc230, 1).unwrap_err().kind, Kind::Invalid);
        assert_eq!(darwin::set_spi(unknown, 32, true).unwrap_err().kind, Kind::Invalid);
        assert_eq!(darwin::set_irq(unknown, 32, true).unwrap_err().kind, Kind::Invalid);
        assert_eq!(darwin::vm_unmap(unknown, 0, 16384).unwrap_err().kind, Kind::Invalid);
    }

    #[test]
    fn page_and_ipa_arguments_are_checked_at_the_page_size() {
        assert_eq!(darwin::page_size().unwrap(), 16384);
        assert_eq!(page_multiple("length", 0).unwrap_err().kind, Kind::Invalid);
        assert_eq!(page_multiple("length", 4096).unwrap_err().kind, Kind::Invalid);
        assert_eq!(page_multiple("length", -16384).unwrap_err().kind, Kind::Invalid);
        assert_eq!(page_multiple("length", 16384).unwrap(), 16384);
        assert_eq!(ipa_multiple("ipa", 0).unwrap(), 0);
        assert_eq!(ipa_multiple("ipa", 1).unwrap_err().kind, Kind::Invalid);
        assert_eq!(ipa_multiple("ipa", 0x100000).unwrap(), 0x100000);
        assert_eq!(ipa_multiple("ipa", -16384).unwrap_err().kind, Kind::Invalid);
        let config = GicConfig {
            distributor_size: 65536,
            distributor_base_alignment: 65536,
            redistributor_size: 131072,
            redistributor_region_size: 33_554_432,
            redistributor_base_alignment: 65536,
            spi_base: 32,
            spi_count: 988,
            timer_irq: 27,
        };
        assert!(config.holds_spi(32));
        assert!(config.holds_spi(1019));
        assert!(!config.holds_spi(31));
        assert!(!config.holds_spi(1020));
        assert!(!config.holds_spi(-1));
        assert_eq!(gic_base("base", 0x1000, 65536).unwrap_err().kind, Kind::Invalid);
        assert_eq!(gic_base("base", 0x20000000, 65536).unwrap(), 0x20000000);
        assert_eq!(gic_base("base", -65536, 65536).unwrap_err().kind, Kind::Invalid);
    }

    #[test]
    fn gic_register_arguments_are_checked_before_the_framework() {
        assert_eq!(distributor_reg(0x0000).unwrap(), 0x0000);
        assert_eq!(distributor_reg(0x0100).unwrap(), 0x0100);
        assert_eq!(distributor_reg(0x6000).unwrap(), 0x6000);
        assert_eq!(distributor_reg(0x7ff8).unwrap(), 0x7ff8);
        assert_eq!(distributor_reg(0xfffc).unwrap(), 0xfffc);
        for reg in [-1, 0x10000, 0x0001, 0x6004, 0x7ffc, 0x100000000] {
            assert_eq!(distributor_reg(reg).unwrap_err().kind, Kind::Invalid, "{reg:#x}");
        }
        assert_eq!(redistributor_reg(0x0008).unwrap(), 0x0008);
        assert_eq!(redistributor_reg(0x10100).unwrap(), 0x10100);
        assert_eq!(redistributor_reg(0x1fffc).unwrap(), 0x1fffc);
        for reg in [-1, 0x20000, 0x10002, 0x100000000] {
            assert_eq!(redistributor_reg(reg).unwrap_err().kind, Kind::Invalid, "{reg:#x}");
        }
        for reg in [0xc665, 0xc664, 0xc666, 0xc667, 0xc230, 0xc643, 0xc663, 0xc644, 0xc648] {
            assert_eq!(icc_reg(reg).unwrap(), reg as u16);
        }
        for reg in [-1, 0, 0xc65b, 0xe64d, 0x1c230] {
            assert_eq!(icc_reg(reg).unwrap_err().kind, Kind::Invalid, "{reg:#x}");
        }
        assert_eq!(darwin::gic_get_distributor_reg(0x10000).unwrap_err().kind, Kind::Invalid);
        assert_eq!(darwin::gic_set_distributor_reg(0x6004, 0).unwrap_err().kind, Kind::Invalid);
    }

    #[test]
    fn framework_codes_and_exit_reasons_map_to_the_public_variants() {
        let no_exception = RawExitException { syndrome: 0, virtual_address: 0, physical_address: 0 };
        let exception = RawExit {
            reason: HV_EXIT_REASON_EXCEPTION,
            exception: RawExitException { syndrome: 0x5a00_0000, virtual_address: 16, physical_address: 32 },
        };
        assert_eq!(
            exit_from_raw(&exception),
            Exit::Exception { syndrome: 0x5a00_0000, virtual_address: 16, physical_address: 32 },
        );
        assert_eq!(exit_from_raw(&RawExit { reason: HV_EXIT_REASON_CANCELED, exception: no_exception }), Exit::Canceled);
        assert_eq!(exit_from_raw(&RawExit { reason: HV_EXIT_REASON_VTIMER_ACTIVATED, exception: no_exception }), Exit::VtimerActivated);
        assert_eq!(exit_from_raw(&RawExit { reason: 99, exception: no_exception }), Exit::Unknown);
        assert_eq!(exit_from_raw(&exception).variant(), "Exception");
        assert_eq!(frame_failure(HV_DENIED).kind, Kind::Denied);
        assert_eq!(frame_failure(HV_UNSUPPORTED).kind, Kind::Unsupported);
        assert_eq!(frame_failure(HV_BAD_ARGUMENT).kind, Kind::Invalid);
        assert_eq!(frame_failure(HV_ILLEGAL_GUEST_STATE).kind, Kind::Invalid);
        assert_eq!(frame_failure(HV_BUSY).kind, Kind::Busy);
        assert_eq!(frame_failure(HV_DENIED).code, Some(0xfae9_4007));
        assert_eq!(frame_failure(HV_DENIED).detail.contains("com.apple.security.hypervisor"), true);
        assert!(checked(HV_SUCCESS).is_ok());
        assert_eq!(checked(HV_NO_RESOURCES).unwrap_err().kind, Kind::Host);
    }

    #[test]
    fn register_lists_name_every_variant() {
        assert_eq!(darwin::register_names(RegisterKind::General).unwrap().len(), 35);
        assert_eq!(darwin::register_names(RegisterKind::Simd).unwrap().len(), 32);
        assert_eq!(darwin::register_names(RegisterKind::System).unwrap().len(), 152);
        assert_eq!(darwin::register_names(RegisterKind::General).unwrap()[31], "PC");
        assert_eq!(darwin::register_names(RegisterKind::System).unwrap()[0], "Dbgbvr0El1");
    }

    #[test]
    fn vm_create_denies_without_the_entitlement_or_builds_one_vm() {
        // An unsigned test binary fails closed: `Denied` when Hypervisor.framework exists on the
        // host but the binary lacks the `com.apple.security.hypervisor` entitlement, or
        // `Unsupported` on a host without Hypervisor.framework, such as the virtualized m1-max
        // CI runner (guests only boot where Hypervisor.framework is available).
        match darwin::vm_create() {
            Err(failure) => match failure.kind {
                Kind::Denied => {
                    assert_eq!(failure.code, Some(0xfae9_4007));
                    assert!(failure.detail.contains("com.apple.security.hypervisor"));
                }
                Kind::Unsupported => assert_eq!(failure.code, Some(0xfae9_400f)),
                other => panic!("unexpected failure kind {other:?}: {}", failure.detail),
            },
            Ok(vm) => {
                assert_eq!(darwin::vm_create().unwrap_err().kind, Kind::Busy);
                assert_eq!(darwin::stop(vm).unwrap(), ());
                assert_eq!(darwin::vm_unmap(vm, 0x100000, 16384).unwrap_err().kind, Kind::Invalid);
                darwin::vm_destroy(vm).unwrap();
                assert_eq!(darwin::vm_destroy(vm).unwrap_err().kind, Kind::Closed);
            }
        }
    }

    /// Runs only when the test binary carries the `com.apple.security.hypervisor`
    /// entitlement; plain `cargo test` binaries do not.
    #[test]
    fn entitled_binary_runs_a_minimal_guest_stub() {
        let Ok(vm) = darwin::vm_create() else { return };
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("guest");
        let file = OpenOptions::new().read(true).write(true).create(true).truncate(true).open(&path).unwrap();
        file.set_len(16384).unwrap();
        let mut mapping = crate::modules::fs::map_shared(&file, 16384, span()).unwrap();
        // movz x0, #42 ; hvc #0
        let code = [0xd280_0540u32.to_le_bytes(), 0xd400_0002u32.to_le_bytes()].concat();
        mapping.write_bytes(0, &code, span()).unwrap();
        let perms = Perms { read: true, write: true, exec: true };
        darwin::vm_map(vm, &mapping, 0, 16384, 0x100000, perms).unwrap();
        let vcpu = darwin::vcpu_create(vm).unwrap();
        darwin::set_reg(vcpu, 31, 0x100000).unwrap();
        darwin::set_reg(vcpu, 34, 0x3c5).unwrap();
        let bell = darwin::exited_fd(vcpu).unwrap();
        darwin::resume(vcpu).unwrap();
        let mut buffer = [0u8; 1];
        let _ = recv(&bell, &mut buffer[..], RecvFlags::empty()).unwrap();
        let exit = darwin::take_exit(vcpu).unwrap();
        assert_eq!(exit.variant(), "Exception");
        let Exit::Exception { syndrome, virtual_address, physical_address } = exit else { panic!("exception exit") };
        assert_eq!(syndrome, 0x5a00_0000);
        assert_eq!(virtual_address, 0);
        assert_eq!(physical_address, 0);
        assert_eq!(darwin::get_reg(vcpu, 0).unwrap(), 42);
        assert!(darwin::get_exec_time(vcpu).unwrap() > 0);
        let q = [7u8; 16];
        darwin::set_simd_reg(vcpu, 0, q).unwrap();
        assert_eq!(darwin::get_simd_reg(vcpu, 0).unwrap(), q);
        darwin::vcpu_destroy(vcpu).unwrap();
        darwin::vm_unmap(vm, 0x100000, 16384).unwrap();
        darwin::vm_destroy(vm).unwrap();
        mapping.close(span()).unwrap();
    }
}
