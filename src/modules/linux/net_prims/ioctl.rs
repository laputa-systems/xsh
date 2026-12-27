//! The guarded ioctl: a closed catalogue of network, sound, KVM and seat-device
//! requests, each with a buffer of exactly the size the kernel reads and
//! writes for it. A request whose structure can carry a pointer the kernel
//! follows is left out, or refused when that part of it is used.

use super::{Args, ok};
use crate::modules::linux::kvm;
use crate::runtime::value::{RuntimeError, Value};
use xsh_registry::records::NET_CONSTANTS;

const IFNAMSIZ: usize = 16;
const IFREQ_SIZE: usize = if cfg!(target_pointer_width = "64") { 40 } else { 32 };
const ARPREQ_SIZE: usize = 68;
const IWREQ_SIZE: usize = 32;
const INT_SIZE: usize = 4;
const CTL_ELEM_VALUE_SIZE: usize = 1224;
const CTL_ELEM_INFO_SIZE: usize = 272;
const CTL_ELEM_ID_SIZE: usize = 64;
/// `struct snd_ctl_tlv` before its data: the element number and the length.
const CTL_TLV_HEADER: usize = 8;
const PCM_HW_PARAMS_SIZE: usize = 608;
/// Ethtool command structures are at most a few pages (string tables, stats).
const MAX_PAYLOAD: usize = 64 * 1024;

/// How a request's argument is laid out.
#[derive(Clone, Copy)]
enum Shape {
    /// A `struct ifreq` of the given total size.
    Fixed(usize),
    /// A `struct ifreq` whose data pointer addresses a separate buffer; the
    /// input is the interface name followed by that buffer.
    NamedPayload,
    /// A `struct snd_ctl_elem_info` that creates an element.
    ElementAdd,
    /// A `struct snd_ctl_elem_value`.
    ElementValue,
    /// A `struct snd_ctl_tlv`: the kernel moves as many bytes after the
    /// header as the length in it says, whatever size the request encodes.
    Tlv,
    /// No structure: a non-negative C int passed by value, or nothing.
    Immediate { takes_int: bool, returns_int: bool },
    /// No structure: an unsigned C int passed by value.
    Unsigned,
    /// A structure that starts with the number of entries after its header.
    Counted { header: usize, entry: usize },
    /// A `struct kvm_msrs`. The kernel stops at the first register it refuses
    /// and reports only how many it handled.
    Registers,
}

const NO_ARGUMENT: Shape = Shape::Immediate { takes_int: false, returns_int: false };
const INT_ARGUMENT: Shape = Shape::Immediate { takes_int: true, returns_int: false };
/// The most entries the kernel takes in one counted structure: a GSI routing
/// table. Its other tables are shorter.
const MAX_ENTRIES: usize = 4096;
/// The type byte in the number of every KVM request. A running vCPU blocks any
/// of them, before the kernel looks at the rest of the number.
const KVM_REQUESTS: i64 = 0xae;

/// Request names by argument shape. Numbers come from the shared constant
/// table so the names a script reads and the requests the guard admits agree.
const CATALOGUE: &[(&str, Shape)] = &[
    ("SIOCGIFNAME", Shape::Fixed(IFREQ_SIZE)),
    ("SIOCGIFFLAGS", Shape::Fixed(IFREQ_SIZE)),
    ("SIOCSIFFLAGS", Shape::Fixed(IFREQ_SIZE)),
    ("SIOCGIFADDR", Shape::Fixed(IFREQ_SIZE)),
    ("SIOCSIFADDR", Shape::Fixed(IFREQ_SIZE)),
    ("SIOCGIFDSTADDR", Shape::Fixed(IFREQ_SIZE)),
    ("SIOCSIFDSTADDR", Shape::Fixed(IFREQ_SIZE)),
    ("SIOCGIFBRDADDR", Shape::Fixed(IFREQ_SIZE)),
    ("SIOCSIFBRDADDR", Shape::Fixed(IFREQ_SIZE)),
    ("SIOCGIFNETMASK", Shape::Fixed(IFREQ_SIZE)),
    ("SIOCSIFNETMASK", Shape::Fixed(IFREQ_SIZE)),
    ("SIOCGIFMETRIC", Shape::Fixed(IFREQ_SIZE)),
    ("SIOCSIFMETRIC", Shape::Fixed(IFREQ_SIZE)),
    ("SIOCGIFMTU", Shape::Fixed(IFREQ_SIZE)),
    ("SIOCSIFMTU", Shape::Fixed(IFREQ_SIZE)),
    ("SIOCSIFNAME", Shape::Fixed(IFREQ_SIZE)),
    ("SIOCGIFHWADDR", Shape::Fixed(IFREQ_SIZE)),
    ("SIOCSIFHWADDR", Shape::Fixed(IFREQ_SIZE)),
    ("SIOCGIFTXQLEN", Shape::Fixed(IFREQ_SIZE)),
    ("SIOCSIFTXQLEN", Shape::Fixed(IFREQ_SIZE)),
    ("SIOCGIFINDEX", Shape::Fixed(IFREQ_SIZE)),
    ("SIOCGIFMAP", Shape::Fixed(IFREQ_SIZE)),
    ("SIOCGMIIPHY", Shape::Fixed(IFREQ_SIZE)),
    ("SIOCGMIIREG", Shape::Fixed(IFREQ_SIZE)),
    ("SIOCGARP", Shape::Fixed(ARPREQ_SIZE)),
    ("SIOCSARP", Shape::Fixed(ARPREQ_SIZE)),
    ("SIOCDARP", Shape::Fixed(ARPREQ_SIZE)),
    ("SIOCGIWNAME", Shape::Fixed(IWREQ_SIZE)),
    ("SIOCINQ", Shape::Fixed(INT_SIZE)),
    ("SIOCOUTQ", Shape::Fixed(INT_SIZE)),
    ("SIOCETHTOOL", Shape::NamedPayload),
    ("SNDRV_CTL_IOCTL_CARD_INFO", Shape::Fixed(376)),
    ("SNDRV_CTL_IOCTL_ELEM_INFO", Shape::Fixed(CTL_ELEM_INFO_SIZE)),
    ("SNDRV_CTL_IOCTL_ELEM_READ", Shape::ElementValue),
    ("SNDRV_CTL_IOCTL_ELEM_WRITE", Shape::ElementValue),
    ("SNDRV_CTL_IOCTL_ELEM_ADD", Shape::ElementAdd),
    ("SNDRV_CTL_IOCTL_ELEM_REMOVE", Shape::Fixed(CTL_ELEM_ID_SIZE)),
    ("SNDRV_CTL_IOCTL_SUBSCRIBE_EVENTS", Shape::Fixed(INT_SIZE)),
    ("SNDRV_CTL_IOCTL_TLV_READ", Shape::Tlv),
    ("SNDRV_CTL_IOCTL_TLV_WRITE", Shape::Tlv),
    ("SNDRV_CTL_IOCTL_PCM_PREFER_SUBDEVICE", Shape::Fixed(INT_SIZE)),
    ("SNDRV_PCM_IOCTL_HW_REFINE", Shape::Fixed(PCM_HW_PARAMS_SIZE)),
    ("SNDRV_PCM_IOCTL_HW_PARAMS", Shape::Fixed(PCM_HW_PARAMS_SIZE)),
    ("SNDRV_PCM_IOCTL_SW_PARAMS", Shape::Fixed(136)),
    ("SNDRV_PCM_IOCTL_STATUS", Shape::Fixed(152)),
    ("SNDRV_PCM_IOCTL_DELAY", Shape::Fixed(8)),
    ("SNDRV_PCM_IOCTL_PREPARE", NO_ARGUMENT),
    ("SNDRV_PCM_IOCTL_START", NO_ARGUMENT),
    ("SNDRV_PCM_IOCTL_DROP", NO_ARGUMENT),
    ("SNDRV_PCM_IOCTL_DRAIN", NO_ARGUMENT),
    ("DRM_IOCTL_SET_MASTER", NO_ARGUMENT),
    ("DRM_IOCTL_DROP_MASTER", NO_ARGUMENT),
    // The kernel refuses EVIOCREVOKE with a nonzero argument.
    ("EVIOCREVOKE", NO_ARGUMENT),
    ("VT_GETSTATE", Shape::Fixed(6)),
    ("VT_GETMODE", Shape::Fixed(8)),
    ("VT_SETMODE", Shape::Fixed(8)),
    ("KVM_GET_API_VERSION", Shape::Immediate { takes_int: false, returns_int: true }),
    ("KVM_CHECK_EXTENSION", Shape::Immediate { takes_int: true, returns_int: true }),
    ("KVM_GET_VCPU_MMAP_SIZE", Shape::Immediate { takes_int: false, returns_int: true }),
    ("KVM_CREATE_VM", Shape::Immediate { takes_int: true, returns_int: true }),
    ("KVM_GET_MSR_INDEX_LIST", Shape::Counted { header: 4, entry: 4 }),
    ("KVM_GET_SUPPORTED_CPUID", Shape::Counted { header: 8, entry: 40 }),
    ("KVM_CREATE_VCPU", Shape::Immediate { takes_int: true, returns_int: true }),
    ("KVM_SET_TSS_ADDR", Shape::Unsigned),
    ("KVM_SET_IDENTITY_MAP_ADDR", Shape::Fixed(8)),
    ("KVM_CREATE_IRQCHIP", NO_ARGUMENT),
    ("KVM_IRQ_LINE", Shape::Fixed(8)),
    ("KVM_GET_IRQCHIP", Shape::Fixed(520)),
    ("KVM_SET_IRQCHIP", Shape::Fixed(520)),
    ("KVM_SET_GSI_ROUTING", Shape::Counted { header: 8, entry: 48 }),
    ("KVM_IRQFD", Shape::Fixed(32)),
    ("KVM_CREATE_PIT2", Shape::Fixed(64)),
    ("KVM_IOEVENTFD", Shape::Fixed(64)),
    ("KVM_SET_CLOCK", Shape::Fixed(48)),
    ("KVM_GET_CLOCK", Shape::Fixed(48)),
    ("KVM_SIGNAL_MSI", Shape::Fixed(32)),
    ("KVM_GET_PIT2", Shape::Fixed(112)),
    ("KVM_SET_PIT2", Shape::Fixed(112)),
    ("KVM_GET_REGS", Shape::Fixed(144)),
    ("KVM_SET_REGS", Shape::Fixed(144)),
    ("KVM_GET_SREGS", Shape::Fixed(312)),
    ("KVM_SET_SREGS", Shape::Fixed(312)),
    ("KVM_GET_MSRS", Shape::Registers),
    ("KVM_SET_MSRS", Shape::Registers),
    ("KVM_GET_FPU", Shape::Fixed(416)),
    ("KVM_SET_FPU", Shape::Fixed(416)),
    ("KVM_GET_LAPIC", Shape::Fixed(1024)),
    ("KVM_SET_LAPIC", Shape::Fixed(1024)),
    ("KVM_SET_CPUID2", Shape::Counted { header: 8, entry: 40 }),
    ("KVM_GET_CPUID2", Shape::Counted { header: 8, entry: 40 }),
    ("KVM_GET_MP_STATE", Shape::Fixed(4)),
    ("KVM_SET_MP_STATE", Shape::Fixed(4)),
    ("KVM_NMI", NO_ARGUMENT),
    ("KVM_GET_VCPU_EVENTS", Shape::Fixed(64)),
    ("KVM_SET_VCPU_EVENTS", Shape::Fixed(64)),
    ("KVM_GET_DEBUGREGS", Shape::Fixed(128)),
    ("KVM_SET_DEBUGREGS", Shape::Fixed(128)),
    ("KVM_SET_TSC_KHZ", INT_ARGUMENT),
    ("KVM_GET_TSC_KHZ", Shape::Immediate { takes_int: false, returns_int: true }),
    ("KVM_GET_XSAVE", Shape::Fixed(4096)),
    ("KVM_SET_XSAVE", Shape::Fixed(4096)),
    ("KVM_GET_XCRS", Shape::Fixed(392)),
    ("KVM_SET_XCRS", Shape::Fixed(392)),
    ("KVM_KVMCLOCK_CTRL", NO_ARGUMENT),
    ("TUNSETIFF", Shape::Fixed(IFREQ_SIZE)),
    ("TUNSETOFFLOAD", Shape::Unsigned),
    ("TUNSETVNETHDRSZ", Shape::Fixed(INT_SIZE)),
    ("VT_ACTIVATE", INT_ARGUMENT),
    ("VT_WAITACTIVE", INT_ARGUMENT),
    ("VT_RELDISP", INT_ARGUMENT),
    ("KDGETMODE", Shape::Fixed(INT_SIZE)),
    ("KDSETMODE", INT_ARGUMENT),
    ("KDGKBMODE", Shape::Fixed(INT_SIZE)),
    ("KDSKBMODE", INT_ARGUMENT),
];

fn shape_of(request: i64) -> Option<Shape> {
    CATALOGUE.iter().find_map(|(name, shape)| {
        NET_CONSTANTS
            .iter()
            .any(|(constant, value)| constant == name && *value == request)
            .then_some(*shape)
    })
}

pub(super) fn ioctl(args: &Args<'_>) -> Result<Value, RuntimeError> {
    let fd = args.fd(0)?;
    let request = args.int(1)?;
    let input = args.bytes(2)?;
    let out_len = usize::try_from(args.int(3)?).map_err(|_| args.invalid("out_len must be non-negative"))?;
    let shape = shape_of(request).ok_or_else(|| {
        args.invalid(format!("ioctl request {request:#x} is not in the guarded catalogue"))
    })?;
    let issue = || issue(args, fd, request, shape, input, out_len);
    if (request >> 8) & 0xff == KVM_REQUESTS {
        return kvm::while_stopped(fd, issue).unwrap_or_else(|| {
            Err(args.invalid("the vCPU is running; stop it with linux.kvm_stop or take its exit first"))
        });
    }
    issue()
}

fn issue(
    args: &Args<'_>,
    fd: libc::c_int,
    request: i64,
    shape: Shape,
    input: &[u8],
    out_len: usize,
) -> Result<Value, RuntimeError> {
    match shape {
        Shape::Fixed(size) => in_place(args, fd, request, input, size, out_len),
        Shape::ElementAdd => {
            // An enumerated element points at its item names, so only the
            // types known to carry no pointer pass: BOOLEAN, INTEGER, BYTES,
            // IEC958 and INTEGER64.
            if !matches!(word_at(input, CTL_ELEM_ID_SIZE), Some(1 | 2 | 4 | 5 | 6)) {
                return Err(args.invalid(
                    "the element type must be BOOLEAN, INTEGER, BYTES, IEC958 or INTEGER64; ENUMERATED passes its names by pointer",
                ));
            }
            in_place(args, fd, request, input, CTL_ELEM_INFO_SIZE, out_len)
        }
        Shape::ElementValue => {
            if input.get(CTL_ELEM_ID_SIZE).is_some_and(|flags| flags & 1 != 0) {
                return Err(args.invalid("the obsolete indirect flag, which passes values by pointer, must be clear"));
            }
            in_place(args, fd, request, input, CTL_ELEM_VALUE_SIZE, out_len)
        }
        Shape::Tlv => {
            let size = input.len().max(out_len);
            let length = word_at(input, 4).ok_or_else(|| {
                args.invalid(format!("input starts with the {CTL_TLV_HEADER}-byte snd_ctl_tlv header"))
            })?;
            if size > CTL_TLV_HEADER + MAX_PAYLOAD {
                return Err(args.invalid(format!("input and out_len hold at most {MAX_PAYLOAD} bytes after the header")));
            }
            let room = size - CTL_TLV_HEADER;
            if usize::try_from(length).map_or(true, |length| length > room) {
                return Err(args.invalid(format!(
                    "the header's length {length} exceeds the {room} bytes that input or out_len leaves after it"
                )));
            }
            in_place(args, fd, request, input, size, out_len)
        }
        Shape::Immediate { takes_int, returns_int } => {
            let wanted = if takes_int { INT_SIZE } else { 0 };
            let output = if returns_int { INT_SIZE } else { 0 };
            if input.len() != wanted || out_len != output {
                return Err(args.invalid(format!(
                    "this request takes {wanted} input bytes and returns {output} bytes"
                )));
            }
            let value = word_at(input, 0).unwrap_or(0);
            if value > i32::MAX as u32 {
                return Err(args.invalid("this request's integer must be non-negative"));
            }
            // SAFETY: the kernel takes this request's argument as a number.
            let result = unsafe { libc::ioctl(fd, request as _, libc::c_ulong::from(value)) };
            if result < 0 {
                return Err(args.errno(std::io::Error::last_os_error()));
            }
            ok(Value::Bytes(if returns_int { result.to_ne_bytes().to_vec() } else { Vec::new() }))
        }
        Shape::Unsigned => {
            let (INT_SIZE, 0, Some(value)) = (input.len(), out_len, word_at(input, 0)) else {
                return Err(args.invalid("this request takes 4 input bytes and returns none"));
            };
            // SAFETY: the kernel takes this request's argument as a number.
            if unsafe { libc::ioctl(fd, request as _, libc::c_ulong::from(value)) } < 0 {
                return Err(args.errno(std::io::Error::last_os_error()));
            }
            ok(Value::Bytes(Vec::new()))
        }
        Shape::Counted { header, entry } => {
            in_place(args, fd, request, input, header + entry_count(args, input)? * entry, out_len)
        }
        Shape::Registers => {
            let registers = entry_count(args, input)?;
            let (handled, output) = exchange(args, fd, request, input, 8 + registers * 16, out_len)?;
            match usize::try_from(handled) {
                Ok(handled) if handled < registers => Err(args.invalid(format!("the kernel refuses register {handled} of the list"))),
                _ => ok(Value::Bytes(output)),
            }
        }
        Shape::NamedPayload => {
            if input.len() <= IFNAMSIZ || input.len() - IFNAMSIZ > MAX_PAYLOAD {
                return Err(args.invalid(format!(
                    "input is a {IFNAMSIZ}-byte interface name followed by 1 to {MAX_PAYLOAD} payload bytes"
                )));
            }
            let payload_len = input.len() - IFNAMSIZ;
            if out_len > payload_len {
                return Err(args.invalid("out_len must not exceed the payload"));
            }
            let mut payload_words = vec![0_u64; payload_len.div_ceil(8)];
            let payload = bytes_of(&mut payload_words);
            payload[..payload_len].copy_from_slice(&input[IFNAMSIZ..]);
            let mut request_words = vec![0_u64; IFREQ_SIZE.div_ceil(8)];
            let ifreq = bytes_of(&mut request_words);
            ifreq[..IFNAMSIZ].copy_from_slice(&input[..IFNAMSIZ]);
            let pointer = (payload.as_mut_ptr() as usize).to_ne_bytes();
            ifreq[IFNAMSIZ..IFNAMSIZ + pointer.len()].copy_from_slice(&pointer);
            // SAFETY: the data pointer addresses `payload`, which outlives the
            // call and is as long as the caller said the structure is.
            if unsafe { libc::ioctl(fd, request as _, ifreq.as_mut_ptr()) } < 0 {
                return Err(args.errno(std::io::Error::last_os_error()));
            }
            ok(Value::Bytes(payload[..out_len].to_vec()))
        }
    }
}

fn entry_count(args: &Args<'_>, input: &[u8]) -> Result<usize, RuntimeError> {
    word_at(input, 0)
        .and_then(|count| usize::try_from(count).ok())
        .filter(|count| *count <= MAX_ENTRIES)
        .ok_or_else(|| args.invalid(format!("input starts with an entry count of at most {MAX_ENTRIES}")))
}

fn in_place(
    args: &Args<'_>,
    fd: libc::c_int,
    request: i64,
    input: &[u8],
    size: usize,
    out_len: usize,
) -> Result<Value, RuntimeError> {
    exchange(args, fd, request, input, size, out_len).and_then(|(_, output)| ok(Value::Bytes(output)))
}

/// Issues a request on a zeroed structure of `size` bytes that starts with
/// `input`, and returns the result with the structure's first `out_len` bytes.
fn exchange(
    args: &Args<'_>,
    fd: libc::c_int,
    request: i64,
    input: &[u8],
    size: usize,
    out_len: usize,
) -> Result<(libc::c_int, Vec<u8>), RuntimeError> {
    if input.len() > size || out_len > size {
        return Err(args.invalid(format!(
            "this request's structure is {size} bytes; input and out_len must not exceed it"
        )));
    }
    // u64 elements keep the structure aligned for its widest member.
    let mut words = vec![0_u64; size.div_ceil(8)];
    let buffer = bytes_of(&mut words);
    buffer[..input.len()].copy_from_slice(input);
    // SAFETY: the buffer is at least the size the request reads and writes.
    let result = unsafe { libc::ioctl(fd, request as _, buffer.as_mut_ptr()) };
    if result < 0 {
        return Err(args.errno(std::io::Error::last_os_error()));
    }
    Ok((result, buffer[..out_len].to_vec()))
}

/// The native-endian C int at `offset`, when `input` holds all of it.
fn word_at(input: &[u8], offset: usize) -> Option<u32> {
    let bytes = input.get(offset..offset + INT_SIZE)?;
    Some(u32::from_ne_bytes(bytes.try_into().ok()?))
}

fn bytes_of(words: &mut [u64]) -> &mut [u8] {
    // SAFETY: u64 storage reinterpreted as the same number of bytes.
    unsafe { std::slice::from_raw_parts_mut(words.as_mut_ptr().cast(), std::mem::size_of_val(words)) }
}
