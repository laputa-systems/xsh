use xsh::native_lex::{
    At, Boundary, BoundaryReturn, CallSite, Exit, Flow, Native, R, Requirement, Runtime, RuntimeOp, Shape, V, byte_at, count_chars, error_value, failure, find,
    ord, parse_int, present, raise, raise_value, same, text_in, unwrap,
};

const FALLBACKS_122: &[Boundary] = &[
    Boundary { target: 122, arity: 1, returns: BoundaryReturn::Plain, effects: 0 },
];

const FALLBACKS_123: &[Boundary] = &[
    Boundary { target: 122, arity: 1, returns: BoundaryReturn::Plain, effects: 0 },
];

const BOUNDARIES_125: &[Boundary] = &[
    Boundary { target: 124, arity: 1, returns: BoundaryReturn::Plain, effects: 0 },
];

const BOUNDARIES_126: &[Boundary] = &[
    Boundary { target: 124, arity: 1, returns: BoundaryReturn::Plain, effects: 0 },
];

const BOUNDARIES_129: &[Boundary] = &[
    Boundary { target: 128, arity: 2, returns: BoundaryReturn::Result, effects: 0 },
];

const BOUNDARIES_130: &[Boundary] = &[
    Boundary { target: 128, arity: 2, returns: BoundaryReturn::Result, effects: 0 },
];

const BOUNDARIES_132: &[Boundary] = &[
    Boundary { target: 131, arity: 2, returns: BoundaryReturn::Result, effects: 0 },
];

const BOUNDARIES_134: &[Boundary] = &[
    Boundary { target: 133, arity: 2, returns: BoundaryReturn::Plain, effects: 0 },
];

const BOUNDARIES_137: &[Boundary] = &[
    Boundary { target: 136, arity: 2, returns: BoundaryReturn::Result, effects: 32 },
];

const BOUNDARIES_149: &[Boundary] = &[
    Boundary { target: 147, arity: 2, returns: BoundaryReturn::Result, effects: 33 },
    Boundary { target: 147, arity: 2, returns: BoundaryReturn::Result, effects: 33 },
    Boundary { target: 148, arity: 3, returns: BoundaryReturn::Result, effects: 33 },
];

const FALLBACKS_198: &[Boundary] = &[
    Boundary { target: 198, arity: 1, returns: BoundaryReturn::Plain, effects: 0 },
];

const BOUNDARIES_204: &[Boundary] = &[
    Boundary { target: 203, arity: 2, returns: BoundaryReturn::Plain, effects: 0 },
];

const FALLBACKS_205: &[Boundary] = &[
    Boundary { target: 198, arity: 1, returns: BoundaryReturn::Plain, effects: 0 },
];

const FALLBACKS_206: &[Boundary] = &[
    Boundary { target: 207, arity: 1, returns: BoundaryReturn::Plain, effects: 0 },
];

const FALLBACKS_207: &[Boundary] = &[
    Boundary { target: 206, arity: 1, returns: BoundaryReturn::Plain, effects: 0 },
];

const FALLBACKS_208: &[Boundary] = &[
    Boundary { target: 206, arity: 1, returns: BoundaryReturn::Plain, effects: 0 },
];

const FALLBACKS_209: &[Boundary] = &[
    Boundary { target: 198, arity: 1, returns: BoundaryReturn::Plain, effects: 0 },
];

const BOUNDARIES_234: &[Boundary] = &[
    Boundary { target: 233, arity: 2, returns: BoundaryReturn::Result, effects: 0 },
];

const BOUNDARIES_272: &[Boundary] = &[
    Boundary { target: 270, arity: 1, returns: BoundaryReturn::Result, effects: 33 },
    Boundary { target: 269, arity: 2, returns: BoundaryReturn::Result, effects: 33 },
    Boundary { target: 269, arity: 2, returns: BoundaryReturn::Result, effects: 33 },
];

const BOUNDARIES_273: &[Boundary] = &[
    Boundary { target: 271, arity: 2, returns: BoundaryReturn::Result, effects: 33 },
    Boundary { target: 271, arity: 2, returns: BoundaryReturn::Result, effects: 33 },
];

const BOUNDARIES_300: &[Boundary] = &[
    Boundary { target: 299, arity: 2, returns: BoundaryReturn::Plain, effects: 0 },
];

pub struct Image {
    shape0: Shape<5>,
    shape1: Shape<2>,
    shape2: Shape<5>,
    shape3: Shape<3>,
    shape4: Shape<2>,
    shape5: Shape<4>,
    shape6: Shape<2>,
    shape7: Shape<2>,
    shape8: Shape<5>,
    shape9: Shape<2>,
    shape10: Shape<2>,
    shape11: Shape<3>,
    shape12: Shape<2>,
    shape13: Shape<6>,
    shape14: Shape<3>,
    shape15: Shape<3>,
    shape16: Shape<3>,
    shape17: Shape<2>,
    shape18: Shape<4>,
    shape19: Shape<406>,
    shape20: Shape<1>,
    shape21: Shape<3>,
    shape22: Shape<2>,
    shape23: Shape<3>,
    shape24: Shape<3>,
    shape25: Shape<2>,
    shape26: Shape<2>,
    shape27: Shape<2>,
    shape28: Shape<2>,
    shape29: Shape<2>,
    shape30: Shape<2>,
    constants: Vec<V>,
    checks: Vec<Requirement>,
}

impl Image {
    pub fn new(rt: &Runtime<'_>) -> Result<Self, String> {
        let shape0 = rt.shape(["after", "before", "counts", "kept", "total"]);
        let shape1 = rt.shape(["first", "second"]);
        let shape2 = rt.shape(["name", "note", "seen", "size", "start"]);
        let shape3 = rt.shape(["at", "next", "text"]);
        let shape4 = rt.shape(["left", "right"]);
        let shape5 = rt.shape(["flag", "left", "right", "word"]);
        let shape6 = rt.shape(["first", "rows"]);
        let shape7 = rt.shape(["extra", "left"]);
        let shape8 = rt.shape(["byte", "equal", "left", "line", "right"]);
        let shape9 = rt.shape(["offset", "value"]);
        let shape10 = rt.shape(["at", "name"]);
        let shape11 = rt.shape(["items", "name", "start"]);
        let shape12 = rt.shape(["columns", "rows"]);
        let shape13 = rt.shape(["choice", "count", "flags", "items", "label", "note"]);
        let shape14 = rt.shape(["leaf", "name", "scores"]);
        let shape15 = rt.shape(["count", "items", "labels"]);
        let shape16 = rt.shape(["codes", "flags", "rows"]);
        let shape17 = rt.shape(["items", "label"]);
        let shape18 = rt.shape(["count", "empty", "flags", "text"]);
        let shape19 = rt.shape(["AF_INET", "AF_INET6", "AF_NETLINK", "AF_PACKET", "AF_UNIX", "AF_UNSPEC", "ARPHRD_ETHER", "ARPHRD_LOOPBACK", "ARPREQ_SIZE", "ATF_COM", "ATF_PERM", "ATF_PUBL", "CTRL_ATTR_FAMILY_ID", "CTRL_ATTR_FAMILY_NAME", "CTRL_ATTR_HDRSIZE", "CTRL_ATTR_MAXATTR", "CTRL_ATTR_MCAST_GROUPS", "CTRL_ATTR_VERSION", "CTRL_CMD_GETFAMILY", "DRM_IOCTL_DROP_MASTER", "DRM_IOCTL_SET_MASTER", "ETHTOOL_GCOALESCE", "ETHTOOL_GDRVINFO", "ETHTOOL_GLINK", "ETHTOOL_GLINKSETTINGS", "ETHTOOL_GMSGLVL", "ETHTOOL_GPAUSEPARAM", "ETHTOOL_GPERMADDR", "ETHTOOL_GRINGPARAM", "ETHTOOL_GSET", "ETHTOOL_GSSET_INFO", "ETHTOOL_GSTATS", "ETHTOOL_GSTRINGS", "ETHTOOL_GWOL", "ETHTOOL_SSET", "ETH_P_ALL", "ETH_P_ARP", "ETH_P_IP", "EVIOCREVOKE", "GENL_ID_CTRL", "ICMPV6_FILTER", "ICMP_FILTER", "IFA_ADDRESS", "IFA_BROADCAST", "IFA_CACHEINFO", "IFA_FLAGS", "IFA_LABEL", "IFA_LOCAL", "IFF_ALLMULTI", "IFF_BROADCAST", "IFF_DEBUG", "IFF_DORMANT", "IFF_LOOPBACK", "IFF_LOWER_UP", "IFF_MASTER", "IFF_MULTICAST", "IFF_NOARP", "IFF_NOTRAILERS", "IFF_POINTOPOINT", "IFF_PROMISC", "IFF_RUNNING", "IFF_SLAVE", "IFF_UP", "IFNAMSIZ", "IFREQ_SIZE", "INET_DIAG_CONG", "INET_DIAG_INFO", "INET_DIAG_PROTOCOL", "INET_DIAG_SHUTDOWN", "INET_DIAG_SKMEMINFO", "INET_DIAG_TCLASS", "INET_DIAG_TOS", "IPPROTO_ICMP", "IPPROTO_ICMPV6", "IPPROTO_IP", "IPPROTO_IPV6", "IPPROTO_RAW", "IPPROTO_TCP", "IPPROTO_UDP", "IPV6_CHECKSUM", "IPV6_DONTFRAG", "IPV6_HOPLIMIT", "IPV6_JOIN_GROUP", "IPV6_LEAVE_GROUP", "IPV6_MTU", "IPV6_MTU_DISCOVER", "IPV6_MULTICAST_HOPS", "IPV6_MULTICAST_IF", "IPV6_MULTICAST_LOOP", "IPV6_PKTINFO", "IPV6_PMTUDISC_DO", "IPV6_PMTUDISC_DONT", "IPV6_PMTUDISC_PROBE", "IPV6_RECVERR", "IPV6_RECVHOPLIMIT", "IPV6_RECVPKTINFO", "IPV6_RECVTCLASS", "IPV6_TCLASS", "IPV6_UNICAST_HOPS", "IPV6_V6ONLY", "IP_ADD_MEMBERSHIP", "IP_BIND_ADDRESS_NO_PORT", "IP_DROP_MEMBERSHIP", "IP_FREEBIND", "IP_HDRINCL", "IP_MTU", "IP_MTU_DISCOVER", "IP_MULTICAST_IF", "IP_MULTICAST_LOOP", "IP_MULTICAST_TTL", "IP_OPTIONS", "IP_PKTINFO", "IP_PMTUDISC_DO", "IP_PMTUDISC_DONT", "IP_PMTUDISC_PROBE", "IP_PMTUDISC_WANT", "IP_RECVERR", "IP_RECVORIGDSTADDR", "IP_RECVTOS", "IP_RECVTTL", "IP_TOS", "IP_TRANSPARENT", "IP_TTL", "KDGETMODE", "KDGKBMODE", "KDSETMODE", "KDSKBMODE", "KVM_CHECK_EXTENSION", "KVM_CREATE_IRQCHIP", "KVM_CREATE_PIT2", "KVM_CREATE_VCPU", "KVM_CREATE_VM", "KVM_GET_API_VERSION", "KVM_GET_CLOCK", "KVM_GET_CPUID2", "KVM_GET_DEBUGREGS", "KVM_GET_FPU", "KVM_GET_IRQCHIP", "KVM_GET_LAPIC", "KVM_GET_MP_STATE", "KVM_GET_MSRS", "KVM_GET_MSR_INDEX_LIST", "KVM_GET_PIT2", "KVM_GET_REGS", "KVM_GET_SREGS", "KVM_GET_SUPPORTED_CPUID", "KVM_GET_TSC_KHZ", "KVM_GET_VCPU_EVENTS", "KVM_GET_VCPU_MMAP_SIZE", "KVM_GET_XCRS", "KVM_GET_XSAVE", "KVM_IOEVENTFD", "KVM_IRQFD", "KVM_IRQ_LINE", "KVM_KVMCLOCK_CTRL", "KVM_NMI", "KVM_SET_CLOCK", "KVM_SET_CPUID2", "KVM_SET_DEBUGREGS", "KVM_SET_FPU", "KVM_SET_GSI_ROUTING", "KVM_SET_IDENTITY_MAP_ADDR", "KVM_SET_IRQCHIP", "KVM_SET_LAPIC", "KVM_SET_MP_STATE", "KVM_SET_MSRS", "KVM_SET_PIT2", "KVM_SET_REGS", "KVM_SET_SREGS", "KVM_SET_TSC_KHZ", "KVM_SET_TSS_ADDR", "KVM_SET_VCPU_EVENTS", "KVM_SET_XCRS", "KVM_SET_XSAVE", "KVM_SIGNAL_MSI", "MSG_CTRUNC", "MSG_DONTROUTE", "MSG_DONTWAIT", "MSG_EOR", "MSG_ERRQUEUE", "MSG_NOSIGNAL", "MSG_OOB", "MSG_PEEK", "MSG_TRUNC", "MSG_WAITALL", "NETLINK_AUDIT", "NETLINK_CONNECTOR", "NETLINK_FIB_LOOKUP", "NETLINK_FIREWALL", "NETLINK_GENERIC", "NETLINK_KOBJECT_UEVENT", "NETLINK_NETFILTER", "NETLINK_ROUTE", "NETLINK_SELINUX", "NETLINK_SOCK_DIAG", "NETLINK_USERSOCK", "NETLINK_XFRM", "NLMSG_DONE", "NLMSG_ERROR", "NLMSG_NOOP", "NLMSG_OVERRUN", "NLM_F_ACK", "NLM_F_APPEND", "NLM_F_ATOMIC", "NLM_F_CREATE", "NLM_F_DUMP", "NLM_F_DUMP_FILTERED", "NLM_F_DUMP_INTR", "NLM_F_ECHO", "NLM_F_EXCL", "NLM_F_MATCH", "NLM_F_MULTI", "NLM_F_REPLACE", "NLM_F_REQUEST", "NLM_F_ROOT", "PACKET_BROADCAST", "PACKET_HOST", "PACKET_MULTICAST", "PACKET_OTHERHOST", "PACKET_OUTGOING", "RTA_DST", "RTA_GATEWAY", "RTA_OIF", "RTA_PREFSRC", "RTA_PRIORITY", "RTA_TABLE", "RTMGRP_IPV4_IFADDR", "RTMGRP_IPV4_ROUTE", "RTMGRP_IPV6_IFADDR", "RTMGRP_IPV6_ROUTE", "RTMGRP_LINK", "RTM_DELADDR", "RTM_DELLINK", "RTM_DELNEIGH", "RTM_DELROUTE", "RTM_DELRULE", "RTM_GETADDR", "RTM_GETLINK", "RTM_GETNEIGH", "RTM_GETROUTE", "RTM_GETRULE", "RTM_NEWADDR", "RTM_NEWLINK", "RTM_NEWNEIGH", "RTM_NEWROUTE", "RTM_NEWRULE", "RTN_BROADCAST", "RTN_LOCAL", "RTN_UNICAST", "RTPROT_BOOT", "RTPROT_DHCP", "RTPROT_KERNEL", "RTPROT_STATIC", "RTPROT_UNSPEC", "RT_SCOPE_HOST", "RT_SCOPE_LINK", "RT_SCOPE_NOWHERE", "RT_SCOPE_SITE", "RT_SCOPE_UNIVERSE", "RT_TABLE_MAIN", "SCM_CREDENTIALS", "SCM_RIGHTS", "SHUT_RD", "SHUT_RDWR", "SHUT_WR", "SIOCDARP", "SIOCETHTOOL", "SIOCGARP", "SIOCGIFADDR", "SIOCGIFBRDADDR", "SIOCGIFDSTADDR", "SIOCGIFFLAGS", "SIOCGIFHWADDR", "SIOCGIFINDEX", "SIOCGIFMAP", "SIOCGIFMETRIC", "SIOCGIFMTU", "SIOCGIFNAME", "SIOCGIFNETMASK", "SIOCGIFTXQLEN", "SIOCGIWNAME", "SIOCGMIIPHY", "SIOCGMIIREG", "SIOCINQ", "SIOCOUTQ", "SIOCSARP", "SIOCSIFADDR", "SIOCSIFBRDADDR", "SIOCSIFDSTADDR", "SIOCSIFFLAGS", "SIOCSIFHWADDR", "SIOCSIFMETRIC", "SIOCSIFMTU", "SIOCSIFNAME", "SIOCSIFNETMASK", "SIOCSIFTXQLEN", "SNDRV_CTL_IOCTL_CARD_INFO", "SNDRV_CTL_IOCTL_ELEM_ADD", "SNDRV_CTL_IOCTL_ELEM_INFO", "SNDRV_CTL_IOCTL_ELEM_READ", "SNDRV_CTL_IOCTL_ELEM_REMOVE", "SNDRV_CTL_IOCTL_ELEM_WRITE", "SNDRV_CTL_IOCTL_PCM_PREFER_SUBDEVICE", "SNDRV_CTL_IOCTL_SUBSCRIBE_EVENTS", "SNDRV_CTL_IOCTL_TLV_READ", "SNDRV_CTL_IOCTL_TLV_WRITE", "SNDRV_PCM_IOCTL_DELAY", "SNDRV_PCM_IOCTL_DRAIN", "SNDRV_PCM_IOCTL_DROP", "SNDRV_PCM_IOCTL_HW_PARAMS", "SNDRV_PCM_IOCTL_HW_REFINE", "SNDRV_PCM_IOCTL_PREPARE", "SNDRV_PCM_IOCTL_START", "SNDRV_PCM_IOCTL_STATUS", "SNDRV_PCM_IOCTL_SW_PARAMS", "SOCK_CLOEXEC", "SOCK_DESTROY", "SOCK_DGRAM", "SOCK_DIAG_BY_FAMILY", "SOCK_NONBLOCK", "SOCK_RAW", "SOCK_SEQPACKET", "SOCK_STREAM", "SOL_ICMPV6", "SOL_IP", "SOL_IPV6", "SOL_NETLINK", "SOL_PACKET", "SOL_RAW", "SOL_SOCKET", "SOL_TCP", "SOL_UDP", "SO_ACCEPTCONN", "SO_ATTACH_FILTER", "SO_BINDTODEVICE", "SO_BINDTOIFINDEX", "SO_BROADCAST", "SO_BUSY_POLL", "SO_DEBUG", "SO_DETACH_FILTER", "SO_DOMAIN", "SO_DONTROUTE", "SO_EE_ORIGIN_ICMP", "SO_EE_ORIGIN_ICMP6", "SO_EE_ORIGIN_LOCAL", "SO_EE_ORIGIN_NONE", "SO_ERROR", "SO_KEEPALIVE", "SO_LINGER", "SO_MARK", "SO_MEMINFO", "SO_OOBINLINE", "SO_PASSCRED", "SO_PEERCRED", "SO_PRIORITY", "SO_PROTOCOL", "SO_RCVBUF", "SO_RCVBUFFORCE", "SO_RCVLOWAT", "SO_RCVTIMEO", "SO_REUSEADDR", "SO_REUSEPORT", "SO_RXQ_OVFL", "SO_SNDBUF", "SO_SNDBUFFORCE", "SO_SNDLOWAT", "SO_SNDTIMEO", "SO_TIMESTAMP", "SO_TIMESTAMPNS", "SO_TYPE", "TCP_CLOSE", "TCP_CLOSE_WAIT", "TCP_CLOSING", "TCP_CONGESTION", "TCP_CORK", "TCP_DEFER_ACCEPT", "TCP_ESTABLISHED", "TCP_FASTOPEN", "TCP_FIN_WAIT1", "TCP_FIN_WAIT2", "TCP_INFO", "TCP_KEEPCNT", "TCP_KEEPIDLE", "TCP_KEEPINTVL", "TCP_LAST_ACK", "TCP_LINGER2", "TCP_LISTEN", "TCP_MAXSEG", "TCP_NODELAY", "TCP_NOTSENT_LOWAT", "TCP_QUICKACK", "TCP_SYNCNT", "TCP_SYN_RECV", "TCP_SYN_SENT", "TCP_TIME_WAIT", "TCP_USER_TIMEOUT", "TCP_WINDOW_CLAMP", "TUNSETIFF", "TUNSETOFFLOAD", "TUNSETVNETHDRSZ", "VT_ACTIVATE", "VT_GETMODE", "VT_GETSTATE", "VT_RELDISP", "VT_SETMODE", "VT_WAITACTIVE"]);
        let shape20 = rt.shape(["count"]);
        let shape21 = rt.shape(["name", "nested", "start"]);
        let shape22 = rt.shape(["name", "weight"]);
        let shape23 = rt.shape(["bias", "name", "weight"]);
        let shape24 = rt.shape(["a", "extra", "z"]);
        let shape25 = rt.shape(["a", "left"]);
        let shape26 = rt.shape(["a", "right"]);
        let shape27 = rt.shape(["a", "hidden"]);
        let shape28 = rt.shape(["events", "fd"]);
        let shape29 = rt.shape(["missing", "present"]);
        let shape30 = rt.shape(["label", "value"]);
        let mut constants = Vec::with_capacity(229);
        constants.push(V::str("low"));
        constants.push(V::str("none"));
        constants.push(rt.prepared(25, 408)?);
        constants.push(rt.prepared(25, 415)?);
        constants.push(V::int(3_i64));
        constants.push(rt.prepared(25, 405)?);
        constants.push(V::str("moved"));
        constants.push(V::str("empty"));
        constants.push(V::str("short"));
        constants.push(V::str("long"));
        constants.push(rt.prepared(28, 449)?);
        constants.push(V::str("same"));
        constants.push(V::str("other"));
        constants.push(rt.prepared(28, 466)?);
        constants.push(rt.prepared(28, 469)?);
        constants.push(rt.prepared(29, 500)?);
        constants.push(rt.prepared(31, 565)?);
        constants.push(rt.prepared(35, 719)?);
        constants.push(rt.prepared(35, 727)?);
        constants.push(rt.prepared(37, 765)?);
        constants.push(V::str("zero"));
        constants.push(V::str("not JSON"));
        constants.push(V::str("not a text"));
        constants.push(V::str("+"));
        constants.push(V::str(""));
        constants.push(rt.prepared(46, 1036)?);
        constants.push(rt.prepared(46, 1043)?);
        constants.push(rt.prepared(46, 1050)?);
        constants.push(V::str("long list item"));
        constants.push(rt.prepared(59, 1261)?);
        constants.push(V::list(vec![V::int(1_i64), V::int(2_i64), V::int(3_i64), V::int(4_i64), V::int(5_i64), V::int(6_i64)]));
        constants.push(V::int(2_i64));
        constants.push(V::str("default"));
        constants.push(V::str("\"text\""));
        constants.push(rt.prepared(62, 1345)?);
        constants.push(V::bytes(&[97, 98, 99, 100, 101, 102, 103, 104, 105, 106, 107, 108, 109, 110, 111, 112, 113, 114, 115, 116, 117, 118, 119, 120, 121, 122, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57]));
        constants.push(V::str("little"));
        constants.push(V::str("big"));
        constants.push(V::bytes(&[110, 111, 110, 101]));
        constants.push(V::bytes(&[102, 97, 108, 108, 98, 97, 99, 107]));
        constants.push(V::str("middle"));
        constants.push(V::bytes(&[111, 100, 100]));
        constants.push(V::list(vec![V::int(5_i64), V::int(6_i64), V::int(7_i64)]));
        constants.push(V::bytes(&[45]));
        constants.push(V::bytes(&[90, 90]));
        constants.push(V::bytes(&[109, 105, 115, 115]));
        constants.push(V::bytes(&[122]));
        constants.push(V::bytes(&[105]));
        constants.push(V::bytes(&[106]));
        constants.push(V::empty_list());
        constants.push(V::str("x"));
        constants.push(rt.prepared(79, 2097)?);
        constants.push(rt.prepared(80, 2151)?);
        constants.push(rt.prepared(80, 2164)?);
        constants.push(rt.prepared(82, 2197)?);
        constants.push(rt.prepared(82, 2232)?);
        constants.push(rt.prepared(83, 2243)?);
        constants.push(rt.prepared(84, 2276)?);
        constants.push(V::str("zz"));
        constants.push(V::bytes(&[99, 100]));
        constants.push(V::bytes(&[97, 98]));
        constants.push(V::list(vec![V::int(10_i64), V::int(20_i64), V::int(30_i64)]));
        constants.push(V::bytes(&[97, 98, 99, 100, 101, 102]));
        constants.push(rt.prepared(88, 2328)?);
        constants.push(rt.prepared(88, 2339)?);
        constants.push(V::list(vec![V::int(1_i64), V::int(2_i64), V::int(3_i64)]));
        constants.push(V::list(vec![V::int(1_i64), V::int(2_i64), V::int(3_i64), V::int(4_i64), V::int(5_i64), V::int(6_i64), V::int(7_i64), V::int(8_i64), V::int(9_i64), V::int(10_i64), V::int(11_i64), V::int(12_i64), V::int(13_i64), V::int(14_i64), V::int(15_i64), V::int(16_i64), V::int(17_i64), V::int(18_i64), V::int(19_i64), V::int(20_i64), V::int(21_i64), V::int(22_i64), V::int(23_i64), V::int(24_i64), V::int(25_i64), V::int(26_i64), V::int(27_i64), V::int(28_i64), V::int(29_i64)]));
        constants.push(V::bytes(&[88, 89]));
        constants.push(V::bytes(&[]));
        constants.push(V::str("missing"));
        constants.push(V::str("fixed"));
        constants.push(V::list(vec![V::int(0_i64), V::int(1_i64), V::int(2_i64), V::int(3_i64)]));
        constants.push(V::list(vec![V::empty_list(), V::list(vec![V::int(1_i64)])]));
        constants.push(V::list(vec![V::int(4_i64), V::int(5_i64)]));
        constants.push(rt.prepared(93, 2809)?);
        constants.push(V::bytes(&[97, 98, 99]));
        constants.push(V::bytes(&[97, 98, 100]));
        constants.push(V::bytes(&[0]));
        constants.push(V::list(vec![shape9.record([V::int(1_i64), V::int(10_i64)]), shape9.record([V::int(5_i64), V::int(50_i64)])]));
        constants.push(V::list(vec![shape9.record([V::int(2_i64), V::int(20_i64)])]));
        constants.push(V::str("b"));
        constants.push(V::str("a"));
        constants.push(V::str("c"));
        constants.push(V::list(vec![V::int(3_i64), V::int(1_i64), V::int(2_i64)]));
        constants.push(V::list(vec![V::int(2_i64), V::int(0_i64), V::int(1_i64)]));
        constants.push(V::list(vec![V::int(3_i64), V::int(1_i64), V::int(2_i64), V::int(1_i64)]));
        constants.push(V::str("negative"));
        constants.push(V::str("five"));
        constants.push(V::str("p"));
        constants.push(V::str("m"));
        constants.push(V::list(vec![V::int(7_i64)]));
        constants.push(V::list(vec![V::int(3_i64), V::int(4_i64)]));
        constants.push(V::list(vec![V::list(vec![V::bool(false), V::bool(false)]), V::list(vec![V::bool(false), V::bool(true)])]));
        constants.push(V::str("bool"));
        constants.push(V::str("char"));
        constants.push(V::str("i64"));
        constants.push(V::str("stuck"));
        constants.push(V::list(vec![V::str("c")]));
        constants.push(V::list(vec![V::int(99_i64)]));
        constants.push(rt.prepared(111, 3700)?);
        constants.push(rt.prepared(111, 3703)?);
        constants.push(rt.prepared(111, 3715)?);
        constants.push(V::str("diff"));
        constants.push(rt.prepared(111, 3725)?);
        constants.push(V::bytes(&[120]));
        constants.push(V::bytes(&[97, 98, 99, 100]));
        constants.push(V::list(vec![V::str("ab"), V::str("cd")]));
        constants.push(V::list(vec![V::int(5_i64), V::int(6_i64), V::int(7_i64), V::int(8_i64)]));
        constants.push(rt.prepared(120, 4105)?);
        constants.push(rt.prepared(120, 4117)?);
        constants.push(rt.prepared(120, 4127)?);
        constants.push(rt.prepared(120, 4133)?);
        constants.push(V::bytes(&[100, 101, 102]));
        constants.push(V::bytes(&[122, 122]));
        constants.push(rt.prepared(121, 4290)?);
        constants.push(rt.prepared(121, 4299)?);
        constants.push(rt.prepared(121, 4339)?);
        constants.push(V::str("kept"));
        constants.push(V::str("later"));
        constants.push(V::str("deferred"));
        constants.push(V::str("CREATE TABLE t (id INTEGER PRIMARY KEY, name TEXT)"));
        constants.push(V::str("INSERT INTO t (name) VALUES (?)"));
        constants.push(V::str("INSERT INTO t (id, name) VALUES (1, ?)"));
        constants.push(V::str("UPDATE t SET name = ? WHERE id = 1"));
        constants.push(V::str("DELETE FROM t WHERE id = 1"));
        constants.push(V::str("CREATE TABLE t (name TEXT, n INTEGER)"));
        constants.push(V::str("INSERT INTO t (name, n) VALUES (?, ?)"));
        constants.push(V::str("INSERT INTO t (name, n) VALUES (NULL, ?)"));
        constants.push(V::str("SELECT name, n FROM t ORDER BY rowid"));
        constants.push(V::str("SELECT name, n FROM t WHERE 0"));
        constants.push(V::str("CREATE TABLE t (id INTEGER PRIMARY KEY, label TEXT, count INTEGER)"));
        constants.push(rt.prepared(141, 4809)?);
        constants.push(V::str("INSERT INTO t (label, count) VALUES (?, ?)"));
        constants.push(V::str("CREATE TABLE t (label TEXT, x INTEGER)"));
        constants.push(V::str("INSERT INTO t (label, x) VALUES (?, ?)"));
        constants.push(V::str("CREATE TABLE t (x INTEGER)"));
        constants.push(rt.prepared(144, 5005)?);
        constants.push(V::str("INSERT INTO t (x) VALUES (?)"));
        constants.push(V::str("CREATE TABLE t (name TEXT)"));
        constants.push(V::list(vec![V::str("alias")]));
        constants.push(V::list(vec![V::str("direct")]));
        constants.push(shape13.record([rt.prepared(151, 5309)?, V::int(3_i64), V::empty_map(), V::empty_list(), V::str("f"), V::null()]));
        constants.push(V::empty_map());
        constants.push(V::null());
        constants.push(rt.prepared(151, 5318)?);
        constants.push(V::int(1_i64));
        constants.push(rt.prepared(151, 5309)?);
        constants.push(V::str("f"));
        constants.push(rt.prepared(152, 5370)?);
        constants.push(rt.prepared(152, 5381)?);
        constants.push(V::str("z"));
        constants.push(rt.prepared(152, 5389)?);
        constants.push(rt.prepared(154, 5467)?);
        constants.push(rt.prepared(154, 5473)?);
        constants.push(rt.prepared(154, 5478)?);
        constants.push(rt.prepared(154, 5486)?);
        constants.push(rt.prepared(157, 5556)?);
        constants.push(rt.prepared(157, 5570)?);
        constants.push(V::str("!"));
        constants.push(V::list(vec![V::empty_map(), V::empty_map()]));
        constants.push(rt.prepared(161, 5763)?);
        constants.push(rt.prepared(161, 5765)?);
        constants.push(rt.prepared(162, 5794)?);
        constants.push(V::bytes(&[97, 98, 222, 192]));
        constants.push(V::bytes(&[222]));
        constants.push(V::bytes(&[97, 98, 222]));
        constants.push(V::bytes(&[222, 192]));
        constants.push(V::bytes(&[97]));
        constants.push(V::bytes(&[98]));
        constants.push(V::bytes(&[192]));
        constants.push(V::str("changed"));
        constants.push(V::bytes(&[90]));
        constants.push(V::bytes(&[81]));
        constants.push(V::str("end"));
        constants.push(V::list(vec![V::int(1_i64), V::int(2_i64), V::int(3_i64), V::int(4_i64), V::int(5_i64), V::int(6_i64), V::int(7_i64), V::int(8_i64), V::int(9_i64), V::int(10_i64), V::int(11_i64), V::int(12_i64), V::int(13_i64), V::int(14_i64), V::int(15_i64), V::int(16_i64), V::int(17_i64), V::int(18_i64), V::int(19_i64), V::int(20_i64)]));
        constants.push(V::path(&[47, 118, 97, 114, 47, 114, 117, 110]));
        constants.push(V::path(&[108, 111, 103, 115]));
        constants.push(V::str("boom"));
        constants.push(V::str("body"));
        constants.push(V::bytes(&[48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 97, 98, 99, 100, 101, 102, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 97, 98, 99, 100, 101, 102]));
        constants.push(V::bytes(&[33]));
        constants.push(V::bytes(&[115, 104, 111, 114, 116]));
        constants.push(V::list(vec![V::int(11_i64), V::int(11_i64), V::int(11_i64), V::int(11_i64), V::int(11_i64), V::int(11_i64), V::int(11_i64), V::int(11_i64), V::int(11_i64), V::int(11_i64), V::int(11_i64), V::int(11_i64), V::int(11_i64), V::int(11_i64), V::int(11_i64), V::int(11_i64), V::int(11_i64), V::int(11_i64), V::int(11_i64), V::int(11_i64)]));
        constants.push(V::list(vec![V::int(176_i64), V::int(52_i64), V::int(76_i64), V::int(97_i64), V::int(216_i64), V::int(219_i64), V::int(56_i64), V::int(83_i64), V::int(92_i64), V::int(168_i64), V::int(175_i64), V::int(206_i64), V::int(175_i64), V::int(11_i64), V::int(241_i64), V::int(43_i64), V::int(136_i64), V::int(29_i64), V::int(194_i64), V::int(0_i64), V::int(201_i64), V::int(131_i64), V::int(61_i64), V::int(167_i64), V::int(38_i64), V::int(233_i64), V::int(55_i64), V::int(108_i64), V::int(46_i64), V::int(50_i64), V::int(207_i64), V::int(247_i64)]));
        constants.push(V::bytes(&[72, 105, 32, 84, 104, 101, 114, 101]));
        constants.push(V::bytes(&[72, 105, 32, 84, 104, 101, 114, 101, 33]));
        constants.push(V::list(vec![V::str("text"), V::str("count")]));
        constants.push(V::list(vec![V::int(97_i64), V::int(0_i64), V::int(98_i64)]));
        constants.push(V::str("dir"));
        constants.push(rt.prepared(210, 7325)?);
        constants.push(V::list(vec![V::int(7_i64), V::int(8_i64)]));
        constants.push(rt.prepared(215, 7438)?);
        constants.push(rt.prepared(215, 7444)?);
        constants.push(rt.prepared(215, 7447)?);
        constants.push(V::list(vec![rt.prepared(215, 7453)?, rt.prepared(215, 7454)?]));
        constants.push(V::float(f64::from_bits(0x3ff8000000000000_u64)));
        constants.push(V::float(f64::from_bits(0x3fd0000000000000_u64)));
        constants.push(V::float(f64::from_bits(0x4000000000000000_u64)));
        constants.push(V::float(f64::from_bits(0x4008000000000000_u64)));
        constants.push(V::float(f64::from_bits(0x3fe0000000000000_u64)));
        constants.push(V::str("binary64"));
        constants.push(V::float(f64::from_bits(0x3ff0000000000000_u64)));
        constants.push(V::str("g"));
        constants.push(V::float(f64::from_bits(0xbff0000000000000_u64)));
        constants.push(V::float(f64::from_bits(0x3ff4000000000000_u64)));
        constants.push(V::bytes(&[102, 97, 105, 108]));
        constants.push(V::float(f64::from_bits(0x4004000000000000_u64)));
        constants.push(V::str("new"));
        constants.push(V::list(vec![V::int(1_i64), V::int(2_i64)]));
        constants.push(rt.prepared(255, 10993)?);
        constants.push(V::list(vec![V::str("readable")]));
        constants.push(rt.prepared(255, 11032)?);
        constants.push(rt.prepared(255, 11037)?);
        constants.push(rt.prepared(255, 11042)?);
        constants.push(V::list(vec![V::str("a"), V::str("b")]));
        constants.push(V::str("."));
        constants.push(V::str("|"));
        constants.push(V::list(vec![V::int(0_i64)]));
        constants.push(V::list(vec![V::int(10_i64), V::int(20_i64)]));
        constants.push(V::str("ab"));
        constants.push(V::list(vec![V::str("xy"), V::str("z")]));
        constants.push(V::list(vec![V::bool(true)]));
        constants.push(V::list(vec![V::bool(false)]));
        constants.push(V::list(vec![V::list(vec![V::int(7_i64)]), V::list(vec![V::int(8_i64)])]));
        constants.push(V::str("shared"));
        constants.push(rt.prepared(301, 12507)?);
        constants.push(rt.prepared(301, 12513)?);
        constants.push(rt.prepared(301, 12516)?);
        constants.push(rt.prepared(302, 12535)?);
        let mut checks = Vec::with_capacity(7);
        checks.push(rt.requirement(40, 831)?);
        checks.push(rt.requirement(41, 852)?);
        checks.push(rt.requirement(62, 1336)?);
        checks.push(rt.requirement(140, 4733)?);
        checks.push(rt.requirement(140, 4739)?);
        checks.push(rt.requirement(272, 11278)?);
        checks.push(rt.requirement(273, 11377)?);
        Ok(Self {
            shape0,
            shape1,
            shape2,
            shape3,
            shape4,
            shape5,
            shape6,
            shape7,
            shape8,
            shape9,
            shape10,
            shape11,
            shape12,
            shape13,
            shape14,
            shape15,
            shape16,
            shape17,
            shape18,
            shape19,
            shape20,
            shape21,
            shape22,
            shape23,
            shape24,
            shape25,
            shape26,
            shape27,
            shape28,
            shape29,
            shape30,
            constants,
            checks,
        })
    }
}

fn xsh_0_case_copies(rt: &mut Runtime<'_>, image: &Image, call_site: CallSite, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(0);
let mut s3 = rt.split(s1, "");
let mut s4 = V::empty_list();
let mut s5 = (0_i64);
while (s5 < s3.borrow().list_count()) { rt.poll_while(call_site, At(0, 982, 1043))?; { let item = V::int(s5); rt.list_push(&mut s4, item); }
s5 = { let value = (1_i64); rt.add(s5, value, At(0, 1030, 1041))? };
 }
if (s0 == (1_i64)) { { let key = rt.add(s5, (1_i64), At(0, 1064, 1074))?; let value = V::int(rt.add((9223372036854775807_i64), s5, At(0, 1078, 1106))?); rt.list_store(&mut s4, key, value, At(0, 1058, 1106))?; }
 }
if (s0 == (2_i64)) { { let key = rt.add((9223372036854775807_i64), s5, At(0, 1129, 1157))?; let value = V::int(rt.list_int_at(s4.borrow(), rt.add(s5, (1_i64), At(0, 1167, 1177))?, At(0, 1161, 1178))?); rt.list_store(&mut s4, key, value, At(0, 1123, 1178))?; }
 }
if (s0 == (3_i64)) { s5 = rt.sub(rt.list_int_at(s4.borrow(), rt.add(s5, (1_i64), At(0, 1210, 1220))?, At(0, 1204, 1221))?, rt.list_int_at(s4.borrow(), rt.add(s5, (2_i64), At(0, 1230, 1240))?, At(0, 1224, 1241))?, At(0, 1204, 1241))?;
 }
let mut s6 = s4.clone();
{ let key = (0_i64); let value = V::int((100_i64)); rt.list_store(&mut s4, key, value, At(0, 1267, 1282))?; }
{ let item = V::int((200_i64)); rt.list_push(&mut s4, item); }
let mut s7 = V::empty_map();
{ let key = (1_i64); let value = V::int((1_i64)); rt.int_map_store(&mut s7, key, value); }
let mut s8 = s7.clone();
{ let key = (1_i64); let value = V::int((2_i64)); rt.int_map_store(&mut s7, key, value); }
{ let key = (2_i64); let value = V::int((3_i64)); rt.int_map_store(&mut s7, key, value); }
let mut s9 = (0_i64);
{ let list = s4.clone(); let mut position = 0; while let Some(value) = list.borrow().get_int(position) { rt.poll(At(0, 1418, 1470))?; position += 1; let mut s10 = value; { let key = (1_i64); let value = V::int(s10); rt.list_store(&mut s4, key, value, At(0, 1438, 1454))?; }
s9 = { let value = s10; rt.add(s9, value, At(0, 1455, 1468))? };
 } }
return Ok({ let f0 = s6; let f1 = s4; let f2 = s8; let f3 = s7; let f4 = V::int(s9); image.shape0.record([f1, f0, f3, f2, f4]) });
}

fn xsh_1_checked(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(1);
if (s0 < (2_i64)) { return Err::<i64, Exit>({ let s2 = image.constants[0].clone(); { let s3 = s0; raise("Case", "Case", "Failed", vec![("message", s2), ("code", V::int(s3))]) } });
 }
return Ok::<i64, Exit>(s0);
}

fn xsh_2_case_kept_result(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(2);
let len1 = (s1.len() as i64);
let mut s3 = { let result = { let a0 = s0; rt.enter_call(1); let result = xsh_1_checked(rt, image, a0); result.map_err(|exit| rt.left(exit, 1, At(0, 1818, 1828))) }.map(V::int); rt.settle(result)? };
let mut s4 = match { let a0 = len1; rt.enter_call(1); let result = xsh_1_checked(rt, image, a0); result.map_err(|exit| rt.left(exit, 1, At(0, 1843, 1867))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 1843, 1868))) };
if (s0 == (7_i64)) { return unwrap(s3).map(|value| value.borrow().int());
 }
return Ok::<i64, Exit>(s4);
}

fn xsh_3_case_result_items(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(3);
let len1 = (s1.len() as i64);
let mut s3 = V::empty_list();
{ let item = { let result = { let a0 = s0; rt.enter_call(1); let result = xsh_1_checked(rt, image, a0); result.map_err(|exit| rt.left(exit, 1, At(0, 1998, 2008))) }.map(V::int); rt.settle(result)? }; rt.list_push(&mut s3, item); }
{ let item = { let result = { let a0 = len1; rt.enter_call(1); let result = xsh_1_checked(rt, image, a0); result.map_err(|exit| rt.left(exit, 1, At(0, 2022, 2046))) }.map(V::int); rt.settle(result)? }; rt.list_push(&mut s3, item); }
return Ok::<i64, Exit>(rt.add(s3.borrow().list_count(), match unwrap(rt.list_at(s3.borrow(), (0_i64), At(0, 2068, 2076))?.to_owned()).map(|value| value.borrow().int()) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; (40_i64) } }, At(0, 2053, 2083))?);
}

fn xsh_4_case_result_choice(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(4);
let mut s3 = (if (s1 == "") { { { let result = { let a0 = s0; rt.enter_call(1); let result = xsh_1_checked(rt, image, a0); result.map_err(|exit| rt.left(exit, 1, At(0, 2179, 2189))) }.map(V::int); rt.settle(result)? } } } else { { { let result = { let a0 = (3_i64); rt.enter_call(1); let result = xsh_1_checked(rt, image, a0); result.map_err(|exit| rt.left(exit, 1, At(0, 2199, 2209))) }.map(V::int); rt.settle(result)? } } });
return Ok::<i64, Exit>(rt.add(match unwrap(s3).map(|value| value.borrow().int()) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; (100_i64) } }, (1_i64), At(0, 2217, 2236))?);
}

fn xsh_5_case_result_record(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(5);
let len1 = (s1.len() as i64);
return Ok({ let f0 = { let result = { let a0 = s0; rt.enter_call(1); let result = xsh_1_checked(rt, image, a0); result.map_err(|exit| rt.left(exit, 1, At(0, 2304, 2314))) }.map(V::int); rt.settle(result)? }; let f1 = V::int(len1); image.shape1.record([f0, f1]) });
}

fn xsh_6_case_unsigned_let(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(6);
let len1 = (s1.len() as i64);
let mut s3 = { let value = rt.sub(s0, (2_i64), At(0, 2414, 2419))?; rt.unsigned(value, "value", "UInt", At(0, 2397, 2420))? };
return Ok(rt.add(s3, len1, At(0, 2422, 2444))?);
}

fn xsh_7_case_unsigned_assign(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(7);
let len1 = (s1.len() as i64);
let mut s3 = { let value = len1; rt.unsigned(value, "value", "UInt", At(0, 2504, 2537))? };
s3 = { let value = s0; rt.unsigned(value, "assignment", "UInt", At(0, 2539, 2548))? };
s3 = { let value = { let value = (1_i64); rt.sub(s3, value, At(0, 2550, 2560))? }; rt.unsigned(value, "assignment", "UInt", At(0, 2550, 2560))? };
return Ok(s3);
}

fn xsh_8_case_parts(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(8);
return Ok(rt.add((rt.split(s1, "")).borrow().list_count(), rt.mul((rt.split(s1, ",")).borrow().list_count(), s0, At(0, 2639, 2664))?, At(0, 2616, 2664))?);
}

fn xsh_9_case_call_order(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(9);
let len1 = (s1.len() as i64);
return Ok::<i64, Exit>({ let left = match { let a0 = s0; rt.enter_call(1); let result = xsh_1_checked(rt, image, a0); result.map_err(|exit| rt.left(exit, 1, At(0, 2816, 2826))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 2816, 2827))) }; let right = match { let a0 = rt.sub(len1, (1_i64), At(0, 2838, 2857))?; rt.enter_call(1); let result = xsh_1_checked(rt, image, a0); result.map_err(|exit| rt.left(exit, 1, At(0, 2830, 2858))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 2830, 2859))) }; rt.add(left, right, At(0, 2816, 2859))? });
}

fn xsh_10_case_written_list(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(10);
let len1 = (s1.len() as i64);
let mut s3 = V::list(vec![V::int(s0), V::int((2_i64))]);
{ let list = s3.clone(); let mut position = 0; while let Some(value) = list.borrow().get_int(position) { rt.poll(At(0, 3014, 3097))?; position += 1; let mut s4 = value; { let item = V::int(rt.add(s4, len1, At(0, 3051, 3074))?); rt.list_push(&mut s3, item); }
{ let key = (0_i64); let value = V::int((9_i64)); rt.list_store(&mut s3, key, value, At(0, 3080, 3094))?; }
 } }
return Ok(s3);
}

fn xsh_11_case_kept_items(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(11);
let mut s3 = V::list(vec![rt.split(s1, ","), V::list(vec![V::str(s1)])]);
return Ok({ let mut items = Vec::new(); { let list = s3.borrow(); let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(0, 3213, 3228))?; position += 1; let mut s4 = value; { let list = s4; let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(0, 3229, 3244))?; position += 1; let mut s5 = value; if ((s5.text().len() as i64) != s0) { let item = s5.to_owned(); items.push(item); } } } } } V::list(items) });
}

fn xsh_12_case_guard(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(12);
let mut s3 = rt.split(s1, ",");
let mut s4 = match s3.borrow().get(s0) { Some(value) => value.to_owned(), None => { return Ok(image.constants[1].clone());
 unreachable!("a guard body that ends") } };
return Ok(s4);
}

fn xsh_13_case_find(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(13);
return Ok(match find(s1, "b") { None => { s0 }, Some(value) => { let s3 = value; { rt.mul({ let s4 = s3; s4 }, (2_i64), At(0, 3504, 3517))? } } });
}

fn xsh_14_case_edges(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(14);
let mut s3 = (if s1.starts_with("a") { { (1_i64) } } else { { (0_i64) } });
let mut s4 = (if s1.ends_with("b") { { (2_i64) } } else { { (0_i64) } });
return Ok(rt.add(rt.add(s3, s4, At(0, 3775, 3787))?, s0, At(0, 3775, 3791))?);
}

fn xsh_15_propagated(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(15);
return Ok::<i64, Exit>({ let left = match { let a0 = s0; rt.enter_call(1); let result = xsh_1_checked(rt, image, a0); result.map_err(|exit| rt.left(exit, 1, At(0, 3931, 3941))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3931, 3942))) }; let right = (1_i64); rt.add(left, right, At(0, 3931, 3946))? });
}

fn xsh_16_returned(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(16);
return { let a0 = rt.sub(s0, (1_i64), At(0, 4001, 4006))?; rt.enter_call(15); let result = xsh_15_propagated(rt, image, a0); result.map_err(|exit| rt.left(exit, 15, At(0, 3990, 4007))) };
}

fn xsh_17_held(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(17);
let mut s2 = { let result = { let a0 = s0; rt.enter_call(15); let result = xsh_15_propagated(rt, image, a0); result.map_err(|exit| rt.left(exit, 15, At(0, 4061, 4074))) }.map(V::int); rt.settle(result)? };
return unwrap(s2).map(|value| value.borrow().int());
}

fn xsh_18_stated(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<(), Exit> {
let _profile_frame = rt.profile_frame(18);
if (match { let a0 = s0; rt.enter_call(16); let result = xsh_16_returned(rt, image, a0); result.map_err(|exit| rt.left(exit, 16, At(0, 4140, 4151))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4140, 4152))) } < (0_i64)) { return Err::<(), Exit>(failure("negative"));
 }
return Ok(());
}

fn xsh_19_case_path_returned(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(19);
let len1 = (s1.len() as i64);
return Ok::<i64, Exit>({ let left = match { let a0 = s0; rt.enter_call(16); let result = xsh_16_returned(rt, image, a0); result.map_err(|exit| rt.left(exit, 16, At(0, 4225, 4236))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4225, 4237))) }; let right = match { let a0 = len1; rt.enter_call(16); let result = xsh_16_returned(rt, image, a0); result.map_err(|exit| rt.left(exit, 16, At(0, 4240, 4265))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4240, 4266))) }; rt.add(left, right, At(0, 4225, 4266))? });
}

fn xsh_20_case_path_kept(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(20);
let len1 = (s1.len() as i64);
return Ok::<i64, Exit>({ let left = match { let a0 = s0; rt.enter_call(17); let result = xsh_17_held(rt, image, a0); result.map_err(|exit| rt.left(exit, 17, At(0, 4332, 4339))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4332, 4340))) }; let right = match { let a0 = len1; rt.enter_call(17); let result = xsh_17_held(rt, image, a0); result.map_err(|exit| rt.left(exit, 17, At(0, 4343, 4364))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4343, 4365))) }; rt.add(left, right, At(0, 4332, 4365))? });
}

fn xsh_21_case_path_stated(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(21);
let len1 = (s1.len() as i64);
match { let a0 = s0; rt.enter_call(18); let result = xsh_18_stated(rt, image, a0); result.map_err(|exit| rt.left(exit, 18, At(0, 4438, 4447))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4438, 4448))) };
match { let a0 = len1; rt.enter_call(18); let result = xsh_18_stated(rt, image, a0); result.map_err(|exit| rt.left(exit, 18, At(0, 4450, 4473))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4450, 4474))) };
return Ok::<i64, Exit>(s0);
}

fn xsh_22_case_path_handled(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(22);
let len1 = (s1.len() as i64);
return Ok::<i64, Exit>({ let left = match { let a0 = s0; rt.enter_call(16); let result = xsh_16_returned(rt, image, a0); result.map_err(|exit| rt.left(exit, 16, At(0, 4633, 4644))) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; match { let a0 = s0; rt.enter_call(1); let result = xsh_1_checked(rt, image, a0); result.map_err(|exit| rt.left(exit, 1, At(0, 4648, 4658))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4648, 4659))) } } }; let right = len1; rt.add(left, right, At(0, 4632, 4678))? });
}

fn xsh_23_case_path_unpropagated(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(23);
if (s1 == "") { return { let a0 = s0; rt.enter_call(1); let result = xsh_1_checked(rt, image, a0); result.map_err(|exit| rt.left(exit, 1, At(0, 4756, 4766))) };
 }
return { let a0 = s0; rt.enter_call(16); let result = xsh_16_returned(rt, image, a0); result.map_err(|exit| rt.left(exit, 16, At(0, 4785, 4796))) };
}

fn xsh_24_case_spin(rt: &mut Runtime<'_>, image: &Image, call_site: CallSite, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(24);
let mut s3 = (0_i64);
while ((s1 == "spin") || ((s3 < s0) && (s3 < (3_i64)))) { rt.poll_while(call_site, At(0, 4860, 4957))?; s3 = (if (s3 < (1000_i64)) { { rt.add(s3, (1_i64), At(0, 4934, 4942))? } } else { { (0_i64) } });
 }
return Ok(s3);
}

fn xsh_25_size_of(rt: &mut Runtime<'_>, image: &Image, s0: &str, s1: i64, s2: R<'_>) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(25);
let len0 = (s0.len() as i64);

if (s0 == "") { return Ok(image.constants[2].clone());
 }
if (len0 < s1) { return Ok(image.constants[3].clone());
 } else { return Ok(s2.to_owned());
 }
unreachable!("a body without a value")
}

fn xsh_26_moved(rt: &mut Runtime<'_>, image: &Image, p0: V, s1: i64, s2: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(26);
let s0 = p0.borrow();
let mut s4 = p0;
{ let value = { let value = s1; let old = image.shape2.field(s4.borrow(), 4, At(0, 5383, 5400))?.int(); V::int(rt.add(old, value, At(0, 5383, 5400))?) }; image.shape2.store(&mut s4, 4, value, At(0, 5383, 5400))?; }
{ let value = { let value = V::str(s2); V::concat(&[image.shape2.field(s4.borrow(), 0, At(0, 5402, 5419))?.text(), value.text()]) }; image.shape2.store(&mut s4, 0, value, At(0, 5402, 5419))?; }
{ let item = V::int(s1); image.shape2.push(&mut s4, 2, item, At(0, 5421, 5439))?; }
{ let value = V::str(s2); image.shape2.store(&mut s4, 1, value, At(0, 5441, 5457))?; }
return Ok(s4);
}

fn xsh_27_size_name(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(27);
return Ok({ let subject = s0.to_owned(); if subject.borrow().is("Empty") { { image.constants[7].clone() } } else if subject.borrow().is("Short") { { image.constants[8].clone() } } else if subject.borrow().is("Long") { { image.constants[9].clone() } } else { unreachable!("a match that names every variant") } });
}

fn xsh_28_case_variants(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(28);
let mut s3 = { let a0 = s1; let a1 = (3_i64); let a2 = image.constants[5].borrow(); rt.enter_call(25); let result = xsh_25_size_of(rt, image, a0, a1, a2); result.map_err(|exit| rt.escaped(exit, 25, At(0, 5646, 5659))) }?;
let mut s6 = { let a0 = s1; let a1 = (3_i64); let a2 = image.constants[10].borrow(); rt.enter_call(25); let result = xsh_25_size_of(rt, image, a0, a1, a2); result.map_err(|exit| rt.escaped(exit, 25, At(0, 5674, 5704))) }?;
let mut s7 = (if same(s3.borrow(), s6.borrow()) { { image.constants[11].clone() } } else { { image.constants[12].clone() } });
let mut s8 = (if (s0 > (1_i64)) { { image.constants[13].clone() } } else { { image.constants[14].clone() } });
if (!same(s3.borrow(), s8.borrow()) && !s3.borrow().is("Short")) { return Ok(V::concat(&[({ let a0 = s3.borrow(); rt.enter_call(27); let result = xsh_27_size_name(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 27, At(0, 5828, 5843))) }?).borrow().text(), "!", s7.text()]));
 }
return Ok(V::concat(&[({ let a0 = s3.borrow(); rt.enter_call(27); let result = xsh_27_size_name(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 27, At(0, 5898, 5913))) }?).borrow().text(), s7.text(), ({ let a0 = { let a0 = s1; let a1 = s0; let a2 = image.constants[5].borrow(); rt.enter_call(25); let result = xsh_25_size_of(rt, image, a0, a1, a2); result.map_err(|exit| rt.escaped(exit, 25, At(0, 5933, 5949))) }?; rt.enter_call(27); let result = xsh_27_size_name(rt, image, a0.borrow()); result.map_err(|exit| rt.escaped(exit, 27, At(0, 5923, 5950))) }?).borrow().text()]));
}

fn xsh_29_case_record_stores(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(29);
let mut s3 = { let f0 = image.constants[15].clone(); let f1 = V::int((1_i64)); let f2 = V::str(s1); let f3 = V::empty_list(); let f4 = V::null(); image.shape2.record([f2, f4, f3, f0, f1]) };
let mut s4 = s3.clone();
{ let value = { let a0 = s1; let a1 = (3_i64); let a2 = image.constants[5].borrow(); rt.enter_call(25); let result = xsh_25_size_of(rt, image, a0, a1, a2); result.map_err(|exit| rt.escaped(exit, 25, At(0, 6169, 6182))) }?; image.shape2.store(&mut s4, 3, value, At(0, 6155, 6183))?; }
{ let value = { let value = s0; let old = image.shape2.field(s4.borrow(), 4, At(0, 6185, 6203))?.int(); V::int(rt.add(old, value, At(0, 6185, 6203))?) }; image.shape2.store(&mut s4, 4, value, At(0, 6185, 6203))?; }
{ let value = { let value = (1_i64); let old = image.shape2.field(s4.borrow(), 4, At(0, 6205, 6223))?.int(); V::int(rt.sub(old, value, At(0, 6205, 6223))?) }; image.shape2.store(&mut s4, 4, value, At(0, 6205, 6223))?; }
let mut s5 = { let a0 = s4.clone(); let a1 = s0; let a2 = "moved"; rt.enter_call(26); let result = xsh_26_moved(rt, image, a0, a1, a2); result.map_err(|exit| rt.escaped(exit, 26, At(0, 6237, 6253))) }?;
{ let value = image.shape2.field(s5.borrow(), 2, At(0, 6270, 6280))?.to_owned(); image.shape2.store(&mut s4, 2, value, At(0, 6256, 6281))?; }
{ let item = V::int(s0); image.shape2.push(&mut s4, 2, item, At(0, 6283, 6302))?; }
return Ok(V::list(vec![s3, s4, s5.clone(), { let a0 = s5.clone(); let a1 = (1_i64); let a2 = "again"; rt.enter_call(26); let result = xsh_26_moved(rt, image, a0, a1, a2); result.map_err(|exit| rt.escaped(exit, 26, At(0, 6327, 6356))) }?]));
}

fn xsh_30_wound(rt: &mut Runtime<'_>, image: &Image, p0: V, s1: i64) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(30);
let s0 = p0.borrow();
let k0 = image.shape2.field(s0, 4, At(0, 6462, 6473))?.int();
let k1 = image.shape2.field(s0, 0, At(0, 6475, 6485))?.to_owned();
let k2 = image.shape2.field(s0, 2, At(0, 6516, 6526))?.to_owned();
let mut s3 = p0;
{ let value = V::int(s1); image.shape2.store(&mut s3, 4, value, At(0, 6429, 6445))?; }
{ let value = { let mut text = String::new(); let part = V::int(k0); rt.show(&mut text, &part, At(0, 6462, 6473))?; text.push_str(k1.text()); let part = V::int(image.shape2.field(s3.borrow(), 4, At(0, 6487, 6497))?.int()); rt.show(&mut text, &part, At(0, 6487, 6497))?; V::string(text) }; image.shape2.store(&mut s3, 0, value, At(0, 6447, 6500))?; }
{ let item = V::int(k2.borrow().list_int_count()); image.shape2.push(&mut s3, 2, item, At(0, 6502, 6534))?; }
if ((k2.borrow().list_int_count() == 0) || k1.text().is_empty()) { { let value = V::null(); image.shape2.store(&mut s3, 1, value, At(0, 6588, 6604))?; }
 }
return Ok(s3);
}

fn xsh_31_case_record_handed(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(31);
let mut s3 = { let f0 = image.constants[16].clone(); let f1 = V::int(s0); let f2 = V::str(s1); let f3 = V::list(vec![V::int(s0)]); let f4 = V::null(); image.shape2.record([f2, f4, f3, f0, f1]) };
let mut s4 = s3.clone();
s3 = { let a0 = s3; let a1 = (2_i64); rt.enter_call(30); let result = xsh_30_wound(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 30, At(0, 6834, 6849))) }?;
s3 = { let a0 = s3.clone(); let a1 = image.shape2.field(s3.borrow(), 4, At(0, 6873, 6884))?.int(); rt.enter_call(30); let result = xsh_30_wound(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 30, At(0, 6860, 6885))) }?;
let mut s5 = s3.clone();
for mut s6 in [(1_i64), (2_i64)] { rt.poll(At(0, 6909, 6971))?; s3 = { let a0 = { let a0 = s3; let a1 = s6; let a2 = "moved"; rt.enter_call(26); let result = xsh_26_moved(rt, image, a0, a1, a2); result.map_err(|exit| rt.escaped(exit, 26, At(0, 6944, 6962))) }?; let a1 = s6; rt.enter_call(30); let result = xsh_30_wound(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 30, At(0, 6938, 6969))) }?;
 }
return Ok(V::list(vec![s4.clone(), s5, s3, { let a0 = s4.clone(); let a1 = (9_i64); rt.enter_call(30); let result = xsh_30_wound(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 30, At(0, 6997, 7012))) }?]));
}

fn xsh_32_case_bytes(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(32);
let mut s5 = V::list(vec![match byte_at(s1, s0) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 7101, 7103))?), Some(value) => { let s3 = value; V::int(s3) } }, match byte_at(s1, rt.sub((0_i64), (1_i64), At(0, 7118, 7120))?) { None => V::int(rt.sub((0_i64), (2_i64), At(0, 7125, 7127))?), Some(value) => { let s4 = value; V::int(s4) } }]);
if (match byte_at(s1, s0) { Some(value) => value, None => (-1_i64) } == (98_i64)) { { let item = V::int((1_i64)); rt.list_push(&mut s5, item); }
 }
if (match byte_at(s1, rt.add(s0, (1_i64), At(0, 7191, 7196))?) { Some(value) => value, None => (-1_i64) } != (44_i64)) { { let item = V::int((2_i64)); rt.list_push(&mut s5, item); }
 }
if ((match byte_at(s1, (0_i64)) { Some(value) => value, None => (-1_i64) } >= (97_i64)) && (match byte_at(s1, (0_i64)) { Some(value) => value, None => (-1_i64) } <= (98_i64))) { { let item = V::int((3_i64)); rt.list_push(&mut s5, item); }
 }
let mut s7 = rt.byte_slice(s1, (0_i64), (1_i64), At(0, 7294, 7315))?;
{ let value = V::list(vec![match ord(s7.text()) { None => V::int((0_i64)), Some(value) => { let s8 = value; V::int(s8) } }, match ord(s1) { None => V::int((0_i64)), Some(value) => { let s9 = value; V::int(s9) } }]); rt.list_extend(&mut s5, &value); }
return Ok(s5);
}

fn xsh_33_case_byte_overflow(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(33);
return Ok(match byte_at(s1, rt.add(s0, (9223372036854775807_i64), At(0, 7440, 7463))?) { None => s0, Some(value) => { let s3 = value; s3 } });
}

fn xsh_34_case_division(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(34);
let len1 = (s1.len() as i64);
let mut s3 = rt.sub(rt.sub((0_i64), (9223372036854775807_i64), At(0, 7532, 7552))?, (1_i64), At(0, 7532, 7556))?;
if (s1 == "") { return Ok(rt.div(s3, rt.sub(s0, (1_i64), At(0, 7573, 7578))?, At(0, 7566, 7579))?);
 }
if (s1 == "ab") { return Ok(rt.rem(s3, s0, At(0, 7605, 7612))?);
 }
return Ok(rt.sub(rt.div(rt.add(rt.mul(s0, (7_i64), At(0, 7634, 7639))?, (3_i64), At(0, 7634, 7643))?, (2_i64), At(0, 7633, 7648))?, rt.rem(s0, rt.sub(len1, (8_i64), At(0, 7656, 7675))?, At(0, 7651, 7676))?, At(0, 7633, 7676))?);
}

fn xsh_35_case_regex(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<bool, Exit> {
let _profile_frame = rt.profile_frame(35);
let mut s3 = { let text = V::str(s1); rt.matches(image.constants[17].borrow(), text.text(), At(0, 7737, 7764))? };
return Ok((s3 || ((s0 > (1_i64)) && { let text = V::concat(&[s1, (rt.byte_slice("é", (0_i64), (0_i64), At(0, 7808, 7829))?).borrow().text()]); rt.matches(image.constants[18].borrow(), text.text(), At(0, 7785, 7830))? })));
}

fn xsh_36_case_numbers(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(36);
let mut s3 = match parse_int(({ let mut text = String::new(); let part = V::int(s0); rt.show(&mut text, &part, At(0, 7904, 7905))?; V::string(text) }).borrow().text()) { Some(value) => value, None => { return Ok(rt.sub((0_i64), (5_i64), At(0, 7934, 7936))?);
 unreachable!("a guard body that ends") } };
let mut s4 = match parse_int(s1) { Some(value) => value, None => { return Ok(s3);
 unreachable!("a guard body that ends") } };
return Ok(rt.add(s3, s4, At(0, 8000, 8013))?);
}

fn xsh_37_lookup(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(37);
if (s0 == (0_i64)) { return Ok(V::null());
 }
if ((s0 == (1_i64)) && (s1 == "")) { return Ok(V::null());
 }
return Ok(match image.constants[19].borrow().text_entry(s1) { Some(value) => value.to_owned(), None => V::str(s1) });
}

fn xsh_38_case_optional_binding(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(38);
let mut s3 = image.constants[1].clone();
match present({ let a0 = s0; let a1 = s1; rt.enter_call(37); let result = xsh_37_lookup(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 37, At(0, 8248, 8263))) }?) { Some(value) => { let mut s4 = value; s3 = V::concat(&[s4.text(), "."]);
 }, None => { if (s0 == (0_i64)) { s3 = { let value = image.constants[20].clone(); V::concat(&[s3.text(), value.text()]) };
 } else { s3 = { let value = V::str(s1); V::concat(&[s3.text(), value.text()]) };
 }
 } }
return Ok(s3);
}

fn xsh_39_case_from_end(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(39);
let mut s3 = rt.split(s1, ",");
let mut s4 = rt.from_end(s3.borrow(), 1, At(0, 8469, 8478))?.to_owned();
if (s0 < (2_i64)) { return Ok(s4);
 }
return Ok(V::concat(&[s4.text(), rt.from_end(s3.borrow(), 3, At(0, 8513, 8522))?.text()]));
}

fn xsh_40_case_decode(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(40);
let mut s3 = match { let text = V::concat(&["\"", s1, (if (s0 == (2_i64)) { "" } else { "\"" })]); rt.decode(text.text(), At(0, 8591, 8650)) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; { return Ok(image.constants[21].clone());
 unreachable!("a guard body that ends") } } };
let mut s4 = match { let value = s3.clone(); rt.require(value, &image.checks[0], At(0, 8700, 8718)) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; { return Ok(image.constants[22].clone());
 unreachable!("a guard body that ends") } } };
return Ok(s4);
}

fn xsh_41_case_decode_error(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(41);
let mut s3 = match { let text = (if (s0 > (2_i64)) { { V::str(s1) } } else { { { let mut text = String::new(); text.push_str("["); let part = V::int(s0); rt.show(&mut text, &part, At(0, 8875, 8876))?; text.push_str("]"); V::string(text) } } }); rt.decode(text.text(), At(0, 8834, 8882)) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 8834, 8883))) };
return Ok::<V, Exit>(match { let value = s3; rt.require(value, &image.checks[1], At(0, 8889, 8904)) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 8889, 8905))) });
}

fn xsh_42_case_ranges(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(42);
let mut s4 = { let mut items: Vec<i64> = Vec::new(); { let start = (1_i64); let end = rt.add(s0, (1_i64), At(0, 9001, 9006))?; let range = rt.range(start, end, At(0, 8992, 9007))?; for value in range { rt.poll(At(0, 8980, 9007))?; let mut s3 = value; let item = V::int(s3); items.push(item.borrow().int()); } } rt.int_list(items) };
{ let start = s0; let end = rt.sub(s0, (3_i64), At(0, 9032, 9037))?; let range = rt.range(start, end, At(0, 9023, 9038))?; for value in range { rt.poll(At(0, 9011, 9062))?; let mut s5 = value; { let item = V::int(rt.mul(s5, (10_i64), At(0, 9050, 9059))?); rt.list_push(&mut s4, item); }
 } }
{ let start = s0; let end = s0; let range = rt.range(start, end, At(0, 9078, 9089))?; for value in range { rt.poll(At(0, 9065, 9109))?; let mut s6 = value; { let item = V::int(s6); rt.list_push(&mut s4, item); }
 } }
{ let start = (0_i64); let end = count_chars(s1); let range = rt.range(start, end, At(0, 9124, 9152))?; for value in range { rt.poll(At(0, 9112, 9235))?; let mut s7 = value; if (s7 == (1_i64)) { continue;
 }
if (s7 > (3_i64)) { break;
 }
{ let item = V::int(rt.add(s7, (100_i64), At(0, 9220, 9230))?); rt.list_push(&mut s4, item); }
 } }
return Ok(s4);
}

fn xsh_43_case_range_ends(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(43);
let len1 = (s1.len() as i64);
let mut s3 = (0_i64);
{ let start = rt.sub((9223372036854775807_i64), s0, At(0, 9331, 9354))?; let end = (9223372036854775807_i64); let range = rt.range(start, end, At(0, 9325, 9376))?; for value in range { rt.poll(At(0, 9313, 9416))?; let mut s4 = value; s3 = { let value = rt.sub(s4, (9223372036854775800_i64), At(0, 9388, 9414))?; rt.add(s3, value, At(0, 9379, 9414))? };
 } }
{ let start = rt.add(s3, len1, At(0, 9437, 9460))?; let end = rt.sub(s3, (90_i64), At(0, 9462, 9472))?; let range = rt.range(start, end, At(0, 9431, 9473))?; for value in range { rt.poll(At(0, 9419, 9513))?; let mut s5 = value; if (s5 < s3) { break;
 }
s3 = { let value = (1_i64); rt.add(s3, value, At(0, 9501, 9511))? };
 } }
{ let start = rt.sub((0_i64), (9223372036854775807_i64), At(0, 9534, 9554))?; let end = (if (s0 > (3_i64)) { { (9223372036854775807_i64) } } else { { rt.sub((0_i64), (9223372036854775807_i64), At(0, 9596, 9619))? } }); let range = rt.range(start, end, At(0, 9528, 9622))?; for value in range { rt.poll(At(0, 9516, 9640))?; let mut s6 = value; s3 = { let value = s6; rt.add(s3, value, At(0, 9625, 9638))? };
 } }
return Ok(s3);
}

fn xsh_44_case_map_index(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(44);
let mut s3 = V::empty_map();
let mut s4 = V::empty_map();
{ let list = rt.split(s1, ","); let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(0, 9774, 9859))?; position += 1; let mut s5 = value; { let key = (s5.text().len() as i64); let value = V::int(s0); rt.int_map_store(&mut s3, key, value); }
{ let key = s0; let value = V::list(vec![s5.to_owned(), V::str(s1)]); rt.int_map_store(&mut s4, key, value); }
 } }
let mut s6 = rt.int_at(s4.borrow(), s0, At(0, 9872, 9881))?.to_owned();
return Ok(rt.add(rt.add(rt.add(rt.int_at(s3.borrow(), (1_i64), At(0, 9884, 9893))?.int(), s6.borrow().list_count(), At(0, 9884, 9905))?, count_chars(rt.list_at(rt.int_at(s4.borrow(), s0, At(0, 9908, 9917))?, (1_i64), At(0, 9908, 9920))?.text()), At(0, 9884, 9934))?, (if (s0 > (3_i64)) { { rt.int_at(s3.borrow(), s0, At(0, 9949, 9958))?.int() } } else { { (0_i64) } }), At(0, 9884, 9972))?);
}

fn xsh_45_case_join(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(45);
let mut s3 = rt.split(s1, ",");
let mut s5 = { let mut items = Vec::new(); { let list = s3.borrow(); let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(0, 10068, 10085))?; position += 1; let mut s4 = value; if ((s4.text().len() as i64) > (40_i64)) { let item = s4.to_owned(); items.push(item); } } } V::list(items) };
return Ok(V::concat(&[(rt.join(s3.borrow(), image.constants[23].borrow(), At(0, 10113, 10128))?).borrow().text(), (rt.join(s3.borrow(), image.constants[24].borrow(), At(0, 10131, 10145))?).borrow().text(), (rt.join(s5.borrow(), (V::str(s1)).borrow(), At(0, 10148, 10163))?).borrow().text(), (rt.join((V::list(vec![{ let mut text = String::new(); let part = V::int(s0); rt.show(&mut text, &part, At(0, 10170, 10171))?; V::string(text) }, V::str(s1)])).borrow(), (V::str(s1)).borrow(), At(0, 10166, 10191))?).borrow().text()]));
}

fn xsh_46_case_constant_records(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(46);
let mut s3 = { let f0 = image.constants[24].clone(); let f1 = V::empty_list(); let f2 = V::null(); image.shape3.record([f1, f2, f0]) };
let mut s4 = image.constants[25].clone();
{ let value = V::int(s0); image.shape3.store(&mut s4, 1, value, At(0, 10312, 10325))?; }
{ let item = V::int(s0); image.shape3.push(&mut s4, 0, item, At(0, 10327, 10341))?; }
let mut s5 = V::list(vec![image.constants[26].clone(), s4.clone(), s3.clone()]);
if text_in("a", s1) { { let item = image.constants[27].clone(); rt.list_push(&mut s5, item); }
 }
return Ok(s5);
}

fn xsh_49_case_record_field_order(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(49);
let len1 = (s1.len() as i64);
return Ok({ let f0 = V::int(rt.add(s0, (1_i64), At(0, 11293, 11298))?); let f1 = V::int(rt.add(rt.add(s0, len1, At(0, 11306, 11325))?, (2_i64), At(0, 11306, 11329))?); image.shape4.record([f1, f0]) });
}

fn xsh_50_record_list_item(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(50);
if (s0 < (0_i64)) { return Err::<V, Exit>(failure("negative item"));
 }
return Ok::<V, Exit>({ let f0 = V::str(s1); let f1 = V::bool((s0 == (0_i64))); let f2 = V::int(rt.add(s0, (1_i64), At(0, 11542, 11547))?); let f3 = V::int(rt.add(s0, (2_i64), At(0, 11555, 11560))?); image.shape5.record([f1, f3, f2, f0]) });
}

fn xsh_51_case_record_direct_list(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(51);
return Ok::<V, Exit>({ let mut items = Vec::new(); { let list = V::list(vec![V::int(s0), V::int((0_i64))]); let mut position = 0; while let Some(value) = list.borrow().get_int(position) { rt.poll(At(0, 11679, 11694))?; position += 1; let mut s3 = value; let item = match { let a0 = s3; let a1 = s1; rt.enter_call(50); let result = xsh_50_record_list_item(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 50, At(0, 11652, 11677))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 11652, 11678))) }; items.push(item); } } V::list(items) });
}

fn xsh_52_record_mixed_item(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(52);
if (s0 < (0_i64)) { return Err::<V, Exit>(failure("negative item"));
 }
return Ok::<V, Exit>({ let f0 = V::str(s1); let f1 = V::bool((s0 == (0_i64))); let f2 = V::int(rt.add(s0, (1_i64), At(0, 11841, 11846))?); let f3 = V::int(rt.add(s0, (2_i64), At(0, 11854, 11859))?); image.shape5.record([f1, f3, f2, f0]) });
}

fn xsh_53_case_record_mixed_consumer(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(53);
let mut s3 = match { let a0 = s0; let a1 = s1; rt.enter_call(52); let result = xsh_52_record_mixed_item(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 52, At(0, 12024, 12050))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 12024, 12051))) };
let mut s5 = { let mut items = Vec::new(); { let list = V::list(vec![V::int((0_i64)), V::int(s0)]); let mut position = 0; while let Some(value) = list.borrow().get_int(position) { rt.poll(At(0, 12094, 12109))?; position += 1; let mut s4 = value; let item = match { let a0 = s4; let a1 = s1; rt.enter_call(52); let result = xsh_52_record_mixed_item(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 52, At(0, 12066, 12092))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 12066, 12093))) }; items.push(item); } } V::list(items) };
return Ok::<V, Exit>({ let f0 = V::int(image.shape5.field(s3.borrow(), 1, At(0, 12124, 12134))?.int()); let f1 = s5; image.shape6.record([f0, f1]) });
}

fn xsh_54_record_narrow(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(54);
return Ok(s0.to_owned());
}

fn xsh_55_case_record_width(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(55);
let mut s3 = { let f0 = V::int(s0); let f1 = V::str(s1); image.shape7.record([f1, f0]) };
return Ok({ let a0 = s3.borrow(); rt.enter_call(54); let result = xsh_54_record_narrow(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 54, At(0, 12345, 12365))) }?);
}

fn xsh_56_long_list_item(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: i64, s2: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(56);
if (s0 == rt.sub(s1, (1_i64), At(0, 12656, 12662))?) { return Err::<V, Exit>({ let s4 = image.constants[28].clone(); { let s5 = s1; raise("Case", "Case", "Failed", vec![("message", s4), ("code", V::int(s5))]) } });
 }
return Ok::<V, Exit>({ let f0 = V::str(s2); let f1 = V::bool((s1 == (0_i64))); let f2 = V::int(s1); let f3 = V::int(rt.add(s1, (1_i64), At(0, 12713, 12719))?); image.shape5.record([f1, f3, f2, f0]) });
}

fn xsh_57_case_long_list(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(57);
return Ok::<V, Exit>({ let mut items = Vec::with_capacity(5); let item = match { let a0 = s0; let a1 = (0_i64); let a2 = s1; rt.enter_call(56); let result = xsh_56_long_list_item(rt, image, a0, a1, a2); result.map_err(|exit| rt.left(exit, 56, At(0, 12802, 12828))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 12802, 12829))) }; items.push(item); let item = match { let a0 = s0; let a1 = (1_i64); let a2 = s1; rt.enter_call(56); let result = xsh_56_long_list_item(rt, image, a0, a1, a2); result.map_err(|exit| rt.left(exit, 56, At(0, 12831, 12857))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 12831, 12858))) }; items.push(item); let item = match { let a0 = s0; let a1 = (2_i64); let a2 = s1; rt.enter_call(56); let result = xsh_56_long_list_item(rt, image, a0, a1, a2); result.map_err(|exit| rt.left(exit, 56, At(0, 12860, 12886))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 12860, 12887))) }; items.push(item); let item = match { let a0 = s0; let a1 = (3_i64); let a2 = s1; rt.enter_call(56); let result = xsh_56_long_list_item(rt, image, a0, a1, a2); result.map_err(|exit| rt.left(exit, 56, At(0, 12895, 12921))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 12895, 12922))) }; items.push(item); let item = match { let a0 = s0; let a1 = (4_i64); let a2 = s1; rt.enter_call(56); let result = xsh_56_long_list_item(rt, image, a0, a1, a2); result.map_err(|exit| rt.left(exit, 56, At(0, 12924, 12950))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 12924, 12951))) }; items.push(item); V::list(items) });
}

fn xsh_58_case_long_nested(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(58);
let len1 = (s1.len() as i64);
return Ok({ let mut items = Vec::with_capacity(5); let item = { let mut items = Vec::with_capacity(5); let item = V::int(s0); items.push(item); let item = V::int((0_i64)); items.push(item); let item = V::int((1_i64)); items.push(item); let item = V::int((2_i64)); items.push(item); let item = V::int((3_i64)); items.push(item); V::list(items) }; items.push(item); let item = { let mut items = Vec::with_capacity(5); let item = V::int((1_i64)); items.push(item); let item = V::int(s0); items.push(item); let item = V::int((2_i64)); items.push(item); let item = V::int((3_i64)); items.push(item); let item = V::int((4_i64)); items.push(item); V::list(items) }; items.push(item); let item = { let mut items = Vec::with_capacity(5); let item = V::int((2_i64)); items.push(item); let item = V::int((3_i64)); items.push(item); let item = V::int(s0); items.push(item); let item = V::int((4_i64)); items.push(item); let item = V::int((5_i64)); items.push(item); V::list(items) }; items.push(item); let item = { let mut items = Vec::with_capacity(5); let item = V::int((3_i64)); items.push(item); let item = V::int((4_i64)); items.push(item); let item = V::int((5_i64)); items.push(item); let item = V::int(s0); items.push(item); let item = V::int((6_i64)); items.push(item); V::list(items) }; items.push(item); let item = { let mut items: Vec<i64> = Vec::new(); { let start = (0_i64); let end = rt.rem(len1, (6_i64), At(0, 13249, 13268))?; let range = rt.range(start, end, At(0, 13240, 13269))?; for value in range { rt.poll(At(0, 13231, 13269))?; let mut s3 = value; let item = V::int(s3); items.push(item.borrow().int()); } } rt.int_list(items) }; items.push(item); V::list(items) });
}

fn xsh_59_case_long_record_snapshots(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(59);
let mut s3 = { let f0 = image.constants[29].clone(); let f1 = V::int(s0); let f2 = V::str(s1); let f3 = V::list(vec![V::int(s0)]); let f4 = V::null(); image.shape2.record([f2, f4, f3, f0, f1]) };
let mut s4 = s3.clone();
s3 = { let a0 = s3; let a1 = (2_i64); rt.enter_call(30); let result = xsh_30_wound(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 30, At(0, 13418, 13433))) }?;
let mut s5 = s3.clone();
s3 = { let a0 = s3; let a1 = (3_i64); rt.enter_call(30); let result = xsh_30_wound(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 30, At(0, 13465, 13480))) }?;
return Ok({ let mut items = Vec::with_capacity(6); let item = s4.clone(); items.push(item); let item = s5.clone(); items.push(item); let item = s3.clone(); items.push(item); let item = { let a0 = s4.clone(); let a1 = (9_i64); rt.enter_call(30); let result = xsh_30_wound(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 30, At(0, 13507, 13523))) }?; items.push(item); let item = { let a0 = s5.clone(); let a1 = (10_i64); rt.enter_call(30); let result = xsh_30_wound(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 30, At(0, 13525, 13542))) }?; items.push(item); let item = { let a0 = s3.clone(); let a1 = (11_i64); rt.enter_call(30); let result = xsh_30_wound(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 30, At(0, 13544, 13560))) }?; items.push(item); V::list(items) });
}

fn xsh_60_case_list_shapes(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(60);
let len1 = (s1.len() as i64);
let mut s3 = V::empty_list();
let mut s4 = V::list(vec![V::int(s0), V::int(len1), V::int((0_i64)), V::int((1_i64))]);
let mut s5 = image.constants[30].clone();
return Ok(V::list(vec![s3, s4, s5]));
}

fn xsh_61_long_word(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(61);
return Ok({ let mut text = String::new(); let part = V::int(s0); rt.show(&mut text, &part, At(0, 13877, 13878))?; text.push_str(s1); V::string(text) });
}

fn xsh_62_case_long_checks_defaults(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(62);
let mut s3 = match { let text = (if (s0 > (2_i64)) { { V::str(s1) } } else { { image.constants[33].clone() } }); rt.decode(text.text(), At(0, 14116, 14166)) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 14116, 14167))) };
let mut s4 = match { let value = s3.clone(); rt.require(value, &image.checks[2], At(0, 14184, 14202)) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 14184, 14203))) };
return Ok::<V, Exit>({ let mut items = Vec::with_capacity(6); let item = { let a0 = (2_i64); let a1 = "default"; rt.enter_call(61); let result = xsh_61_long_word(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 61, At(0, 14210, 14221))) }?; items.push(item); let item = { let a0 = s0; let a1 = "default"; rt.enter_call(61); let result = xsh_61_long_word(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 61, At(0, 14223, 14235))) }?; items.push(item); let item = { let a0 = s0; let a1 = s1; rt.enter_call(61); let result = xsh_61_long_word(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 61, At(0, 14237, 14262))) }?; items.push(item); let item = match image.constants[34].borrow().text_entry("a") { Some(value) => value.to_owned(), None => image.constants[24].clone() }; items.push(item); let item = s4; items.push(item); let item = V::str(s1); items.push(item); V::list(items) });
}

fn xsh_63_case_word_ops(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(63);
let len1 = (s1.len() as i64);
let mut s3 = rt.sub(rt.mul(s0, (9_i64), At(0, 14365, 14370))?, (4_i64), At(0, 14365, 14374))?;
let mut s4 = rt.add(len1, (7_i64), At(0, 14388, 14407))?;
let mut s5 = rt.word_sar((((s3 & s4) | rt.add(s0, (1_i64), At(0, 14450, 14455))?) ^ rt.word_shr(s3, (1_i64), At(0, 14466, 14482))?), (2_i64), At(0, 14422, 14495))?;
return Ok(rt.add(rt.word_shr(rt.word_shl(s5, (3_i64), At(0, 14498, 14515))?, (1_i64), At(0, 14498, 14527))?, (rt.word_sar(rt.sub(s0, (3_i64), At(0, 14531, 14536))?, (4_i64), At(0, 14530, 14549))? & rt.sub((0_i64), (1_i64), At(0, 14559, 14561))?), At(0, 14498, 14562))?);
}

fn xsh_64_case_word_shift_count(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(64);
let mut s3 = (if (s1 == "") { { s0 } } else { { (2_i64) } });
return Ok((rt.word_shl(rt.mul(s0, (3_i64), At(0, 14669, 14674))?, s3, At(0, 14668, 14691))? ^ rt.word_shr(rt.add(s0, (1_i64), At(0, 14702, 14707))?, s3, At(0, 14701, 14724))?));
}

fn xsh_65_case_bytes_reads(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(65);
let len1 = (s1.len() as i64);
let mut s3 = len1;
let mut s7 = V::list(vec![V::int(image.constants[35].borrow().bytes_count()), match rt.byte_at(image.constants[35].borrow(), s0) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 14876, 14878))?), Some(value) => { let s4 = value; V::int(s4) } }, match rt.byte_at(image.constants[35].borrow(), rt.sub((0_i64), (1_i64), At(0, 14901, 14903))?) { None => V::int(rt.sub((0_i64), (2_i64), At(0, 14908, 14910))?), Some(value) => { let s5 = value; V::int(s5) } }, match rt.byte_at(image.constants[35].borrow(), (40_i64)) { None => V::int(rt.sub((0_i64), (3_i64), At(0, 14940, 14942))?), Some(value) => { let s6 = value; V::int(s6) } }]);
{ let value = V::list(vec![match rt.bytes_read_le(image.constants[35].borrow(), (4_i64), s0) { None => V::int(rt.sub((0_i64), (4_i64), At(0, 14993, 14995))?), Some(value) => { let s8 = value; V::int(s8) } }, match rt.bytes_read_be(image.constants[35].borrow(), (4_i64), s0) { None => V::int(rt.sub((0_i64), (5_i64), At(0, 15034, 15036))?), Some(value) => { let s9 = value; V::int(s9) } }]); rt.list_extend(&mut s7, &value); }
{ let value = V::list(vec![match rt.bytes_read_le(image.constants[35].borrow(), (8_i64), (1_i64)) { None => V::int(rt.sub((0_i64), (6_i64), At(0, 15087, 15089))?), Some(value) => { let s10 = value; V::int(s10) } }, match rt.bytes_read_be(image.constants[35].borrow(), (8_i64), (1_i64)) { None => V::int(rt.sub((0_i64), (7_i64), At(0, 15128, 15130))?), Some(value) => { let s11 = value; V::int(s11) } }]); rt.list_extend(&mut s7, &value); }
{ let value = V::list(vec![match rt.bytes_read_le(image.constants[35].borrow(), (2_i64), (2_i64)) { None => V::int(rt.sub((0_i64), (8_i64), At(0, 15181, 15183))?), Some(value) => { let s12 = value; V::int(s12) } }, match rt.bytes_read_le(image.constants[35].borrow(), (3_i64), (2_i64)) { None => V::int(rt.sub((0_i64), (9_i64), At(0, 15222, 15224))?), Some(value) => { let s13 = value; V::int(s13) } }, match rt.bytes_read_le(image.constants[35].borrow(), (1_i64), (40_i64)) { None => V::int(rt.sub((0_i64), (10_i64), At(0, 15264, 15267))?), Some(value) => { let s14 = value; V::int(s14) } }]); rt.list_extend(&mut s7, &value); }
{ let value = V::list(vec![match rt.bytes_read_le(image.constants[35].borrow(), (4_i64), rt.add(s0, s3, At(0, 15312, 15320))?) { None => V::int(rt.sub((0_i64), (11_i64), At(0, 15325, 15328))?), Some(value) => { let s15 = value; V::int(s15) } }, match rt.bytes_read_be(image.constants[35].borrow(), (2_i64), s3) { None => V::int(rt.sub((0_i64), (12_i64), At(0, 15370, 15373))?), Some(value) => { let s16 = value; V::int(s16) } }]); rt.list_extend(&mut s7, &value); }
if (match rt.bytes_read_le(image.constants[35].borrow(), (4_i64), (0_i64)) { None => (0_i64), Some(value) => { let s17 = value; s17 } } > (0_i64)) { { let item = V::int((1_i64)); rt.list_push(&mut s7, item); }
 }
if (rt.byte_at(image.constants[35].borrow(), (1_i64)) == Some((98_i64))) { { let item = V::int((2_i64)); rt.list_push(&mut s7, item); }
 }
if (image.constants[35].borrow().bytes_count() == 0) { { let item = V::int((3_i64)); rt.list_push(&mut s7, item); }
 }
return Ok(s7);
}

fn xsh_66_case_bytes_sum(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(66);
let len1 = (s1.len() as i64);
let mut s3 = (if (s0 < (0_i64)) { { (0_i64) } } else if (s0 > image.constants[35].borrow().bytes_count()) { { image.constants[35].borrow().bytes_count() } } else { { s0 } });
let mut s4 = len1;
let mut s5 = (0_i64);
{ let bytes = image.constants[35].borrow(); for byte in bytes.bytes() { rt.poll(At(0, 15741, 15839))?; let mut s6 = *byte as i64; if (s5 < s3) { s4 = { let value = rt.mul(s6, rt.add(s5, (1_i64), At(0, 15808, 15817))?, At(0, 15800, 15818))?; rt.add(s4, value, At(0, 15791, 15818))? };
 }
s5 = { let value = (1_i64); rt.add(s5, value, At(0, 15825, 15836))? };
 } }
return Ok(rt.add(s4, s5, At(0, 15842, 15855))?);
}

fn xsh_67_case_bytes_slice(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(67);
let len1 = (s1.len() as i64);
let mut s3 = rt.byte_slice_to_end(s1, (if (s1 == "") { { (0_i64) } } else { { (1_i64) } }), At(0, 15928, 15975))?;
let mut s4 = rt.byte_slice_to_end(s1, len1, At(0, 15989, 16021))?;
let mut s5 = (if (s0 < (0_i64)) { { (0_i64) } } else { { s0 } });
let mut s6 = rt.bytes_slice(image.constants[35].borrow(), s5, Some((4_i64)), At(0, 16082, 16116))?;
let mut s7 = rt.bytes_slice(image.constants[35].borrow(), s5, Option::<i64>::None, At(0, 16134, 16165))?;
let mut s8 = (if (s0 < (0_i64)) { { (1_i64) } } else { { s0 } });
let mut s9 = rt.bytes_slice(image.constants[35].borrow(), s8, Some((2_i64)), At(0, 16220, 16248))?;
let mut s10 = rt.bytes_slice(s6.borrow(), (1_i64), Some((2_i64)), At(0, 16263, 16280))?;
return Ok({ let mut items = Vec::with_capacity(8); let item = V::int((s3.text().len() as i64)); items.push(item); let item = V::int((s4.text().len() as i64)); items.push(item); let item = V::int(s6.borrow().bytes_count()); items.push(item); let item = V::int(s7.borrow().bytes_count()); items.push(item); let item = V::int(s9.borrow().bytes_count()); items.push(item); let item = V::int(s10.borrow().bytes_count()); items.push(item); let item = match rt.byte_at(s6.borrow(), (0_i64)) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 16393, 16395))?), Some(value) => { let s11 = value; V::int(s11) } }; items.push(item); let item = match rt.byte_at(s10.borrow(), (0_i64)) { None => V::int(rt.sub((0_i64), (2_i64), At(0, 16417, 16419))?), Some(value) => { let s12 = value; V::int(s12) } }; items.push(item); V::list(items) });
}

fn xsh_68_case_bytes_pack(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(68);
let mut s3 = (if (s1 == "") { { image.constants[36].clone() } } else { { image.constants[37].clone() } });
let mut s4 = match rt.bytes_pack_le(s0, (8_i64), At(0, 16556, 16575)) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 16556, 16576))) };
let mut s5 = match rt.bytes_pack_be(s0, (4_i64), At(0, 16589, 16608)) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 16589, 16609))) };
let mut s6 = match { let endian = s3.clone(); rt.bytes_pack_signed(s0, (8_i64), endian.text(), At(0, 16625, 16655)) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 16625, 16656))) };
let mut s7 = match { let endian = image.constants[37].clone(); rt.bytes_pack_signed(s0, (4_i64), endian.text(), At(0, 16676, 16706)) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 16676, 16707))) };
return Ok::<V, Exit>({ let mut items = Vec::with_capacity(10); let item = V::int(s4.borrow().bytes_count()); items.push(item); let item = V::int(s5.borrow().bytes_count()); items.push(item); let item = V::int(s6.borrow().bytes_count()); items.push(item); let item = V::int(s7.borrow().bytes_count()); items.push(item); let item = match rt.byte_at(s4.borrow(), (0_i64)) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 16788, 16790))?), Some(value) => { let s8 = value; V::int(s8) } }; items.push(item); let item = match rt.byte_at(s5.borrow(), (0_i64)) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 16810, 16812))?), Some(value) => { let s9 = value; V::int(s9) } }; items.push(item); let item = match rt.byte_at(s4.borrow(), (7_i64)) { None => V::int(rt.sub((0_i64), (2_i64), At(0, 16839, 16841))?), Some(value) => { let s10 = value; V::int(s10) } }; items.push(item); let item = match rt.byte_at(s6.borrow(), (7_i64)) { None => V::int(rt.sub((0_i64), (3_i64), At(0, 16864, 16866))?), Some(value) => { let s11 = value; V::int(s11) } }; items.push(item); let item = match rt.byte_at(s7.borrow(), (3_i64)) { None => V::int(rt.sub((0_i64), (4_i64), At(0, 16893, 16895))?), Some(value) => { let s12 = value; V::int(s12) } }; items.push(item); let item = match rt.bytes_read_le(s4.borrow(), (8_i64), (0_i64)) { None => V::int(rt.sub((0_i64), (5_i64), At(0, 16926, 16928))?), Some(value) => { let s13 = value; V::int(s13) } }; items.push(item); V::list(items) });
}

fn xsh_69_case_bytes_pack_errors(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(69);
let mut s3 = match rt.bytes_pack_le(s0, (3_i64), At(0, 17012, 17031)) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[38].clone() } };
let mut s4 = match rt.bytes_pack_be(s0, (4_i64), At(0, 17058, 17077)) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[39].clone() } };
let mut s5 = (if (s1 == "") { { image.constants[40].clone() } } else { { V::str(s1) } });
let mut s6 = match { let endian = s5.clone(); rt.bytes_pack_signed(s0, (4_i64), endian.text(), At(0, 17163, 17193)) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[41].clone() } };
return Ok({ let mut items = Vec::with_capacity(6); let item = V::int(s3.borrow().bytes_count()); items.push(item); let item = V::int(s4.borrow().bytes_count()); items.push(item); let item = match rt.byte_at(s4.borrow(), (0_i64)) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 17257, 17259))?), Some(value) => { let s7 = value; V::int(s7) } }; items.push(item); let item = match rt.byte_at(s4.borrow(), (7_i64)) { None => V::int(rt.sub((0_i64), (2_i64), At(0, 17282, 17284))?), Some(value) => { let s8 = value; V::int(s8) } }; items.push(item); let item = V::int(s6.borrow().bytes_count()); items.push(item); let item = match rt.byte_at(s6.borrow(), (0_i64)) { None => V::int(rt.sub((0_i64), (3_i64), At(0, 17321, 17323))?), Some(value) => { let s9 = value; V::int(s9) } }; items.push(item); V::list(items) });
}

fn xsh_70_error_make(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(70);
return Ok(error_value("Case", "Case", "Failed", vec![("message", V::str(s1)), ("code", V::int(s0))]));
}

fn xsh_71_case_error_raised(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(71);
return Err::<i64, Exit>({ let error = { let a0 = rt.add(s0, (1_i64), At(0, 17486, 17491))?; let a1 = s1; rt.enter_call(70); let result = xsh_70_error_make(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 70, At(0, 17475, 17498))) }?; raise_value(error) });
}

fn xsh_72_case_error_branch(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(72);
if (s0 < (0_i64)) { return Err::<i64, Exit>({ let s3 = V::str(s1); { let s4 = s0; raise("Case", "Case", "Failed", vec![("message", s3), ("code", V::int(s4))]) } });
 } else { return Ok::<i64, Exit>(rt.mul(s0, (2_i64), At(0, 17628, 17633))?);
 }
unreachable!("a body without a value")
}

fn xsh_73_case_error_fallback(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(73);
let mut s3 = match { let a0 = s0; let a1 = s1; rt.enter_call(71); let result = xsh_71_case_error_raised(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 71, At(0, 17707, 17733))) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; rt.sub((0_i64), (7_i64), At(0, 17737, 17739))? } };
let mut s4 = match { let a0 = s0; let a1 = s1; rt.enter_call(72); let result = xsh_72_case_error_branch(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 72, At(0, 17755, 17781))) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; rt.sub((0_i64), (9_i64), At(0, 17785, 17787))? } };
return Ok(rt.add(s3, s4, At(0, 17790, 17804))?);
}

fn xsh_74_case_discard_comp(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(74);
let len1 = (s1.len() as i64);
let mut s3 = { let mut items: Vec<i64> = Vec::new(); { let start = (0_i64); let end = (6_i64); let range = rt.range(start, end, At(0, 17897, 17905))?; for _ in range { rt.poll(At(0, 17888, 17905))?; let item = V::int(s0); items.push(item.borrow().int()); } } rt.int_list(items) };
let mut s4 = { let mut items: Vec<i64> = Vec::new(); { let bytes = image.constants[35].borrow(); for _ in bytes.bytes() { rt.poll(At(0, 17942, 17963))?; let item = V::int(len1); items.push(item.borrow().int()); } } rt.int_list(items) };
let mut s6 = { let mut items: Vec<i64> = Vec::new(); { let start = (0_i64); let end = (10_i64); let range = rt.range(start, end, At(0, 18002, 18011))?; for value in range { rt.poll(At(0, 17989, 18011))?; let mut s5 = value; if (rt.rem(s5, (2_i64), At(0, 18015, 18024))? == (1_i64)) { let item = V::int(s5); items.push(item.borrow().int()); } } } rt.int_list(items) };
let mut s8 = { let mut items: Vec<i64> = Vec::new(); { let list = image.constants[42].borrow(); let mut position = 0; while let Some(value) = list.get_int(position) { rt.poll(At(0, 18052, 18074))?; position += 1; let mut s7 = value; let item = V::int(s7); items.push(item.borrow().int()); } } rt.int_list(items) };
return Ok(V::list(vec![s3, s4, s6, s8]));
}

fn xsh_75_case_bytes_module(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(75);
let mut s3 = V::bytes(s1.as_bytes());
let mut s4 = rt.bytes_concat((V::list(vec![s3.clone(), image.constants[43].clone(), V::bytes("xy".as_bytes())])).borrow(), At(0, 18237, 18291))?;
let mut s5 = match rt.bytes_zero(rt.add(s0, (2_i64), At(0, 18317, 18322))?, At(0, 18306, 18323)) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 18306, 18324))) };
let mut s6 = match rt.bytes_from_ints((V::list(vec![V::int((65_i64)), V::int((66_i64)), V::int(s0), V::int((255_i64))])).borrow(), At(0, 18338, 18371)) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 18338, 18372))) };
let mut s8 = match rt.bytes_with(s4.borrow(), (1_i64), image.constants[44].borrow(), At(0, 18389, 18423)) { None => image.constants[38].clone(), Some(value) => { let s7 = value; s7.clone() } };
let mut s10 = match rt.bytes_with(s4.borrow(), (100_i64), image.constants[44].borrow(), At(0, 18450, 18486)) { None => image.constants[45].clone(), Some(value) => { let s9 = value; s9.clone() } };
return Ok::<V, Exit>({ let mut items = Vec::with_capacity(10); let item = V::int(s3.borrow().bytes_count()); items.push(item); let item = V::int(s4.borrow().bytes_count()); items.push(item); let item = V::int(s5.borrow().bytes_count()); items.push(item); let item = V::int(s6.borrow().bytes_count()); items.push(item); let item = V::int(s8.borrow().bytes_count()); items.push(item); let item = V::int(s10.borrow().bytes_count()); items.push(item); let item = match rt.byte_at(s8.borrow(), (0_i64)) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 18617, 18619))?), Some(value) => { let s11 = value; V::int(s11) } }; items.push(item); let item = match rt.byte_at(s8.borrow(), (1_i64)) { None => V::int(rt.sub((0_i64), (2_i64), At(0, 18643, 18645))?), Some(value) => { let s12 = value; V::int(s12) } }; items.push(item); let item = match rt.byte_at(s8.borrow(), (2_i64)) { None => V::int(rt.sub((0_i64), (3_i64), At(0, 18669, 18671))?), Some(value) => { let s13 = value; V::int(s13) } }; items.push(item); let item = match rt.byte_at(s6.borrow(), (2_i64)) { None => V::int(rt.sub((0_i64), (4_i64), At(0, 18692, 18694))?), Some(value) => { let s14 = value; V::int(s14) } }; items.push(item); V::list(items) });
}

fn xsh_76_case_bytes_module_errors(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(76);
let len1 = (s1.len() as i64);
let mut s3 = match rt.bytes_zero(rt.sub(s0, len1, At(0, 18797, 18816))?, At(0, 18786, 18817)) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[46].clone() } };
let mut s4 = match rt.bytes_from_ints((V::list(vec![V::int(s0), V::int((256_i64))])).borrow(), At(0, 18842, 18867)) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[47].clone() } };
let mut s5 = match rt.bytes_from_ints((V::list(vec![V::int(s0), V::int(rt.sub((0_i64), (1_i64), At(0, 18917, 18919))?)])).borrow(), At(0, 18897, 18921)) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[48].clone() } };
let mut s6 = rt.bytes_concat(image.constants[49].borrow(), At(0, 18951, 18967))?;
return Ok(V::list(vec![V::int(s3.borrow().bytes_count()), V::int(s4.borrow().bytes_count()), V::int(s5.borrow().bytes_count()), V::int(s6.borrow().bytes_count())]));
}

fn xsh_77_frame_size_sum(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(77);
return Ok({ let subject = s0.to_owned(); if subject.borrow().is("Idle") { { (0_i64) } } else if subject.borrow().is("Payload") && subject.borrow().tag_arity() == 1 { let field2 = subject.borrow().tag_field(0, At(0, 0, 0))?; let mut s2 = field2.int(); { s2 } } else if subject.borrow().is("Note") && subject.borrow().tag_arity() == 2 { let field3 = subject.borrow().tag_field(0, At(0, 0, 0))?; let mut s3 = field3.int(); let field4 = subject.borrow().tag_field(1, At(0, 0, 0))?; let mut s4 = field4.to_owned(); { rt.add(s3, (s4.text().len() as i64), At(0, 19333, 19354))? } } else { unreachable!("a match that names every variant") } });
}

fn xsh_78_frame_rank(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(78);
return Ok({ let subject = s0.to_owned(); if subject.borrow().is("Idle") { { (0_i64) } } else if subject.borrow().is("Payload") && subject.borrow().tag_arity() == 1 && same(subject.borrow().tag_field(0, At(0, 0, 0))?, (V::int((1_i64))).borrow()) { { (11_i64) } } else if subject.borrow().is("Payload") && subject.borrow().tag_arity() == 1 { let field2 = subject.borrow().tag_field(0, At(0, 0, 0))?; let mut s2 = field2.int(); { s2 } } else if subject.borrow().is("Note") && subject.borrow().tag_arity() == 2 && same(subject.borrow().tag_field(0, At(0, 0, 0))?, (V::int((2_i64))).borrow()) && same(subject.borrow().tag_field(1, At(0, 0, 0))?, image.constants[50].borrow()) { { (20_i64) } } else if subject.borrow().is("Note") && subject.borrow().tag_arity() == 2 { let field3 = subject.borrow().tag_field(0, At(0, 0, 0))?; let mut s3 = field3.int(); { s3 } } else { unreachable!("a match that names every variant") } });
}

fn xsh_79_case_variant_patterns(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(79);
let mut s3 = image.constants[51].clone();
let mut s4 = { let f0 = V::int(rt.add(s0, (1_i64), At(0, 19642, 19647))?); rt.tag("Frame", "Payload", vec![f0]) };
let mut s5 = { let f0 = V::int(s0); let f1 = V::str(s1); rt.tag("Frame", "Note", vec![f0, f1]) };
let mut s6 = { let f0 = V::int((1_i64)); rt.tag("Frame", "Payload", vec![f0]) };
let mut s7 = { let f0 = V::int((2_i64)); let f1 = image.constants[50].clone(); rt.tag("Frame", "Note", vec![f0, f1]) };
return Ok({ let mut items = Vec::with_capacity(8); let item = V::int({ let a0 = s3.borrow(); rt.enter_call(77); let result = xsh_77_frame_size_sum(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 77, At(0, 19727, 19747))) }?); items.push(item); let item = V::int({ let a0 = s4.borrow(); rt.enter_call(77); let result = xsh_77_frame_size_sum(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 77, At(0, 19749, 19772))) }?); items.push(item); let item = V::int({ let a0 = s5.borrow(); rt.enter_call(77); let result = xsh_77_frame_size_sum(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 77, At(0, 19774, 19794))) }?); items.push(item); let item = V::int({ let a0 = s3.borrow(); rt.enter_call(78); let result = xsh_78_frame_rank(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 78, At(0, 19796, 19812))) }?); items.push(item); let item = V::int({ let a0 = s4.borrow(); rt.enter_call(78); let result = xsh_78_frame_rank(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 78, At(0, 19814, 19833))) }?); items.push(item); let item = V::int({ let a0 = s6.borrow(); rt.enter_call(78); let result = xsh_78_frame_rank(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 78, At(0, 19835, 19850))) }?); items.push(item); let item = V::int({ let a0 = s5.borrow(); rt.enter_call(78); let result = xsh_78_frame_rank(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 78, At(0, 19852, 19868))) }?); items.push(item); let item = V::int({ let a0 = s7.borrow(); rt.enter_call(78); let result = xsh_78_frame_rank(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 78, At(0, 19870, 19885))) }?); items.push(item); V::list(items) });
}

fn xsh_80_case_variant_fields(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(80);
let mut s3 = { let f0 = V::int(rt.add(s0, (1_i64), At(0, 19974, 19979))?); rt.tag("Frame", "Payload", vec![f0]) };
let mut s4 = { let f0 = V::int(rt.add(s0, (1_i64), At(0, 20002, 20007))?); rt.tag("Frame", "Payload", vec![f0]) };
let mut s5 = { let f0 = V::int(s0); rt.tag("Frame", "Payload", vec![f0]) };
let mut s6 = { let f0 = V::int(s0); let f1 = V::str(s1); rt.tag("Frame", "Note", vec![f0, f1]) };
let mut s7 = image.constants[52].clone();
return Ok({ let mut items = Vec::with_capacity(6); let item = V::bool(same(s3.borrow(), s4.borrow())); items.push(item); let item = V::bool(same(s3.borrow(), s5.borrow())); items.push(item); let item = V::bool(same(s3.borrow(), s7.borrow())); items.push(item); let item = V::bool(same(s7.borrow(), image.constants[53].borrow())); items.push(item); let item = V::bool(same(s6.borrow(), ({ let f0 = V::int(s0); let f1 = V::str(s1); rt.tag("Frame", "Note", vec![f0, f1]) }).borrow())); items.push(item); let item = V::bool(same(s6.borrow(), ({ let f0 = V::int(s0); let f1 = V::concat(&[s1, "!"]); rt.tag("Frame", "Note", vec![f0, f1]) }).borrow())); items.push(item); V::list(items) });
}

fn xsh_81_variant_helper(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(81);
return Ok(rt.add(rt.mul(s0, (2_i64), At(0, 20247, 20252))?, (1_i64), At(0, 20247, 20256))?);
}

fn xsh_82_case_variant_call(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(82);
let mut s3 = { let f0 = V::int({ let a0 = s0; rt.enter_call(81); let result = xsh_81_variant_helper(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 81, At(0, 20422, 20439))) }?); let f1 = V::str(s1); rt.tag("Frame", "Note", vec![f0, f1]) };
let mut s4 = { let f0 = V::int({ let a0 = rt.add(s0, (1_i64), At(0, 20486, 20491))?; rt.enter_call(81); let result = xsh_81_variant_helper(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 81, At(0, 20471, 20492))) }?); rt.tag("Frame", "Payload", vec![f0]) };
let mut s5 = image.constants[54].clone();
return Ok(V::list(vec![(if same(s3.borrow(), ({ let f0 = V::int(rt.add(rt.mul(s0, (2_i64), At(0, 20539, 20544))?, (1_i64), At(0, 20539, 20548))?); let f1 = V::str(s1); rt.tag("Frame", "Note", vec![f0, f1]) }).borrow()) { { V::int((1_i64)) } } else { { V::int((0_i64)) } }), (if same(s4.borrow(), ({ let f0 = V::int(rt.add(rt.mul(s0, (2_i64), At(0, 20596, 20601))?, (3_i64), At(0, 20596, 20605))?); rt.tag("Frame", "Payload", vec![f0]) }).borrow()) { { V::int((1_i64)) } } else { { V::int((0_i64)) } }), (if same(s5.borrow(), image.constants[55].borrow()) { { V::int((1_i64)) } } else { { V::int((0_i64)) } })]));
}

fn xsh_83_case_record_spread(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(83);
let mut s3 = { let f0 = image.constants[56].clone(); let f1 = V::int((1_i64)); let f2 = V::str(s1); let f3 = V::empty_list(); let f4 = V::null(); image.shape2.record([f2, f4, f3, f0, f1]) };
let mut s4 = { let base = s3.clone(); let mut record = rt.record_spread(base)?; let field = V::int(s0); record.field("start", field); let field = V::list(vec![V::int(s0)]); record.field("seen", field); record.finish()? };
let mut s5 = { let base = s4.clone(); let mut record = rt.record_spread(base)?; let field = V::concat(&[s1, "!"]); record.field("name", field); record.finish()? };
let mut s6 = { let base = s3.clone(); let mut record = rt.record_spread(base)?; let field = V::int((7_i64)); record.field("start", field); let field = V::int(rt.add(s0, (2_i64), At(0, 20899, 20904))?); record.field("start", field); record.finish()? };
return Ok(V::list(vec![s3, s4, s5, s6]));
}

fn xsh_84_case_const_spread(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(84);
let mut s3 = { let base = image.constants[57].clone(); let mut record = rt.record_spread(base)?; let field = V::str(s1); record.field("text", field); record.finish()? };
let mut s4 = { let base = s3.clone(); let mut record = rt.record_spread(base)?; let field = V::int(s0); record.field("next", field); record.finish()? };
return Ok(V::list(vec![s3, s4]));
}

fn xsh_85_pick_index(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(85);
if (s0 > (2_i64)) { return Ok((2_i64));
 } else { return Ok(s0);
 }
unreachable!("a body without a value")
}

fn xsh_86_pick_key(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(86);
if (s0 > (0_i64)) { return Ok(V::str(s1));
 } else { return Ok(image.constants[58].clone());
 }
unreachable!("a body without a value")
}

fn xsh_87_pick_bytes(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(87);
if (s0 > (1_i64)) { return Ok(image.constants[59].clone());
 } else { return Ok(image.constants[60].clone());
 }
unreachable!("a body without a value")
}

fn xsh_88_case_method_call_args(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(88);
let mut s3 = image.constants[61].clone();
let mut s4 = image.constants[62].clone();
let mut s5 = V::empty_list();
{ let item = match { let a0 = s3.borrow(); let a1 = { let a0 = s0; rt.enter_call(85); let result = xsh_85_pick_index(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 85, At(0, 21556, 21569))) }?; rt.list_get(a0, a1) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 21546, 21571))) }; rt.list_push(&mut s5, item); }
{ let item = match { let a1_value = { let a0 = s0; let a1 = s1; rt.enter_call(86); let result = xsh_86_pick_key(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 86, At(0, 21600, 21617))) }?; let a1 = a1_value.text(); image.constants[63].borrow().text_entry(a1) } { Some(value) => value.to_owned(), None => V::int(rt.sub((0_i64), (1_i64), At(0, 21622, 21624))?) }; rt.list_push(&mut s5, item); }
{ let item = { let subject = { let result = { let a0 = image.constants[64].borrow(); let a1_value = { let a0 = s0; let a1 = s1; rt.enter_call(86); let result = xsh_86_pick_key(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 86, At(0, 21665, 21682))) }?; let a1 = a1_value.text(); rt.text_map_get(a0, a1) }; rt.settle(result)? }; match subject.borrow().result_ok(false) { Some(value) => { let mut s6 = value; { V::int((s6.text().len() as i64)) } }, None => { { V::int(rt.sub((0_i64), (2_i64), At(0, 21712, 21714))?) } } } }; rt.list_push(&mut s5, item); }
{ let item = match { let a0 = s4.borrow(); let a1_value = { let a0 = s0; rt.enter_call(87); let result = xsh_87_pick_bytes(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 87, At(0, 21738, 21751))) }?; let a1 = a1_value.borrow(); let a2 = { let a0 = s0; rt.enter_call(85); let result = xsh_85_pick_index(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 85, At(0, 21760, 21773))) }?; rt.bytes_find(a0, a1, a2) } { None => V::int(rt.sub((0_i64), (3_i64), At(0, 21778, 21780))?), Some(value) => { let s10 = value; V::int(s10) } }; rt.list_push(&mut s5, item); }
{ let item = (if { let a0 = s4.borrow(); let a1_value = { let a0 = s0; rt.enter_call(87); let result = xsh_87_pick_bytes(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 87, At(0, 21812, 21825))) }?; let a1 = a1_value.borrow(); rt.bytes_starts_with(a0, a1) } { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); rt.list_push(&mut s5, item); }
{ let item = (if { let a0 = s4.borrow(); let a1_value = { let a0 = s0; rt.enter_call(87); let result = xsh_87_pick_bytes(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 87, At(0, 21873, 21886))) }?; let a1 = a1_value.borrow(); rt.bytes_ends_with(a0, a1) } { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); rt.list_push(&mut s5, item); }
{ let item = V::int((({ let a0 = s4.borrow(); rt.bytes_hex(a0) }).borrow().text().len() as i64)); rt.list_push(&mut s5, item); }
{ let item = V::int((({ let a0 = s1; let a1_value = { let a0 = s0; let a1 = s1; rt.enter_call(86); let result = xsh_86_pick_key(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 86, At(0, 21962, 21979))) }?; let a1 = a1_value.text(); let a2 = "XY"; rt.text_replace(a0, a1, a2) }).borrow().text().len() as i64)); rt.list_push(&mut s5, item); }
{ let item = match { let a0 = s1; let a1_value = { let a0 = s0; let a1 = s1; rt.enter_call(86); let result = xsh_86_pick_key(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 86, At(0, 22025, 22042))) }?; let a1 = a1_value.text(); let a2 = { let a0 = s0; rt.enter_call(85); let result = xsh_85_pick_index(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 85, At(0, 22051, 22064))) }?; rt.text_find(a0, a1, a2) } { None => V::int(rt.sub((0_i64), (4_i64), At(0, 22069, 22071))?), Some(value) => { let s17 = value; V::int(s17) } }; rt.list_push(&mut s5, item); }
return Ok::<V, Exit>(s5);
}

fn xsh_89_case_list_slice(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(89);
let mut s3 = (if (s0 < (0_i64)) { { image.constants[65].clone() } } else { { image.constants[66].clone() } });
let mut s4 = rt.slice_value(s3.borrow(), Some((1_i64)), Option::<i64>::None, At(0, 22318, 22328))?;
let mut s5 = rt.slice_value(s3.borrow(), Option::<i64>::None, Some((2_i64)), At(0, 22344, 22354))?;
let mut s6 = rt.slice_value(s3.borrow(), Some((1_i64)), Some((3_i64)), At(0, 22367, 22378))?;
let mut s7 = rt.slice_value(s3.borrow(), Some(rt.sub((0_i64), (2_i64), At(0, 22397, 22399))?), Option::<i64>::None, At(0, 22391, 22402))?;
let mut s8 = rt.slice_value((V::str(s1)).borrow(), Some((1_i64)), Option::<i64>::None, At(0, 22416, 22425))?;
let mut s9 = rt.slice_value(image.constants[66].borrow(), Some(s0), Some(rt.add(s0, (2_i64), At(0, 22456, 22461))?), At(0, 22440, 22462))?;
return Ok({ let mut items = Vec::with_capacity(10); let item = V::int(s4.borrow().list_int_count()); items.push(item); let item = V::int(s5.borrow().list_int_count()); items.push(item); let item = V::int(s6.borrow().list_int_count()); items.push(item); let item = V::int(s7.borrow().list_int_count()); items.push(item); let item = V::int((s8.text().len() as i64)); items.push(item); let item = V::int(s9.borrow().list_int_count()); items.push(item); let item = V::int(rt.list_int_at(s4.borrow(), (0_i64), At(0, 22548, 22559))?); items.push(item); let item = V::int(rt.list_int_at(s6.borrow(), (0_i64), At(0, 22561, 22567))?); items.push(item); let item = V::int(rt.list_int_at(s7.borrow(), (0_i64), At(0, 22569, 22575))?); items.push(item); let item = V::int(rt.list_int_at(s9.borrow(), (0_i64), At(0, 22577, 22585))?); items.push(item); V::list(items) });
}

fn xsh_90_case_bytes_loop_slice(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(90);
let len1 = (s1.len() as i64);
let mut s3 = image.constants[62].clone();
let mut s4 = (0_i64);
{ let bytes_value = rt.slice_value(s3.borrow(), Some(s0), Option::<i64>::None, At(0, 22794, 22803))?; let bytes = bytes_value.borrow(); for byte in bytes.bytes() { rt.poll(At(0, 22782, 22839))?; let mut s5 = *byte as i64; s4 = rt.add(rt.mul(s4, (31_i64), At(0, 22818, 22828))?, s5, At(0, 22818, 22835))?;
 } }
let mut s6 = (0_i64);
{ let bytes_value = rt.slice_value(s3.borrow(), Some((1_i64)), Some((3_i64)), At(0, 22867, 22877))?; let bytes = bytes_value.borrow(); for byte in bytes.bytes() { rt.poll(At(0, 22858, 22898))?; let mut s7 = *byte as i64; s6 = { let value = (1_i64); rt.add(s6, value, At(0, 22884, 22895))? };
 } }
let mut s8 = (if (s0 > (2_i64)) { { rt.slice_value(s3.borrow(), Some((2_i64)), Some((4_i64)), At(0, 22925, 22935))? } } else { { s3.clone() } });
let mut s9 = (0_i64);
{ let bytes = s8.borrow(); for byte in bytes.bytes() { rt.poll(At(0, 22977, 23044))?; let mut s10 = *byte as i64; s9 = { let value = rt.add(s10, len1, At(0, 23018, 23040))?; rt.add(s9, value, At(0, 23002, 23041))? };
 } }
let mut s11 = (0_i64);
{ let bytes_value = match rt.bytes_with(s3.borrow(), (1_i64), image.constants[67].borrow(), At(0, 23077, 23109)) { None => image.constants[68].clone(), Some(value) => { let s12 = value; s12.clone() } }; let bytes = bytes_value.borrow(); for byte in bytes.bytes() { rt.poll(At(0, 23065, 23155))?; let mut s13 = *byte as i64; s11 = rt.add(rt.mul(s11, (3_i64), At(0, 23133, 23144))?, s13, At(0, 23133, 23151))?;
 } }
return Ok(V::list(vec![V::int(s4), V::int(s6), V::int(s9), V::int(s11)]));
}

fn xsh_91_case_str_map(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(91);
let mut s3 = V::empty_map();
{ let key = s1; let value = V::bool(true); rt.text_map_store(&mut s3, key, value); }
{ let key = "fixed"; let value = V::bool((s0 > (1_i64))); rt.text_map_store(&mut s3, key, value); }
let mut s4 = (if rt.member((V::str(s1)).borrow(), s3.borrow(), At(0, 23399, 23413))? { { (1_i64) } } else { { (0_i64) } });
let mut s5 = (if rt.member(image.constants[69].borrow(), s3.borrow(), At(0, 23449, 23468))? { { (1_i64) } } else { { (0_i64) } });
let mut s6 = (if rt.member(image.constants[70].borrow(), s3.borrow(), At(0, 23503, 23520))? { { (1_i64) } } else { { (0_i64) } });
let mut s7 = V::empty_map();
{ let key = s1; let value = V::int(s0); rt.text_map_store(&mut s7, key, value); }
{ let key = "other"; let value = V::int(rt.add(s0, (1_i64), At(0, 23605, 23610))?); rt.text_map_store(&mut s7, key, value); }
let mut s8 = match s3.borrow().text_entry(s1) { Some(value) => value.bool(), None => false };
let mut s9 = match s7.borrow().text_entry(s1) { Some(value) => value.int(), None => rt.sub((0_i64), (1_i64), At(0, 23683, 23685))? };
let mut s10 = match s7.borrow().text_entry("other") { Some(value) => value.int(), None => rt.sub((0_i64), (1_i64), At(0, 23723, 23725))? };
let mut s11 = V::empty_map();
return Ok({ let mut items = Vec::with_capacity(10); let item = V::int(s4); items.push(item); let item = V::int(s5); items.push(item); let item = V::int(s6); items.push(item); let item = (if s8 { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); let item = V::int(s9); items.push(item); let item = V::int(s10); items.push(item); let item = V::int(s3.borrow().count()); items.push(item); let item = V::int(s7.borrow().count()); items.push(item); let item = (if (s3.borrow().count() == 0) { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); let item = (if (s11.borrow().count() == 0) { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); V::list(items) });
}

fn xsh_92_case_compound_stores(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(92);
let len1 = (s1.len() as i64);
let mut s3 = image.constants[71].clone();
{ let key = rt.rem(s0, (4_i64), At(0, 24120, 24125))?; let rhs = (5_i64); let old = rt.list_at(s3.borrow(), key, At(0, 24113, 24132))?.int(); let value = rt.add(old, rhs, At(0, 24113, 24132))?; rt.list_store(&mut s3, key, V::int(value), At(0, 24113, 24132))?; }
{ let key = (0_i64); let rhs = (1_i64); let old = rt.list_at(s3.borrow(), key, At(0, 24134, 24149))?.int(); let value = rt.sub(old, rhs, At(0, 24134, 24149))?; rt.list_store(&mut s3, key, V::int(value), At(0, 24134, 24149))?; }
{ let key = rt.rem(len1, (4_i64), At(0, 24158, 24177))?; let rhs = rt.mul(s0, (2_i64), At(0, 24182, 24187))?; let old = rt.list_at(s3.borrow(), key, At(0, 24151, 24188))?.int(); let value = rt.add(old, rhs, At(0, 24151, 24188))?; rt.list_store(&mut s3, key, V::int(value), At(0, 24151, 24188))?; }
let mut s4 = image.constants[72].clone();
{ let key = rt.rem(s0, (2_i64), At(0, 24239, 24244))?; let item = V::int(rt.add(s0, (7_i64), At(0, 24250, 24255))?); rt.list_row_push(&mut s4, key, item, At(0, 24232, 24257))?; }
{ let key = (0_i64); let rhs = image.constants[73].clone(); rt.list_row_extend(&mut s4, key, &rhs, At(0, 24259, 24279))?; }
{ let key = (1_i64); let item = V::int(len1); rt.list_row_push(&mut s4, key, item, At(0, 24281, 24312))?; }
return Ok({ let mut items = Vec::with_capacity(9); let item = V::int(rt.list_int_at(s3.borrow(), (0_i64), At(0, 24315, 24324))?); items.push(item); let item = V::int(rt.list_int_at(s3.borrow(), (1_i64), At(0, 24326, 24335))?); items.push(item); let item = V::int(rt.list_int_at(s3.borrow(), (2_i64), At(0, 24337, 24346))?); items.push(item); let item = V::int(rt.list_int_at(s3.borrow(), (3_i64), At(0, 24348, 24357))?); items.push(item); let item = V::int(rt.list_at(s4.borrow(), (0_i64), At(0, 24359, 24368))?.list_int_count()); items.push(item); let item = V::int(rt.list_at(s4.borrow(), (1_i64), At(0, 24376, 24385))?.list_int_count()); items.push(item); let item = V::int(rt.list_int_at(rt.list_at(s4.borrow(), rt.rem(s0, (2_i64), At(0, 24400, 24405))?, At(0, 24393, 24406))?, (0_i64), At(0, 24393, 24409))?); items.push(item); let item = V::int(rt.add(rt.list_int_at(rt.list_at(s4.borrow(), (0_i64), At(0, 24411, 24420))?, (0_i64), At(0, 24411, 24423))?, rt.list_int_at(rt.list_at(s4.borrow(), (0_i64), At(0, 24426, 24435))?, (1_i64), At(0, 24426, 24438))?, At(0, 24411, 24438))?); items.push(item); let item = V::int(rt.list_int_at(rt.list_at(s4.borrow(), (1_i64), At(0, 24440, 24449))?, rt.sub(rt.list_at(s4.borrow(), (1_i64), At(0, 24450, 24459))?.list_int_count(), (1_i64), At(0, 24450, 24469))?, At(0, 24440, 24470))?); items.push(item); V::list(items) });
}

fn xsh_93_case_str_methods(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(93);
let mut s3 = { let a0 = s1; rt.text_upper(a0) };
let mut s4 = { let a0_value = V::concat(&["  ", s1, "  "]); let a0 = a0_value.text(); rt.text_trim(a0) };
let mut s5 = { let a0_value = V::concat(&[s1, "  "]); let a0 = a0_value.text(); rt.text_trim_end(a0) };
let mut s6 = { let a0 = s1; let a1 = "a"; let a2 = "XY"; rt.text_translate(a0, a1, a2) };
let mut s7 = { let a0_value = V::concat(&[" ", s1, " a b "]); let a0 = a0_value.text(); rt.text_fields(a0, "") };
let mut s8 = { let a0_value = V::concat(&[s1, ",a,b"]); let a0 = a0_value.text(); let a1 = ","; rt.text_fields(a0, a1) };
let mut s9 = { let a0 = image.constants[74].borrow(); rt.map_keys(a0) };
let mut s10 = image.constants[75].clone();
let mut s11 = { let a0 = s10.borrow(); let a1 = image.constants[76].borrow(); rt.bytes_compare(a0, a1) };
let mut s12 = { let a0 = s10.borrow(); let a1 = image.constants[75].borrow(); rt.bytes_compare(a0, a1) };
let mut s13 = match present(rt.parse_int_decimal_result(s1, At(0, 25052, 25076))) { Some(value) => value.borrow().int(), None => rt.sub((0_i64), (1_i64), At(0, 25080, 25082))? };
let mut s14 = match present(rt.parse_int_decimal_result("42", At(0, 25098, 25122))) { Some(value) => value.borrow().int(), None => rt.sub((0_i64), (1_i64), At(0, 25126, 25128))? };
let mut s16 = { let subject = { let a0 = "ab"; let a1 = s0; rt.text_repeat(a0, a1) }; match subject.borrow().result_ok(false) { Some(value) => { let mut s15 = value; { (s15.text().len() as i64) } }, None => { { rt.sub((0_i64), (1_i64), At(0, 25199, 25201))? } } } };
let mut s17 = match { let a0 = " "; let a1 = s0; present(rt.text_repeat(a0, a1)) } { Some(value) => value, None => image.constants[24].clone() };
let mut s18 = match { let a0 = image.constants[77].borrow(); let a1 = s0; present(rt.bytes_repeat(a0, a1)) } { Some(value) => value, None => image.constants[68].clone() };
let mut s19 = (match { let a0 = image.constants[77].borrow(); let a1 = s0; rt.bytes_repeat_exit(a0, a1) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 25289, 25306))) }).borrow().bytes_count();
return Ok::<V, Exit>({ let mut items = Vec::with_capacity(20); let item = V::int((s3.text().len() as i64)); items.push(item); let item = V::int((s4.text().len() as i64)); items.push(item); let item = V::int((s5.text().len() as i64)); items.push(item); let item = V::int((s6.text().len() as i64)); items.push(item); let item = V::int(s7.borrow().list_count()); items.push(item); let item = V::int(s8.borrow().list_count()); items.push(item); let item = V::int(s9.borrow().list_count()); items.push(item); let item = V::int((rt.list_at(s9.borrow(), (0_i64), At(0, 25444, 25451))?.text().len() as i64)); items.push(item); let item = (if image.shape8.field(s11.borrow(), 1, At(0, 25467, 25481))?.bool() { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); let item = V::int(image.shape8.field(s11.borrow(), 0, At(0, 25500, 25513))?.int()); items.push(item); let item = V::int(image.shape8.field(s11.borrow(), 3, At(0, 25515, 25528))?.int()); items.push(item); let item = V::int(image.shape8.field(s11.borrow(), 2, At(0, 25530, 25543))?.int()); items.push(item); let item = V::int(image.shape8.field(s11.borrow(), 4, At(0, 25545, 25559))?.int()); items.push(item); let item = (if image.shape8.field(s12.borrow(), 1, At(0, 25564, 25574))?.bool() { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); let item = V::int(s13); items.push(item); let item = V::int(s14); items.push(item); let item = V::int(s16); items.push(item); let item = V::int((s17.text().len() as i64)); items.push(item); let item = V::int(s18.borrow().bytes_count()); items.push(item); let item = V::int(s19); items.push(item); V::list(items) });
}

fn xsh_94_pick_rel(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>, s1: i64) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(94);
{ let list = s0; let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(0, 25748, 25803))?; position += 1; let mut s3 = value; if (image.shape9.field(s3, 0, At(0, 25785, 25796))?.int() >= s1) { return Ok(s3.to_owned());
 }
 } }
return Ok(V::null());
}

fn xsh_95_case_utf8_nullmatch(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(95);
let mut s3 = V::bytes(s1.as_bytes());
let mut s5 = { let subject = { let a0 = s3.borrow(); rt.bytes_utf8(a0) }; match subject.borrow().result_ok(false) { Some(value) => { let mut s4 = value; { (s4.text().len() as i64) } }, None => { { rt.sub((0_i64), (1_i64), At(0, 26095, 26097))? } } } };
let mut s6 = count_chars((match { let a0 = s3.borrow(); rt.bytes_utf8_result(a0) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 26117, 26127))) }).borrow().text());
let mut s7 = match rt.bytes_from_ints((V::list(vec![V::int((255_i64)), V::int((254_i64)), V::int(rt.rem(s0, (128_i64), At(0, 26182, 26189))?)])).borrow(), At(0, 26155, 26191)) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 26155, 26192))) };
let mut s9 = { let subject = { let a0 = s7.borrow(); rt.bytes_utf8(a0) }; match subject.borrow().result_ok(false) { Some(value) => { let mut s8 = value; { (s8.text().len() as i64) } }, None => { { rt.sub((0_i64), (2_i64), At(0, 26260, 26262))? } } } };
let mut s10 = match { let a0 = s7.borrow(); rt.bytes_utf8_result(a0) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[1].clone() } };
let mut s11 = (({ let a0 = s7.borrow(); rt.bytes_decode_lossy(a0) }).borrow().text().len() as i64);
let mut s12 = image.constants[78].clone();
let mut s13 = { let a0 = s12.borrow(); let a1 = s0; rt.enter_call(94); let result = xsh_94_pick_rel(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 94, At(0, 26431, 26449))) }?;
let mut s15 = (if s13.borrow().is_null() { { rt.sub((0_i64), (3_i64), At(0, 26484, 26486))? } } else { { { let base = { let s14 = s13.clone(); s14.clone() }; let element = image.shape9.field(base.borrow(), 1, At(0, 26496, 26537))?.int(); element } } });
let mut s16 = { let a0 = image.constants[79].borrow(); let a1 = (1_i64); rt.enter_call(94); let result = xsh_94_pick_rel(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 94, At(0, 26552, 26592))) }?;
let mut s18 = (if s16.borrow().is_null() { { rt.sub((0_i64), (4_i64), At(0, 26623, 26625))? } } else { { { let base = { let s17 = s16.clone(); s17.clone() }; let element = image.shape9.field(base.borrow(), 1, At(0, 26635, 26674))?.int(); element } } });
return Ok::<V, Exit>({ let mut items = Vec::with_capacity(7); let item = V::int(s5); items.push(item); let item = V::int(s6); items.push(item); let item = V::int(s9); items.push(item); let item = V::int((s10.text().len() as i64)); items.push(item); let item = V::int(s11); items.push(item); let item = V::int(s15); items.push(item); let item = V::int(s18); items.push(item); V::list(items) });
}

fn xsh_96_case_pipelines(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(96);
let len1 = (s1.len() as i64);
let mut s3 = V::list(vec![{ let f0 = image.constants[80].clone(); let f1 = V::int((2_i64)); image.shape10.record([f1, f0]) }, { let f0 = image.constants[81].clone(); let f1 = V::int((1_i64)); image.shape10.record([f1, f0]) }, { let f0 = image.constants[82].clone(); let f1 = V::int(s0); image.shape10.record([f1, f0]) }]);
let mut s5 = { let mut pipeline = s3.clone(); pipeline = { let input = pipeline; let mut pairs: Vec<(V, V)> = Vec::new(); let mut position = 0_i64; let count = input.borrow().list_count(); while position < count { rt.poll(At(0, 27010, 27029))?; let value = input.borrow().get(position).expect("index in list"); let mut s4 = value.to_owned(); let key = V::int(image.shape10.field(s4.borrow(), 0, At(0, 27026, 27029))?.int()); pairs.push((key, value.to_owned())); position += 1; } rt.sort_pairs(&mut pairs, false, At(0, 27010, 27029))? }; pipeline };
let mut s7 = { let mut pipeline = s5.clone(); pipeline = { let input = pipeline; let mut pairs: Vec<(V, V)> = Vec::new(); let mut position = 0_i64; let count = input.borrow().list_count(); while position < count { rt.poll(At(0, 27044, 27068))?; let value = input.borrow().get(position).expect("index in list"); let mut s6 = value.to_owned(); let key = image.shape10.field(s6.borrow(), 1, At(0, 27063, 27068))?.to_owned(); pairs.push((key, value.to_owned())); position += 1; } rt.sort_pairs(&mut pairs, false, At(0, 27044, 27068))? }; pipeline };
let mut s8 = { let mut pipeline = image.constants[83].clone(); pipeline = { let input = pipeline; let mut pairs: Vec<(V, V)> = Vec::new(); let mut position = 0_i64; let count = input.borrow().list_count(); while position < count { rt.poll(At(0, 27083, 27102))?; let value = input.borrow().get(position).expect("index in list").to_owned(); pairs.push((value.to_owned(), value)); position += 1; } rt.sort_pairs(&mut pairs, false, At(0, 27083, 27102))? }; pipeline };
let mut s10 = { let mut pipeline = s3.clone(); pipeline = { let input = pipeline; let mut out = Vec::new(); let mut position = 0_i64; let count = input.borrow().list_count(); while position < count { rt.poll(At(0, 27116, 27138))?; let value = input.borrow().get(position).expect("index in list"); let mut s9 = value.to_owned(); if (image.shape10.field(s9.borrow(), 0, At(0, 27130, 27133))?.int() >= (2_i64)) { out.push(value.to_owned()); } position += 1; } V::list(out) }; pipeline };
let mut s12 = { let mut pipeline = image.constants[84].clone(); pipeline = { let input = pipeline; let mut pairs: Vec<(V, V)> = Vec::new(); let mut position = 0_i64; let count = input.borrow().list_count(); while position < count { rt.poll(At(0, 27155, 27202))?; let value = input.borrow().get(position).expect("index in list"); let mut s11 = value.int(); let key = V::int(image.shape10.field(rt.list_at(s3.borrow(), s11, At(0, 27186, 27197))?, 0, At(0, 27186, 27200))?.int()); pairs.push((key, value.to_owned())); position += 1; } rt.sort_pairs(&mut pairs, false, At(0, 27155, 27202))? }; pipeline };
let mut s14 = { let mut pipeline = image.constants[85].clone(); pipeline = { let input = pipeline; let mut out = Vec::new(); let mut position = 0_i64; let count = input.borrow().list_count(); while position < count { rt.poll(At(0, 27219, 27256))?; let value = input.borrow().get(position).expect("index in list"); let mut s13 = value.int(); if (s13 > (1_i64)) { out.push(value.to_owned()); } position += 1; } V::list(out) }; pipeline = { let input = pipeline; let mut pairs: Vec<(V, V)> = Vec::new(); let mut position = 0_i64; let count = input.borrow().list_count(); while position < count { rt.poll(At(0, 27219, 27256))?; let value = input.borrow().get(position).expect("index in list").to_owned(); pairs.push((value.to_owned(), value)); position += 1; } rt.sort_pairs(&mut pairs, false, At(0, 27219, 27256))? }; pipeline };
return Ok({ let mut items = Vec::with_capacity(14); let item = V::int(image.shape10.field(rt.list_at(s5.borrow(), (0_i64), At(0, 27260, 27270))?, 0, At(0, 27260, 27273))?.int()); items.push(item); let item = V::int(image.shape10.field(rt.list_at(s5.borrow(), (2_i64), At(0, 27275, 27285))?, 0, At(0, 27275, 27288))?.int()); items.push(item); let item = V::int(image.shape10.field(rt.list_at(s7.borrow(), (0_i64), At(0, 27290, 27298))?, 0, At(0, 27290, 27301))?.int()); items.push(item); let item = V::int(image.shape10.field(rt.list_at(s7.borrow(), (2_i64), At(0, 27303, 27311))?, 0, At(0, 27303, 27314))?.int()); items.push(item); let item = V::int(rt.list_int_at(s8.borrow(), (0_i64), At(0, 27316, 27324))?); items.push(item); let item = V::int(rt.list_int_at(s8.borrow(), (2_i64), At(0, 27326, 27334))?); items.push(item); let item = V::int(s10.borrow().list_count()); items.push(item); let item = V::int((image.shape10.field(rt.list_at(s10.borrow(), (0_i64), At(0, 27348, 27355))?, 1, At(0, 27348, 27360))?.text().len() as i64)); items.push(item); let item = V::int(rt.list_int_at(s12.borrow(), (0_i64), At(0, 27373, 27383))?); items.push(item); let item = V::int(rt.list_int_at(s12.borrow(), (1_i64), At(0, 27385, 27395))?); items.push(item); let item = V::int(rt.list_int_at(s12.borrow(), (2_i64), At(0, 27397, 27407))?); items.push(item); let item = V::int(rt.list_int_at(s14.borrow(), (0_i64), At(0, 27409, 27419))?); items.push(item); let item = V::int(s14.borrow().list_int_count()); items.push(item); let item = V::int(len1); items.push(item); V::list(items) });
}

fn xsh_97_problem_of(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(97);
if (s0 < (0_i64)) { return Err::<i64, Exit>(raise("Problem", "Problem", "Small", vec![("value", V::int(rt.sub((0_i64), s0, At(0, 27626, 27628))?)), ("message", image.constants[86].clone())]));
 } else if (s0 > (10_i64)) { return Err::<i64, Exit>(raise("Problem", "Problem", "Big", vec![("value", V::int(s0)), ("message", image.constants[37].clone())]));
 } else if (s0 == (5_i64)) { return Err::<i64, Exit>(raise("Problem", "Problem", "Plain", vec![("message", image.constants[87].clone())]));
 } else { return Ok::<i64, Exit>(rt.mul(s0, (2_i64), At(0, 27758, 27763))?);
 }
unreachable!("a body without a value")
}

fn xsh_98_problem_size(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(98);
return Ok({ let subject = s0.to_owned(); if subject.borrow().error_is("Problem", "Small") && subject.borrow().error_field("value").is_some() && subject.borrow().error_field("message").is_some() { let field2 = subject.borrow().error_field("value").expect("a checked error field"); let mut s2 = field2.borrow().int(); let field3 = subject.borrow().error_field("message").expect("a checked error field"); let mut s3 = field3; { rt.add(s2, (s3.text().len() as i64), At(0, 27889, 27913))? } } else if subject.borrow().error_is("Problem", "Big") && subject.borrow().error_field("value").is_some() && subject.borrow().error_field("message").is_some() { let field4 = subject.borrow().error_field("value").expect("a checked error field"); let mut s4 = field4.borrow().int(); let field5 = subject.borrow().error_field("message").expect("a checked error field"); let mut s5 = field5; { rt.add(rt.mul(s4, (10_i64), At(0, 27968, 27978))?, (s5.text().len() as i64), At(0, 27968, 27997))? } } else { { rt.sub((0_i64), (1_i64), At(0, 28010, 28012))? } } });
}

fn xsh_99_problem_result_size(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(99);
return Ok({ let subject = s0.to_owned(); if let Some(value) = subject.borrow().result_ok(false) { let mut s2 = value.borrow().int(); { s2 } } else if let Some(value) = subject.borrow().result_err(false) && value.borrow().error_is("Problem", "Small") && value.borrow().error_field("value").is_some() { let field3 = value.borrow().error_field("value").expect("a checked error field"); let mut s3 = field3.borrow().int(); { rt.mul(s3, (3_i64), At(0, 28162, 28171))? } } else if let Some(value) = subject.borrow().result_err(false) && value.borrow().error_is("Problem", "Big") && value.borrow().error_field("value").is_some() { let field4 = value.borrow().error_field("value").expect("a checked error field"); let mut s4 = field4.borrow().int(); { rt.mul(s4, (2_i64), At(0, 28208, 28217))? } } else if subject.borrow().result_err(false).is_some() { { rt.sub((0_i64), (7_i64), At(0, 28232, 28234))? } } else { unreachable!("a match that names every variant") } });
}

fn xsh_100_problem_text(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(100);
let mut s3 = { let base = s0.to_owned(); let element = rt.error_value_field(base.borrow(), "message", At(0, 28315, 28330))?.to_owned(); element };
let mut s4 = { let mut text = String::new(); text.push_str(({ let base = s0.to_owned(); let element = rt.error_value_field(base.borrow(), "message", At(0, 28348, 28363))?.to_owned(); element }).borrow().text()); text.push_str(s1); V::string(text) };
return Ok(rt.add((s3.text().len() as i64), (s4.text().len() as i64), At(0, 28375, 28412))?);
}

fn xsh_101_case_error_patterns(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(101);
let mut s5 = { let s3 = rt.add(s0, (1_i64), At(0, 28642, 28647))?; { let s4 = V::str(s1); error_value("Problem", "Problem", "Small", vec![("value", V::int(s3)), ("message", s4.clone())]) } };
let mut s8 = { let s6 = s0; { let s7 = image.constants[80].clone(); error_value("Problem", "Problem", "Big", vec![("value", V::int(s6)), ("message", s7.clone())]) } };
let mut s9 = error_value("Problem", "Problem", "Plain", vec![("message", image.constants[88].clone())]);
let mut s10 = { let result = Err::<V, Exit>(raise("Problem", "Problem", "Small", vec![("value", V::int(rt.add(s0, (2_i64), At(0, 28803, 28808))?)), ("message", image.constants[89].clone())])); rt.settle(result)? };
return Ok({ let mut items = Vec::with_capacity(10); let item = V::int({ let a0 = s5.borrow(); rt.enter_call(98); let result = xsh_98_problem_size(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 98, At(0, 28828, 28847))) }?); items.push(item); let item = V::int({ let a0 = s8.borrow(); rt.enter_call(98); let result = xsh_98_problem_size(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 98, At(0, 28849, 28866))) }?); items.push(item); let item = V::int({ let a0 = s9.borrow(); rt.enter_call(98); let result = xsh_98_problem_size(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 98, At(0, 28868, 28887))) }?); items.push(item); let item = V::int({ let a0 = { let result = { let a0 = s0; rt.enter_call(97); let result = xsh_97_problem_of(rt, image, a0); result.map_err(|exit| rt.left(exit, 97, At(0, 28909, 28922))) }.map(V::int); rt.settle(result)? }; rt.enter_call(99); let result = xsh_99_problem_result_size(rt, image, a0.borrow()); result.map_err(|exit| rt.escaped(exit, 99, At(0, 28889, 28923))) }?); items.push(item); let item = V::int({ let a0 = { let result = { let a0 = rt.add(s0, (100_i64), At(0, 28956, 28963))?; rt.enter_call(97); let result = xsh_97_problem_of(rt, image, a0); result.map_err(|exit| rt.left(exit, 97, At(0, 28945, 28964))) }.map(V::int); rt.settle(result)? }; rt.enter_call(99); let result = xsh_99_problem_result_size(rt, image, a0.borrow()); result.map_err(|exit| rt.escaped(exit, 99, At(0, 28925, 28965))) }?); items.push(item); let item = V::int({ let a0 = { let result = { let a0 = (5_i64); rt.enter_call(97); let result = xsh_97_problem_of(rt, image, a0); result.map_err(|exit| rt.left(exit, 97, At(0, 28987, 29000))) }.map(V::int); rt.settle(result)? }; rt.enter_call(99); let result = xsh_99_problem_result_size(rt, image, a0.borrow()); result.map_err(|exit| rt.escaped(exit, 99, At(0, 28967, 29001))) }?); items.push(item); let item = V::int({ let a0 = { let result = Ok::<V, Exit>(V::int(s0)); rt.settle(result)? }; rt.enter_call(99); let result = xsh_99_problem_result_size(rt, image, a0.borrow()); result.map_err(|exit| rt.escaped(exit, 99, At(0, 29003, 29029))) }?); items.push(item); let item = V::int({ let a0 = s10.borrow(); rt.enter_call(99); let result = xsh_99_problem_result_size(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 99, At(0, 29031, 29059))) }?); items.push(item); let item = V::int({ let a0 = s5.borrow(); let a1 = "!"; rt.enter_call(100); let result = xsh_100_problem_text(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 100, At(0, 29061, 29085))) }?); items.push(item); let item = V::int({ let a0 = s8.borrow(); let a1 = ""; rt.enter_call(100); let result = xsh_100_problem_text(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 100, At(0, 29087, 29108))) }?); items.push(item); V::list(items) });
}

fn xsh_102_case_path_stores(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(102);
let mut s3 = V::list(vec![{ let f0 = V::int((1_i64)); let f1 = V::str(s1); let f2 = V::empty_list(); image.shape11.record([f2, f1, f0]) }, { let f0 = V::int((2_i64)); let f1 = image.constants[80].clone(); let f2 = image.constants[90].clone(); image.shape11.record([f2, f1, f0]) }]);
{ let key = (1_i64); let value = V::int(rt.add(s0, (10_i64), At(0, 29406, 29412))?); image.shape11.element_store(&mut s3, key, 2, value, At(0, 29389, 29413))?; }
{ let key = (0_i64); let rhs = (1_i64); let mut record = rt.list_at(s3.borrow(), key, At(0, 29415, 29435))?.to_owned(); let old = image.shape11.field(record.borrow(), 2, At(0, 29415, 29435))?.int(); let value = rt.add(old, rhs, At(0, 29415, 29435))?; image.shape11.store(&mut record, 2, V::int(value), At(0, 29415, 29435))?; rt.list_store(&mut s3, key, record, At(0, 29415, 29435))?; }
{ let key = (0_i64); let value = { let mut text = String::new(); text.push_str(s1); text.push_str("!"); V::string(text) }; image.shape11.element_store(&mut s3, key, 1, value, At(0, 29437, 29464))?; }
{ let key = rt.rem(s0, (2_i64), At(0, 29472, 29477))?; let item = V::int(s0); image.shape11.element_push(&mut s3, key, 0, item, At(0, 29466, 29492))?; }
{ let key = (1_i64); let rhs = image.constants[91].clone(); image.shape11.element_extend(&mut s3, key, 0, &rhs, At(0, 29494, 29519))?; }
let mut s4 = image.constants[92].clone();
{ let outer = (0_i64); let inner = (1_i64); let value = V::bool(true); rt.list_row_store(&mut s4, outer, inner, value, At(0, 29566, 29584))?; }
{ let outer = (1_i64); let inner = (1_i64); let value = V::bool(false); rt.list_row_store(&mut s4, outer, inner, value, At(0, 29586, 29605))?; }
return Ok({ let mut items = Vec::with_capacity(8); let item = V::int(image.shape11.field(rt.list_at(s3.borrow(), (0_i64), At(0, 29608, 29616))?, 2, At(0, 29608, 29622))?.int()); items.push(item); let item = V::int(image.shape11.field(rt.list_at(s3.borrow(), (1_i64), At(0, 29624, 29632))?, 2, At(0, 29624, 29638))?.int()); items.push(item); let item = V::int((image.shape11.field(rt.list_at(s3.borrow(), (0_i64), At(0, 29640, 29648))?, 1, At(0, 29640, 29653))?.text().len() as i64)); items.push(item); let item = V::int((image.shape11.field(rt.list_at(s3.borrow(), (1_i64), At(0, 29666, 29674))?, 1, At(0, 29666, 29679))?.text().len() as i64)); items.push(item); let item = V::int(image.shape11.field(rt.list_at(s3.borrow(), (0_i64), At(0, 29692, 29700))?, 0, At(0, 29692, 29706))?.list_int_count()); items.push(item); let item = V::int(image.shape11.field(rt.list_at(s3.borrow(), (1_i64), At(0, 29714, 29722))?, 0, At(0, 29714, 29728))?.list_int_count()); items.push(item); let item = (if rt.list_at(rt.list_at(s4.borrow(), (0_i64), At(0, 29739, 29746))?, (1_i64), At(0, 29739, 29749))?.bool() { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); let item = (if rt.list_at(rt.list_at(s4.borrow(), (1_i64), At(0, 29771, 29778))?, (1_i64), At(0, 29771, 29781))?.bool() { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); V::list(items) });
}

fn xsh_103_tag_name(rt: &mut Runtime<'_>, image: &Image, s0: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(103);
return Ok({ let subject = V::str(s0); match subject.borrow().text() { "b" => { image.constants[93].clone() }, "c" => { image.constants[94].clone() }, "x" => { image.constants[95].clone() }, _ => { image.constants[24].clone() } } });
}

fn xsh_104_code_of(rt: &mut Runtime<'_>, image: &Image, s0: &str, s1: i64) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(104);
return Ok({ let subject = V::str(s0); match subject.borrow().text() { "big" => { rt.mul(s1, (10_i64), At(0, 30096, 30102))? }, "five" => { rt.sub((0_i64), (5_i64), At(0, 30117, 30119))? }, "small" => { s1 }, _ => { rt.sub((0_i64), (1_i64), At(0, 30132, 30134))? } } });
}

fn xsh_105_case_str_match(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(105);
let mut s3 = { let a0 = rt.slice_value((V::str(s1)).borrow(), Some((0_i64)), Some((1_i64)), At(0, 30218, 30228))?; rt.enter_call(103); let result = xsh_103_tag_name(rt, image, a0.text()); result.map_err(|exit| rt.escaped(exit, 103, At(0, 30209, 30229))) }?;
let mut s4 = { let subject = V::str(s1); match subject.borrow().text() { "ab" => { (1_i64) }, "xyz" => { (2_i64) }, _ => { (3_i64) } } };
let mut s5 = (0_i64);
{ let list = rt.split(s1, ","); let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(0, 30310, 30447))?; position += 1; let mut s6 = value; { let subject = s6.to_owned(); match subject.borrow().text() { "a" => { s5 = { let value = s0; rt.add(s5, value, At(0, 30372, 30383))? };
 }, "b" => { s5 = { let value = rt.mul(s0, (2_i64), At(0, 30405, 30410))?; rt.add(s5, value, At(0, 30396, 30411))? };
 }, _ => { s5 = { let value = (100_i64); rt.add(s5, value, At(0, 30425, 30438))? };
 } } }
 } }
return Ok({ let mut items = Vec::with_capacity(7); let item = V::int((s3.text().len() as i64)); items.push(item); let item = V::int(s4); items.push(item); let item = V::int(s5); items.push(item); let item = V::int({ let a0 = "big"; let a1 = s0; rt.enter_call(104); let result = xsh_104_code_of(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 104, At(0, 30482, 30499))) }?); items.push(item); let item = V::int({ let a0 = "five"; let a1 = s0; rt.enter_call(104); let result = xsh_104_code_of(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 104, At(0, 30501, 30519))) }?); items.push(item); let item = V::int({ let a0 = s1; let a1 = s0; rt.enter_call(104); let result = xsh_104_code_of(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 104, At(0, 30521, 30537))) }?); items.push(item); let item = V::int((({ let a0 = rt.slice_value((V::str(s1)).borrow(), Some((0_i64)), Some((1_i64)), At(0, 30548, 30558))?; rt.enter_call(103); let result = xsh_103_tag_name(rt, image, a0.text()); result.map_err(|exit| rt.escaped(exit, 103, At(0, 30539, 30559))) }?).borrow().text().len() as i64)); items.push(item); V::list(items) });
}

fn xsh_106_find_limit(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: i64) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(106);
let mut s3 = (0_i64);
let mut s4 = (0_i64);
loop { rt.poll(At(0, 30722, 30838))?; s4 = { let value = (1_i64); rt.add(s4, value, At(0, 30733, 30743))? };
if (rt.rem(s4, (3_i64), At(0, 30761, 30769))? == (0_i64)) { continue;
 }
s3 = { let value = s4; rt.add(s3, value, At(0, 30779, 30793))? };
if ((s3 > s0) || (s4 >= s1)) { break;
 }
 }
return Ok(rt.add(s3, s4, At(0, 30841, 30853))?);
}

fn xsh_107_count_bytes(rt: &mut Runtime<'_>, image: &Image, s0: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(107);
let mut s2 = (0_i64);
let mut s3 = (0_i64);
loop { rt.poll(At(0, 30928, 31054))?; let mut s4 = V::optional(byte_at(s0, s3));
if s4.borrow().is_null() { break;
 }
s3 = { let value = (1_i64); rt.add(s3, value, At(0, 30998, 31009))? };
if ((s4.clone()).borrow().int() == (32_i64)) { continue;
 }
s2 = { let value = (1_i64); rt.add(s2, value, At(0, 31040, 31051))? };
 }
return Ok(rt.add(rt.mul(s2, (100_i64), At(0, 31057, 31068))?, s3, At(0, 31057, 31076))?);
}

fn xsh_108_early(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(108);
let mut s2 = (0_i64);
let mut s3 = (0_i64);
loop { rt.poll(At(0, 31150, 31314))?; s2 = { let value = rt.add(s0, (1_i64), At(0, 31170, 31175))?; rt.add(s2, value, At(0, 31161, 31176))? };
s3 = { let value = (1_i64); rt.add(s3, value, At(0, 31180, 31191))? };
if (s2 > (7_i64)) { return Ok::<i64, Exit>(rt.add(s2, s3, At(0, 31205, 31218))?);
 }
if (s3 > (100_i64)) { return Err::<i64, Exit>({ let s4 = image.constants[96].clone(); { let s5 = s3; raise("Case", "Case", "Failed", vec![("message", s4), ("code", V::int(s5))]) } });
 }
 }
unreachable!("a body without a value")
}

fn xsh_109_case_loops(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(109);
return Ok(V::list(vec![V::int({ let a0 = s0; let a1 = (10_i64); rt.enter_call(106); let result = xsh_106_find_limit(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 106, At(0, 31371, 31388))) }?), V::int({ let a0 = s1; rt.enter_call(107); let result = xsh_107_count_bytes(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 107, At(0, 31390, 31407))) }?), match { let a0 = s0; rt.enter_call(108); let result = xsh_108_early(rt, image, a0); result.map_err(|exit| rt.left(exit, 108, At(0, 31409, 31417))) }.map(V::int) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; V::int(rt.sub((0_i64), (1_i64), At(0, 31421, 31423))?) } }]));
}

fn xsh_110_case_list_concat(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(110);
let mut s3 = V::list(vec![V::int(s0), V::int(rt.add(s0, (1_i64), At(0, 31582, 31587))?)]);
let mut s4 = { let mut items: Vec<i64> = Vec::new(); { let start = (0_i64); let end = (3_i64); let range = rt.range(start, end, At(0, 31616, 31624))?; for _ in range { rt.poll(At(0, 31607, 31624))?; let item = V::int(rt.sub((0_i64), s0, At(0, 31604, 31606))?); items.push(item.borrow().int()); } } rt.int_list(items) };
let mut s5 = rt.list_concat(s3.clone(), s4.borrow());
let mut s6 = V::list(vec![V::int(rt.mul(s0, (2_i64), At(0, 31669, 31674))?)]);
let mut s7 = rt.list_concat(s6.clone(), s5.borrow());
let mut s8 = image.constants[97].clone();
{ let list = V::list(vec![V::str(s1), image.constants[80].clone()]); let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(0, 31728, 31803))?; position += 1; let mut s9 = value; let mut s10 = V::list(vec![{ let a0 = s9.text(); rt.text_upper(a0) }]);
s8 = rt.list_concat(s10.clone(), s8.borrow());
 } }
let mut s11 = (if (s0 > (1_i64)) { { s5.clone() } } else { { V::null() } });
let mut s12 = image.constants[98].clone();
let mut s14 = match present(s11.clone()) { None => { let mut items: Vec<i64> = Vec::new(); { let start = (0_i64); let end = (2_i64); let range = rt.range(start, end, At(0, 31923, 31931))?; for _ in range { rt.poll(At(0, 31914, 31931))?; let item = V::int(rt.sub((0_i64), (1_i64), At(0, 31911, 31913))?); items.push(item.borrow().int()); } } rt.int_list(items) }, Some(value) => { let s13 = value; s13.clone() } };
let mut s15 = rt.list_concat(s14.clone(), s12.borrow());
return Ok({ let mut items = Vec::with_capacity(8); let item = V::int(s5.borrow().list_int_count()); items.push(item); let item = V::int(rt.list_int_at(s7.borrow(), (0_i64), At(0, 31977, 31986))?); items.push(item); let item = V::int(rt.list_int_at(s7.borrow(), (1_i64), At(0, 31988, 31997))?); items.push(item); let item = V::int((rt.list_at(s8.borrow(), (0_i64), At(0, 31999, 32007))?.text().len() as i64)); items.push(item); let item = V::int((rt.list_at(s8.borrow(), (2_i64), At(0, 32020, 32028))?.text().len() as i64)); items.push(item); let item = V::int(s15.borrow().list_int_count()); items.push(item); let item = V::int(rt.list_int_at(s15.borrow(), (0_i64), At(0, 32055, 32064))?); items.push(item); let item = V::int(rt.from_end(s15.borrow(), 1, At(0, 32066, 32076))?.int()); items.push(item); V::list(items) });
}

fn xsh_111_case_const_tags(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(111);
let len1 = (s1.len() as i64);
let mut s3 = (if (s0 > (0_i64)) { { image.constants[99].clone() } } else { { rt.list_at(image.constants[100].borrow(), rt.rem(len1, (2_i64), At(0, 32201, 32220))?, At(0, 32189, 32221))?.to_owned() } });
let mut s4 = (if same(s3.borrow(), image.constants[101].borrow()) { { image.constants[11].clone() } } else { { image.constants[102].clone() } });
return Ok(V::list(vec![{ let a0 = image.constants[103].borrow(); rt.enter_call(27); let result = xsh_27_size_name(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 27, At(0, 32292, 32314))) }?, { let a0 = s3.borrow(); rt.enter_call(27); let result = xsh_27_size_name(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 27, At(0, 32316, 32333))) }?, s4]));
}

fn xsh_112_byte_shift(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: i64) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(112);
return Ok((rt.word_shr(s0, rt.mul(s1, (8_i64), At(0, 32410, 32419))?, At(0, 32395, 32420))? & (255_i64)));
}

fn xsh_113_byte_width(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(113);
if (s0 < (0_i64)) { return Ok((1_i64));
 } else { return Ok((2_i64));
 }
unreachable!("a body without a value")
}

fn xsh_114_case_bytes_computed(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(114);
let mut s4 = match { let a0 = { let mut items: Vec<i64> = Vec::new(); { let start = (0_i64); let end = (4_i64); let range = rt.range(start, end, At(0, 32729, 32737))?; for value in range { rt.poll(At(0, 32716, 32737))?; let mut s3 = value; let item = V::int({ let a0 = s0; let a1 = s3; rt.enter_call(112); let result = xsh_112_byte_shift(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 112, At(0, 32695, 32715))) }?); items.push(item.borrow().int()); } } rt.int_list(items) }; rt.bytes_from_ints(a0.borrow(), At(0, 32678, 32739)) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[68].clone() } };
let mut s6 = { let a0 = { let mut items = Vec::new(); { let start = (0_i64); let end = (2_i64); let range = rt.range(start, end, At(0, 32825, 32833))?; for value in range { rt.poll(At(0, 32812, 32833))?; let mut s5 = value; let item = match rt.bytes_pack_le(rt.add(s0, s5, At(0, 32790, 32799))?, (2_i64), At(0, 32776, 32803)) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[104].clone() } }; items.push(item); } } V::list(items) }; rt.bytes_concat(a0.borrow(), At(0, 32762, 32835))? };
let mut s7 = match { let a0 = { let left = { let a0 = s0; rt.enter_call(113); let result = xsh_113_byte_width(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 113, At(0, 32862, 32875))) }?; let right = (1_i64); rt.add(left, right, At(0, 32862, 32879))? }; rt.bytes_zero(a0, At(0, 32851, 32880)) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 32851, 32881))) };
let mut s9 = match { let a0 = s6.clone(); let a1 = { let left = { let a0 = s0; rt.enter_call(113); let result = xsh_113_byte_width(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 113, At(0, 32923, 32936))) }?; let right = (1_i64); rt.sub(left, right, At(0, 32923, 32940))? }; let a2 = match rt.bytes_pack_le((1_i64), (1_i64), At(0, 32942, 32961)) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[68].clone() } }; rt.bytes_with(a0.borrow(), a1, a2.borrow(), At(0, 32898, 32969)) } { None => image.constants[68].clone(), Some(value) => { let s8 = value; s8.clone() } };
let mut s11 = match { let a0 = s6.clone(); let a1 = { let a0 = s0; rt.enter_call(113); let result = xsh_113_byte_width(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 113, At(0, 33012, 33025))) }?; let a2 = { let a0 = s0; rt.enter_call(113); let result = xsh_113_byte_width(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 113, At(0, 33027, 33040))) }?; rt.bytes_read_le(a0.borrow(), a1, a2) } { None => rt.sub((0_i64), (1_i64), At(0, 33045, 33047))?, Some(value) => { let s10 = value; s10 } };
let mut s12 = (if (s1 == "") { { image.constants[36].clone() } } else { { image.constants[37].clone() } });
let mut s13 = match { let a0 = s0; let a1 = { let a0 = s0; rt.enter_call(113); let result = xsh_113_byte_width(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 113, At(0, 33140, 33153))) }?; let a2 = s12.clone(); rt.bytes_pack_signed(a0, a1, a2.text(), At(0, 33119, 33161)) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[68].clone() } };
return Ok::<V, Exit>({ let mut items = Vec::with_capacity(8); let item = V::int(s4.borrow().bytes_count()); items.push(item); let item = V::int(s6.borrow().bytes_count()); items.push(item); let item = V::int(s7.borrow().bytes_count()); items.push(item); let item = V::int(s9.borrow().bytes_count()); items.push(item); let item = V::int(s11); items.push(item); let item = V::int(s13.borrow().bytes_count()); items.push(item); let item = match rt.byte_at(s4.borrow(), (0_i64)) { None => V::int(rt.sub((0_i64), (2_i64), At(0, 33273, 33275))?), Some(value) => { let s14 = value; V::int(s14) } }; items.push(item); let item = match rt.byte_at(s9.borrow(), (1_i64)) { None => V::int(rt.sub((0_i64), (3_i64), At(0, 33299, 33301))?), Some(value) => { let s15 = value; V::int(s15) } }; items.push(item); V::list(items) });
}

fn xsh_115_case_result_patterns(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(115);
let mut s4 = { let subject = rt.parse_int_result(s1, At(0, 33511, 33527)); match subject.borrow().result_ok(false) { Some(value) => { let mut s3 = value.borrow().int(); { s3 } }, None => { { rt.sub((0_i64), (1_i64), At(0, 33545, 33547))? } } } };
let mut s6 = { let subject = { let result = { let endian = image.constants[36].clone(); rt.bytes_pack_signed(s0, (2_i64), endian.text(), At(0, 33583, 33616)) }; rt.settle(result)? }; match subject.borrow().result_ok(false) { Some(value) => { let mut s5 = value; { s5.borrow().bytes_count() } }, None => { { rt.sub((0_i64), (7_i64), At(0, 33639, 33641))? } } } };
let mut s7 = rt.sub((0_i64), (8_i64), At(0, 33660, 33662))?;
{ let subject = { let result = rt.bytes_from_ints((V::list(vec![V::int(s0), V::int((300_i64))])).borrow(), At(0, 33683, 33708)); rt.settle(result)? }; match subject.borrow().result_ok(false) { Some(value) => { let mut s8 = value; s7 = s8.borrow().bytes_count();
 }, None => {  } } }
let mut s10 = { let subject = { let result = rt.bytes_from_ints((V::list(vec![V::int(rt.add(s0, (1_i64), At(0, 33790, 33795))?), V::int((2_i64))])).borrow(), At(0, 33773, 33800)); rt.settle(result)? }; match subject.borrow().result_ok(false) { Some(value) => { let mut s9 = value; { s9.borrow().bytes_count() } }, None => { { rt.sub((0_i64), (9_i64), At(0, 33823, 33825))? } } } };
let mut s13 = match present(match rt.bytes_with(image.constants[105].borrow(), (1_i64), image.constants[67].borrow(), At(0, 33842, 33877)) { None => V::null(), Some(value) => { let s11 = value; V::optional(rt.byte_at(s11.borrow(), (1_i64))) } }) { None => rt.sub((0_i64), (10_i64), At(0, 33893, 33896))?, Some(value) => { let s12 = value.borrow().int(); s12 } };
return Ok::<V, Exit>({ let mut items = Vec::with_capacity(5); let item = V::int(s4); items.push(item); let item = V::int(s6); items.push(item); let item = V::int(s7); items.push(item); let item = V::int(s10); items.push(item); let item = V::int(s13); items.push(item); V::list(items) });
}

fn xsh_116_case_result_propagate(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(116);
let len1 = (s1.len() as i64);
return { let subject = { let result = rt.bytes_from_ints((V::list(vec![V::int(s0), V::int((200_i64))])).borrow(), At(0, 34032, 34057)); rt.settle(result)? }; if let Some(value) = subject.borrow().result_ok(false) { let mut s3 = value; { Ok::<V, Exit>(V::list(vec![V::int(s3.borrow().bytes_count()), V::int(len1)])) } } else if let Some(value) = subject.borrow().result_err(false) { let mut s4 = value; { Err::<V, Exit>({ let error = s4; raise_value(error) }) } } else { unreachable!("a match that names every variant") } };
}

fn xsh_117_case_result_statements(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(117);
let mut s5 = { let subject = { let result = { let endian = image.constants[36].clone(); rt.bytes_pack_signed(s0, (2_i64), endian.text(), At(0, 34244, 34277)) }; rt.settle(result)? }; match subject.borrow().result_ok(false) { Some(value) => { let mut s3 = value; { V::list(vec![V::int(s3.borrow().bytes_count()), match rt.byte_at(s3.borrow(), (0_i64)) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 34312, 34314))?), Some(value) => { let s4 = value; V::int(s4) } }]) } }, None => { { V::list(vec![V::int(rt.sub((0_i64), (1_i64), At(0, 34326, 34328))?)]) } } } };
{ let subject = rt.parse_int_result(s1, At(0, 34353, 34369)); match subject.borrow().result_ok(false) { Some(value) => { let mut s6 = value.borrow().int(); { let item = V::int(rt.mul(s6, (2_i64), At(0, 34384, 34393))?); rt.list_push(&mut s5, item); }
 }, None => { { let item = V::int(rt.sub((0_i64), (2_i64), At(0, 34418, 34420))?); rt.list_push(&mut s5, item); }
 } } }
{ let subject = V::int(s0); if same(subject.borrow(), (V::int((0_i64))).borrow()) { { let item = V::int((100_i64)); rt.list_push(&mut s5, item); }
 } else if same(subject.borrow(), (V::int((1_i64))).borrow()) { { let item = V::int((200_i64)); rt.list_push(&mut s5, item); }
 } else { { let item = V::int(rt.add((300_i64), s0, At(0, 34502, 34509))?); rt.list_push(&mut s5, item); }
 } }
return Ok(s5);
}

fn xsh_118_case_for_enumerate(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(118);
let mut s4 = { let mut items = Vec::new(); { let start = (0_i64); let end = (4_i64); let range = rt.range(start, end, At(0, 34669, 34677))?; for value in range { rt.poll(At(0, 34656, 34677))?; let mut s3 = value; let item = { let f0 = V::str(s1); let f1 = V::int(rt.add(s0, s3, At(0, 34645, 34654))?); image.shape10.record([f1, f0]) }; items.push(item); } } V::list(items) };
let mut s5 = V::list(vec![V::int(s0)]);
{ let list = s4.borrow(); let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(0, 34697, 34775))?; let mut s6 = position; position += 1; let mut s7 = value.to_owned(); { let item = V::int(rt.add(rt.mul(s6, image.shape10.field(s7.borrow(), 0, At(0, 34742, 34748))?.int(), At(0, 34734, 34748))?, (image.shape10.field(s7.borrow(), 1, At(0, 34751, 34759))?.text().len() as i64), At(0, 34734, 34770))?); rt.list_push(&mut s5, item); }
 } }
{ let list = image.constants[106].borrow(); let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(0, 34778, 34852))?; let mut s8 = position; position += 1; let mut s9 = value.to_owned(); { let item = V::int(rt.add(s8, (s9.text().len() as i64), At(0, 34824, 34847))?); rt.list_push(&mut s5, item); }
 } }
return Ok(s5);
}

fn xsh_119_case_for_enumerate_break(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(119);
let len1 = (s1.len() as i64);
let mut s3 = len1;
{ let list = V::list(vec![V::int(s0), V::int(rt.add(s0, (1_i64), At(0, 34976, 34981))?), V::int(rt.add(s0, (2_i64), At(0, 34983, 34988))?), V::int(rt.add(s0, (3_i64), At(0, 34990, 34995))?)]); let mut position = 0; while let Some(value) = list.borrow().get_int(position) { rt.poll(At(0, 34952, 35058))?; let mut s4 = position; position += 1; let mut s5 = value; if (s4 == (2_i64)) { continue;
 }
s3 = { let value = rt.mul(s4, s5, At(0, 35041, 35054))?; rt.add(s3, value, At(0, 35032, 35055))? };
 } }
{ let list = image.constants[107].borrow(); let mut position = 0; while let Some(value) = list.get_int(position) { rt.poll(At(0, 35061, 35152))?; let mut s6 = position; position += 1; let mut s7 = value; if (s6 == (1_i64)) { break;
 }
s3 = { let value = rt.add(s6, s7, At(0, 35135, 35148))?; rt.add(s3, value, At(0, 35126, 35149))? };
 } }
return Ok(s3);
}

fn xsh_120_case_for_map(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(120);
let len1 = (s1.len() as i64);
let mut s3 = V::list(vec![V::int(s0), V::int(len1)]);
{ let entries = rt.map_entries(image.constants[108].borrow()); for (key, value) in entries { rt.poll(At(0, 35251, 35335))?; let mut s4 = key; let mut s5 = value.borrow().int(); { let item = V::int(rt.add(rt.add(rt.mul((s4.text().len() as i64), (100_i64), At(0, 35298, 35318))?, s5, At(0, 35298, 35326))?, s0, At(0, 35298, 35330))?); rt.list_push(&mut s3, item); }
 } }
{ let entries = rt.map_entries(image.constants[109].borrow()); for (key, value) in entries { rt.poll(At(0, 35338, 35421))?; let mut s6 = key; let mut s7 = value.borrow().int(); { let item = V::int(rt.add(rt.mul(s7, (1000_i64), At(0, 35387, 35399))?, (s6.text().len() as i64), At(0, 35387, 35416))?); rt.list_push(&mut s3, item); }
 } }
{ let entries = rt.map_entries(image.constants[110].borrow()); for (key, value) in entries { rt.poll(At(0, 35424, 35493))?; let mut s8 = key;  { let item = V::int((s8.text().len() as i64)); rt.list_push(&mut s3, item); }
 } }
{ let entries = rt.map_entries(image.constants[111].borrow()); for (key, value) in entries { rt.poll(At(0, 35496, 35558))?;  let mut s9 = value.borrow().int(); { let item = V::int(s9); rt.list_push(&mut s3, item); }
 } }
return Ok(s3);
}

fn xsh_121_case_method_results(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(121);
let mut s3 = image.constants[61].clone();
let mut s4 = V::empty_list();
let mut s5 = image.constants[62].clone();
{ let item = (if { let a0 = s5.borrow(); let a1 = image.constants[75].borrow(); rt.bytes_starts_with(a0, a1) } { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); rt.list_push(&mut s4, item); }
{ let item = (if { let a0 = s5.borrow(); let a1 = image.constants[112].borrow(); rt.bytes_starts_with(a0, a1) } { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); rt.list_push(&mut s4, item); }
{ let item = (if { let a0 = s5.borrow(); let a1 = image.constants[112].borrow(); rt.bytes_ends_with(a0, a1) } { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); rt.list_push(&mut s4, item); }
{ let item = match { let a0 = s5.borrow(); let a1 = image.constants[59].borrow(); rt.bytes_find(a0, a1, 0_i64) } { None => V::int(rt.sub((0_i64), (1_i64), At(0, 35974, 35976))?), Some(value) => { let s6 = value; V::int(s6) } }; rt.list_push(&mut s4, item); }
{ let item = match { let a0 = s5.borrow(); let a1 = image.constants[59].borrow(); let a2 = (3_i64); rt.bytes_find(a0, a1, a2) } { None => V::int(rt.sub((0_i64), (1_i64), At(0, 36018, 36020))?), Some(value) => { let s10 = value; V::int(s10) } }; rt.list_push(&mut s4, item); }
{ let item = match { let a0 = s5.borrow(); let a1 = image.constants[113].borrow(); rt.bytes_find(a0, a1, 0_i64) } { None => V::int(rt.sub((0_i64), (1_i64), At(0, 36052, 36054))?), Some(value) => { let s11 = value; V::int(s11) } }; rt.list_push(&mut s4, item); }
{ let item = match { let a0 = s5.borrow(); let a1_value = V::bytes(s1.as_bytes()); let a1 = a1_value.borrow(); let a2 = s0; rt.bytes_find(a0, a1, a2) } { None => V::int(rt.sub((0_i64), (2_i64), At(0, 36112, 36114))?), Some(value) => { let s15 = value; V::int(s15) } }; rt.list_push(&mut s4, item); }
{ let item = { let subject = { let result = { let a0 = s3.borrow(); let a1 = s0; rt.list_get(a0, a1) }; rt.settle(result)? }; match subject.borrow().result_ok(false) { Some(value) => { let mut s16 = value.borrow().int(); { V::int(s16) } }, None => { { V::int(rt.sub((0_i64), (1_i64), At(0, 36175, 36177))?) } } } }; rt.list_push(&mut s4, item); }
{ let item = { let subject = { let result = { let a0 = s3.borrow(); let a1 = (2_i64); rt.list_get(a0, a1) }; rt.settle(result)? }; match subject.borrow().result_ok(false) { Some(value) => { let mut s17 = value.borrow().int(); { V::int(s17) } }, None => { { V::int(rt.sub((0_i64), (1_i64), At(0, 36240, 36242))?) } } } }; rt.list_push(&mut s4, item); }
{ let subject = { let result = { let a0 = s3.borrow(); let a1 = rt.add(s0, (1_i64), At(0, 36277, 36282))?; rt.list_get(a0, a1) }; rt.settle(result)? }; match subject.borrow().result_ok(false) { Some(value) => { let mut s18 = value.borrow().int(); { let item = V::int(s18); rt.list_push(&mut s4, item); }
 }, None => {  } } }
let mut s19 = match { let a0 = s3.borrow(); let a1 = (1_i64); rt.list_get(a0, a1) }.map(|value| value.borrow().int()) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 36318, 36331))) };
{ let item = V::int(s19); rt.list_push(&mut s4, item); }
let mut s20 = V::empty_map();
{ let key = (1_i64); let value = V::int((7_i64)); rt.int_map_store(&mut s20, key, value); }
{ let key = (2_i64); let value = V::int(s0); rt.int_map_store(&mut s20, key, value); }
{ let item = match image.constants[114].borrow().text_entry("a") { Some(value) => value.to_owned(), None => V::int(rt.sub((0_i64), (3_i64), At(0, 36450, 36452))?) }; rt.list_push(&mut s4, item); }
{ let item = { let subject = { let result = { let a0 = image.constants[115].borrow(); let a1 = "zz"; rt.text_map_get(a0, a1) }; rt.settle(result)? }; match subject.borrow().result_ok(false) { Some(value) => { let mut s21 = value.borrow().int(); { V::int(s21) } }, None => { { V::int(rt.sub((0_i64), (4_i64), At(0, 36523, 36525))?) } } } }; rt.list_push(&mut s4, item); }
{ let item = match { let a0 = s20.borrow(); let a1 = (2_i64); rt.int_map_get(a0, a1) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 36539, 36553))) }; rt.list_push(&mut s4, item); }
{ let item = { let subject = { let result = { let a0 = s20.borrow(); let a1 = (9_i64); rt.int_map_get(a0, a1) }; rt.settle(result)? }; match subject.borrow().result_ok(false) { Some(value) => { let mut s22 = value.borrow().int(); { V::int(s22) } }, None => { { V::int(rt.sub((0_i64), (5_i64), At(0, 36615, 36617))?) } } } }; rt.list_push(&mut s4, item); }
{ let item = V::int(((match { let a0 = image.constants[116].borrow(); let a1 = "ab"; rt.text_map_get(a0, a1) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 36631, 36646))) }).borrow().text().len() as i64)); rt.list_push(&mut s4, item); }
{ let item = match { let a0 = s1; let a1 = "a"; let a2 = s0; rt.text_find(a0, a1, a2) } { None => V::int(rt.sub((0_i64), (6_i64), At(0, 36698, 36700))?), Some(value) => { let s26 = value; V::int(s26) } }; rt.list_push(&mut s4, item); }
{ let item = match { let a0 = s1; let a1 = "a"; let a2 = (2_i64); rt.text_find(a0, a1, a2) } { None => V::int(rt.sub((0_i64), (6_i64), At(0, 36740, 36742))?), Some(value) => { let s30 = value; V::int(s30) } }; rt.list_push(&mut s4, item); }
{ let item = V::int((({ let a0 = s5.borrow(); rt.bytes_hex(a0) }).borrow().text().len() as i64)); rt.list_push(&mut s4, item); }
{ let item = V::int((({ let a0 = s1; let a1 = "a"; let a2 = "xy"; rt.text_replace(a0, a1, a2) }).borrow().text().len() as i64)); rt.list_push(&mut s4, item); }
return Ok::<V, Exit>(s4);
}

fn xsh_122_hybrid_countdown(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(122);
if (s0 < (1_i64)) { return Ok((0_i64));
 } else if (s0 > (17_i64)) { return Ok((17_i64));
 } else { return Ok({ let left = if rt.native_room() { { let a0 = rt.sub(s0, (1_i64), At(0, 37049, 37054))?; rt.enter_call(122); let result = xsh_122_hybrid_countdown(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 122, At(0, 37032, 37055))) } } else { { let a0 = V::int(rt.sub(s0, (1_i64), At(0, 37049, 37054))?); rt.enter_call(122); let result = rt.call_interpreted_deferred(122, FALLBACKS_122[0], vec![a0], At(0, 37032, 37055)); result.map(|value| value.borrow().int()) } }?; let right = (1_i64); rt.add(left, right, At(0, 37032, 37059))? });
 }
unreachable!("a body without a value")
}

fn xsh_123_case_hybrid_recursive(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(123);
let len1 = (s1.len() as i64);
return Ok({ let left = if rt.native_room() { { let a0 = (if (s0 > (20_i64)) { { (20_i64) } } else { { s0 } }); rt.enter_call(122); let result = xsh_122_hybrid_countdown(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 122, At(0, 37122, 37167))) } } else { { let a0 = V::int((if (s0 > (20_i64)) { { (20_i64) } } else { { s0 } })); rt.enter_call(122); let result = rt.call_interpreted_deferred(123, FALLBACKS_123[0], vec![a0], At(0, 37122, 37167)); result.map(|value| value.borrow().int()) } }?; let right = len1; rt.add(left, right, At(0, 37122, 37185))? });
}

fn xsh_125_case_hybrid_construct(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(125);
return Ok({ let left = { let left = { let a0 = V::str(s1); rt.enter_call(124); let result = rt.call_interpreted(BOUNDARIES_125[0], vec![a0], At(0, 37376, 37400)); result.map(|value| value.borrow().int()) }?; let right = (10_i64); rt.mul(left, right, At(0, 37376, 37405))? }; let right = s0; rt.add(left, right, At(0, 37376, 37409))? });
}

fn xsh_126_hybrid_forward(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(126);
return Ok({ let left = { let a0 = V::str(s1); rt.enter_call(124); let result = rt.call_interpreted(BOUNDARIES_126[0], vec![a0], At(0, 37463, 37487)); result.map(|value| value.borrow().int()) }?; let right = s0; rt.add(left, right, At(0, 37463, 37491))? });
}

fn xsh_127_case_hybrid_transitive(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(127);
return Ok({ let left = { let a0 = s0; let a1 = s1; rt.enter_call(126); let result = xsh_126_hybrid_forward(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 126, At(0, 37553, 37576))) }?; let right = (2_i64); rt.mul(left, right, At(0, 37553, 37580))? });
}

fn xsh_129_case_hybrid_result(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(129);
{ let subject = { let result = { let a0 = V::int(s0); let a1 = V::str(s1); rt.enter_call(128); let result = rt.call_interpreted(BOUNDARIES_129[0], vec![a0, a1], At(0, 37868, 37890)); result.map(|value| value.borrow().int()) }.map(V::int); rt.settle(result)? }; match subject.borrow().result_ok(false) { Some(value) => { let mut s3 = value.borrow().int(); return Ok::<i64, Exit>(rt.mul(s3, (2_i64), At(0, 37896, 37905))?);
 }, None => { return Err::<i64, Exit>({ let s4 = image.constants[117].clone(); { let s5 = s0; raise("Case", "Case", "Failed", vec![("message", s4), ("code", V::int(s5))]) } });
 } } }
unreachable!("a body without a value")
}

fn xsh_130_case_hybrid_propagate(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(130);
return Ok::<i64, Exit>({ let left = match { let a0 = V::int(s0); let a1 = V::str(s1); rt.enter_call(128); let result = rt.call_interpreted(BOUNDARIES_130[0], vec![a0, a1], At(0, 38032, 38054)); result.map(|value| value.borrow().int()) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 38032, 38055))) }; let right = (1_i64); rt.add(left, right, At(0, 38032, 38059))? });
}

fn xsh_132_case_hybrid_nested(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(132);
return { let a0 = V::int(s0); let a1 = V::str(s1); rt.enter_call(131); let result = rt.call_interpreted(BOUNDARIES_132[0], vec![a0, a1], At(0, 38263, 38293)); result.map(|value| value.borrow().int()) };
}

fn xsh_134_case_hybrid_handled(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(134);
let mut s3 = { let a0 = V::int(s0); let a1 = V::str(s1); rt.enter_call(133); let result = rt.call_interpreted(BOUNDARIES_134[0], vec![a0, a1], At(0, 38580, 38603)); result.map(|value| value.borrow().int()) }?;
if (s0 < (0_i64)) { return Err::<i64, Exit>({ let s4 = image.constants[118].clone(); { let s5 = s3; raise("Case", "Case", "Failed", vec![("message", s4), ("code", V::int(s5))]) } });
 }
return Ok::<i64, Exit>(s3);
}

fn xsh_135_hybrid_defer_fails(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<(), Exit> {
let _profile_frame = rt.profile_frame(135);
if (s0 < (0_i64)) { return Err::<(), Exit>({ let s2 = image.constants[119].clone(); { let s3 = s0; raise("Case", "Case", "Failed", vec![("message", s2), ("code", V::int(s3))]) } });
 }
return Ok::<(), Exit>(());
}

fn xsh_137_case_hybrid_defer(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(137);
return Ok::<i64, Exit>({ let left = match { let a0 = V::int(s0); let a1 = V::str(s1); rt.enter_call(136); let result = rt.call_interpreted(BOUNDARIES_137[0], vec![a0, a1], At(0, 39184, 39208)); result.map(|value| value.borrow().int()) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 39184, 39209))) }; let right = (1_i64); rt.add(left, right, At(0, 39184, 39213))? });
}

fn xsh_139_case_sqlite_execute(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>, s1: i64, s2: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(139);
let mut s6 = match { let s4 = s0.to_owned(); { let s5 = image.constants[120].clone(); { let a0 = s4.clone(); let a1 = s5.clone(); rt.sqlite_call(xsh::native_lex::read::SqliteOp::Execute, vec![Some(a0), Some(a1), None], At(0, 39592, 39656)).map(|value| value.borrow().int()) } } } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 39592, 39657))) };
let mut s10 = match { let s7 = s0.to_owned(); { let s8 = image.constants[121].clone(); { let s9 = V::list(vec![V::str(s2)]); { let a0 = s7.clone(); let a1 = s8.clone(); let a2 = s9.clone(); rt.sqlite_call(xsh::native_lex::read::SqliteOp::Execute, vec![Some(a0), Some(a1), Some(a2)], At(0, 39672, 39725)).map(|value| value.borrow().int()) } } } } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 39672, 39726))) };
let mut s17 = (if (s1 < (0_i64)) { { match { let s11 = s0.to_owned(); { let s12 = image.constants[122].clone(); { let s13 = V::list(vec![V::str(s2)]); { let a0 = s11.clone(); let a1 = s12.clone(); let a2 = s13.clone(); rt.sqlite_call(xsh::native_lex::read::SqliteOp::Execute, vec![Some(a0), Some(a1), Some(a2)], At(0, 39757, 39817)).map(|value| value.borrow().int()) } } } } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 39757, 39818))) } } } else { { match { let s14 = s0.to_owned(); { let s15 = image.constants[121].clone(); { let s16 = V::list(vec![V::concat(&[s2, "!"])]); { let a0 = s14.clone(); let a1 = s15.clone(); let a2 = s16.clone(); rt.sqlite_call(xsh::native_lex::read::SqliteOp::Execute, vec![Some(a0), Some(a1), Some(a2)], At(0, 39834, 39893)).map(|value| value.borrow().int()) } } } } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 39834, 39894))) } } });
let mut s21 = match { let s18 = s0.to_owned(); { let s19 = image.constants[123].clone(); { let s20 = V::list(vec![{ let mut text = String::new(); let part = V::int(s1); rt.show(&mut text, &part, At(0, 39968, 39969))?; text.push_str(":"); text.push_str(s2); V::string(text) }]); { let a0 = s18.clone(); let a1 = s19.clone(); let a2 = s20.clone(); rt.sqlite_call(xsh::native_lex::read::SqliteOp::Execute, vec![Some(a0), Some(a1), Some(a2)], At(0, 39915, 39980)).map(|value| value.borrow().int()) } } } } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 39915, 39981))) };
let mut s24 = match { let s22 = s0.to_owned(); { let s23 = image.constants[124].clone(); { let a0 = s22.clone(); let a1 = s23.clone(); rt.sqlite_call(xsh::native_lex::read::SqliteOp::Execute, vec![Some(a0), Some(a1), None], At(0, 39998, 40038)).map(|value| value.borrow().int()) } } } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 39998, 40039))) };
return Ok::<V, Exit>({ let mut items = Vec::with_capacity(5); let item = V::int(s6); items.push(item); let item = V::int(s10); items.push(item); let item = V::int(s17); items.push(item); let item = V::int(s21); items.push(item); let item = V::int(s24); items.push(item); V::list(items) });
}

fn xsh_140_case_sqlite_query(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>, s1: i64, s2: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(140);
let _ = match { let s4 = s0.to_owned(); { let s5 = image.constants[125].clone(); { let a0 = s4.clone(); let a1 = s5.clone(); rt.sqlite_call(xsh::native_lex::read::SqliteOp::Execute, vec![Some(a0), Some(a1), None], At(0, 40301, 40352)).map(|value| value.borrow().int()) } } } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 40301, 40353))) };
let _ = match { let s6 = s0.to_owned(); { let s7 = image.constants[126].clone(); { let s8 = V::list(vec![V::str(s2), V::int(s1)]); { let a0 = s6.clone(); let a1 = s7.clone(); let a2 = s8.clone(); rt.sqlite_call(xsh::native_lex::read::SqliteOp::Execute, vec![Some(a0), Some(a1), Some(a2)], At(0, 40364, 40426)).map(|value| value.borrow().int()) } } } } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 40364, 40427))) };
let _ = match { let s9 = s0.to_owned(); { let s10 = image.constants[127].clone(); { let s11 = V::list(vec![V::int(rt.add(s1, (1_i64), At(0, 40494, 40499))?)]); { let a0 = s9.clone(); let a1 = s10.clone(); let a2 = s11.clone(); rt.sqlite_call(xsh::native_lex::read::SqliteOp::Execute, vec![Some(a0), Some(a1), Some(a2)], At(0, 40438, 40501)).map(|value| value.borrow().int()) } } } } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 40438, 40502))) };
let mut s14 = match { let s12 = s0.to_owned(); { let s13 = image.constants[128].clone(); { let a0 = s12.clone(); let a1 = s13.clone(); rt.sqlite_call(xsh::native_lex::read::SqliteOp::Query, vec![Some(a0), Some(a1), None], At(0, 40517, 40565)) } } } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 40517, 40566))) };
let mut s15 = rt.list_at(image.shape12.field(s14.borrow(), 1, At(0, 40579, 40589))?, (0_i64), At(0, 40579, 40592))?.to_owned();
let mut s16 = match { let value = rt.list_at(s15.borrow(), (0_i64), At(0, 40606, 40612))?.to_owned(); rt.require(value, &image.checks[3], At(0, 40606, 40625)) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 40606, 40626))) };
let mut s17 = match { let value = rt.list_at(s15.borrow(), (1_i64), At(0, 40642, 40648))?.to_owned(); rt.require(value, &image.checks[4], At(0, 40642, 40661)) }.map(|value| value.borrow().int()) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 40642, 40662))) };
let mut s18 = (if rt.list_at(rt.list_at(image.shape12.field(s14.borrow(), 1, At(0, 40682, 40692))?, (1_i64), At(0, 40682, 40695))?, (0_i64), At(0, 40682, 40698))?.is_null() { { (1_i64) } } else { { (0_i64) } });
let mut s21 = match { let s19 = s0.to_owned(); { let s20 = image.constants[129].clone(); { let a0 = s19.clone(); let a1 = s20.clone(); rt.sqlite_call(xsh::native_lex::read::SqliteOp::Query, vec![Some(a0), Some(a1), None], At(0, 40738, 40779)) } } } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 40738, 40780))) };
return Ok::<V, Exit>({ let mut items = Vec::with_capacity(7); let item = V::int(image.shape12.field(s14.borrow(), 0, At(0, 40787, 40800))?.list_count()); items.push(item); let item = V::int(image.shape12.field(s14.borrow(), 1, At(0, 40808, 40818))?.list_count()); items.push(item); let item = V::int((s16.text().len() as i64)); items.push(item); let item = V::int(s17); items.push(item); let item = V::int(s18); items.push(item); let item = V::int(image.shape12.field(s21.borrow(), 0, At(0, 40860, 40873))?.list_count()); items.push(item); let item = V::int(image.shape12.field(s21.borrow(), 1, At(0, 40881, 40891))?.list_count()); items.push(item); V::list(items) });
}

fn xsh_141_case_sqlite_transaction(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>, s1: i64, s2: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(141);
let len2 = (s2.len() as i64);
let _ = match { let s4 = s0.to_owned(); { let s5 = image.constants[130].clone(); { let a0 = s4.clone(); let a1 = s5.clone(); rt.sqlite_call(xsh::native_lex::read::SqliteOp::Execute, vec![Some(a0), Some(a1), None], At(0, 41114, 41194)).map(|value| value.borrow().int()) } } } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 41114, 41195))) };
let mut s7 = (if match { let s6 = s0.to_owned(); { let a0 = s6.clone(); rt.sqlite_call(xsh::native_lex::read::SqliteOp::InTransaction, vec![Some(a0)], At(0, 41214, 41233)).map(|value| value.borrow().bool()) } } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 41214, 41233))) } { { (1_i64) } } else { { (0_i64) } });
match { let s8 = s0.to_owned(); { let s9 = image.constants[131].clone(); { let a0 = s8.clone(); let a1 = s9.clone(); rt.sqlite_call(xsh::native_lex::read::SqliteOp::Begin, vec![Some(a0), Some(a1)], At(0, 41253, 41273)).map(|_| ()) } } } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 41253, 41274))) };
let mut s11 = (if match { let s10 = s0.to_owned(); { let a0 = s10.clone(); rt.sqlite_call(xsh::native_lex::read::SqliteOp::InTransaction, vec![Some(a0)], At(0, 41292, 41311)).map(|value| value.borrow().bool()) } } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 41292, 41311))) } { { (1_i64) } } else { { (0_i64) } });
let _ = match { let s12 = s0.to_owned(); { let s13 = image.constants[132].clone(); { let s14 = V::list(vec![V::str(s2), V::int(s1)]); { let a0 = s12.clone(); let a1 = s13.clone(); let a2 = s14.clone(); rt.sqlite_call(xsh::native_lex::read::SqliteOp::Execute, vec![Some(a0), Some(a1), Some(a2)], At(0, 41339, 41406)).map(|value| value.borrow().int()) } } } } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 41339, 41407))) };
match { let s15 = s0.to_owned(); { let a0 = s15.clone(); rt.sqlite_call(xsh::native_lex::read::SqliteOp::Rollback, vec![Some(a0)], At(0, 41410, 41423)).map(|_| ()) } } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 41410, 41424))) };
let mut s17 = (if match { let s16 = s0.to_owned(); { let a0 = s16.clone(); rt.sqlite_call(xsh::native_lex::read::SqliteOp::InTransaction, vec![Some(a0)], At(0, 41442, 41461)).map(|value| value.borrow().bool()) } } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 41442, 41461))) } { { (1_i64) } } else { { (0_i64) } });
match { let s18 = s0.to_owned(); { let a0 = s18.clone(); rt.sqlite_call(xsh::native_lex::read::SqliteOp::Begin, vec![Some(a0), None], At(0, 41481, 41491)).map(|_| ()) } } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 41481, 41492))) };
let _ = match { let s19 = s0.to_owned(); { let s20 = image.constants[132].clone(); { let s21 = V::list(vec![V::str(s2), V::int(rt.add(s1, len2, At(0, 41566, 41585))?)]); { let a0 = s19.clone(); let a1 = s20.clone(); let a2 = s21.clone(); rt.sqlite_call(xsh::native_lex::read::SqliteOp::Execute, vec![Some(a0), Some(a1), Some(a2)], At(0, 41502, 41587)).map(|value| value.borrow().int()) } } } } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 41502, 41588))) };
if (s1 == (7_i64)) { match { let s22 = s0.to_owned(); { let a0 = s22.clone(); rt.sqlite_call(xsh::native_lex::read::SqliteOp::Begin, vec![Some(a0), None], At(0, 41607, 41617)).map(|_| ()) } } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 41607, 41618))) };
 }
match { let s23 = s0.to_owned(); { let a0 = s23.clone(); rt.sqlite_call(xsh::native_lex::read::SqliteOp::Commit, vec![Some(a0)], At(0, 41624, 41635)).map(|_| ()) } } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 41624, 41636))) };
let mut s25 = (if match { let s24 = s0.to_owned(); { let a0 = s24.clone(); rt.sqlite_call(xsh::native_lex::read::SqliteOp::InTransaction, vec![Some(a0)], At(0, 41653, 41672)).map(|value| value.borrow().bool()) } } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 41653, 41672))) } { { (1_i64) } } else { { (0_i64) } });
return Ok::<V, Exit>(V::list(vec![V::int(s7), V::int(s11), V::int(s17), V::int(s25)]));
}

fn xsh_142_sqlite_closed_code(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(142);
{ let subject = s0.to_owned(); if subject.borrow().result_ok(false).is_some() { return Ok((0_i64));
 } else { return Ok((1_i64));
 } }
unreachable!("a body without a value")
}

fn xsh_143_case_sqlite_close(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>, s1: i64, s2: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(143);
let _ = match { let s4 = s0.to_owned(); { let s5 = image.constants[133].clone(); { let a0 = s4.clone(); let a1 = s5.clone(); rt.sqlite_call(xsh::native_lex::read::SqliteOp::Execute, vec![Some(a0), Some(a1), None], At(0, 42110, 42162)).map(|value| value.borrow().int()) } } } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 42110, 42163))) };
let _ = match { let s6 = s0.to_owned(); { let s7 = image.constants[134].clone(); { let s8 = V::list(vec![V::str(s2), V::int(s1)]); { let a0 = s6.clone(); let a1 = s7.clone(); let a2 = s8.clone(); rt.sqlite_call(xsh::native_lex::read::SqliteOp::Execute, vec![Some(a0), Some(a1), Some(a2)], At(0, 42174, 42237)).map(|value| value.borrow().int()) } } } } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 42174, 42238))) };
match { let s9 = s0.to_owned(); { let a0 = s9.clone(); rt.sqlite_call(xsh::native_lex::read::SqliteOp::Close, vec![Some(a0)], At(0, 42241, 42251)).map(|_| ()) } } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 42241, 42252))) };
let mut s13 = match { let s10 = s0.to_owned(); { let s11 = image.constants[134].clone(); { let s12 = V::list(vec![V::str(s2), V::int(s1)]); { let a0 = s10.clone(); let a1 = s11.clone(); let a2 = s12.clone(); rt.sqlite_call(xsh::native_lex::read::SqliteOp::Execute, vec![Some(a0), Some(a1), Some(a2)], At(0, 42269, 42332)).map(|value| value.borrow().int()) } } } } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; rt.sub((0_i64), (1_i64), At(0, 42336, 42338))? } };
let mut s15 = { let a0 = { let s14 = s0.to_owned(); { let result = { let a0 = s14.clone(); rt.sqlite_call(xsh::native_lex::read::SqliteOp::Close, vec![Some(a0)], At(0, 42372, 42382)).map(|_| ()) }; rt.settle(result.map(|()| V::unit()))? } }; rt.enter_call(142); let result = xsh_142_sqlite_closed_code(rt, image, a0.borrow()); result.map_err(|exit| rt.escaped(exit, 142, At(0, 42353, 42383))) }?;
let mut s17 = (if match { let s16 = s0.to_owned(); { let a0 = s16.clone(); rt.sqlite_call(xsh::native_lex::read::SqliteOp::InTransaction, vec![Some(a0)], At(0, 42402, 42421)).map(|value| value.borrow().bool()) } } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; true } } { { (1_i64) } } else { { (0_i64) } });
return Ok::<V, Exit>(V::list(vec![V::int(s13), V::int(s15), V::int(s17)]));
}

fn xsh_144_case_sqlite_defer(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>, s1: i64, s2: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(144);
{
let mut __d0 = false;
let __outcome: Result<Flow<(), V>, Exit> = (|| -> Result<Flow<(), V>, Exit> {
let _ = match { let s4 = s0.to_owned(); { let s5 = image.constants[135].clone(); { let a0 = s4.clone(); let a1 = s5.clone(); rt.sqlite_call(xsh::native_lex::read::SqliteOp::Execute, vec![Some(a0), Some(a1), None], At(0, 42673, 42713)).map(|value| value.borrow().int()) } } } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 42673, 42714))) };
match { let s6 = s0.to_owned(); { let s7 = image.constants[136].clone(); { let a0 = s6.clone(); let a1 = s7.clone(); rt.sqlite_call(xsh::native_lex::read::SqliteOp::Begin, vec![Some(a0), Some(a1)], At(0, 42717, 42737)).map(|_| ()) } } } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 42717, 42738))) };
__d0 = true;
let _ = match { let s10 = s0.to_owned(); { let s11 = image.constants[137].clone(); { let s12 = V::list(vec![V::int(s1)]); { let a0 = s10.clone(); let a1 = s11.clone(); let a2 = s12.clone(); rt.sqlite_call(xsh::native_lex::read::SqliteOp::Execute, vec![Some(a0), Some(a1), Some(a2)], At(0, 42818, 42865)).map(|value| value.borrow().int()) } } } } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 42818, 42866))) };
if (s1 < (0_i64)) { return Ok(Flow::Return(Err::<V, Exit>({ let s13 = V::str(s2); { let s14 = s1; raise("Case", "Case", "Failed", vec![("message", s13.clone()), ("code", V::int(s14))]) } })));
 }
match { let s15 = s0.to_owned(); { let a0 = s15.clone(); rt.sqlite_call(xsh::native_lex::read::SqliteOp::Commit, vec![Some(a0)], At(0, 42930, 42941)).map(|_| ()) } } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 42930, 42942))) };
return Ok(Flow::Return(Ok::<V, Exit>(V::list(vec![(if match { let s16 = s0.to_owned(); { let a0 = s16.clone(); rt.sqlite_call(xsh::native_lex::read::SqliteOp::InTransaction, vec![Some(a0)], At(0, 42951, 42970)).map(|value| value.borrow().bool()) } } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 42951, 42970))) } { { V::int((1_i64)) } } else { { V::int((0_i64)) } }), V::int(s1)]))));
Ok(Flow::Normal(()))
})();
let mut __failed: bool = match &__outcome { Err(exit) => rt.exit_leaves_with_error(exit), Ok(Flow::Return(Err(exit))) => rt.exit_leaves_with_error(exit), _ => false };
let __primary_failed = matches!(&__outcome, Err(_) | Ok(Flow::Return(Err(_))));
let mut __cleanup: Option<Exit> = None;
if __d0 {
    match (|| -> Result<(), Exit> { let _ = { if match { let s8 = s0.to_owned(); { let a0 = s8.clone(); rt.sqlite_call(xsh::native_lex::read::SqliteOp::InTransaction, vec![Some(a0)], At(0, 42751, 42770)).map(|value| value.borrow().bool()) } } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; false } } { let _ = { let s9 = s0.to_owned(); { let result = { let a0 = s9.clone(); rt.sqlite_call(xsh::native_lex::read::SqliteOp::Rollback, vec![Some(a0)], At(0, 42790, 42803)).map(|_| ()) }; rt.settle(result.map(|()| V::unit()))? } };
 }
 };  Ok(()) })() {
        Ok(()) => {}
        Err(exit) => {
            let error = rt.defer_failure(exit, At(0, 42740, 42808));
            __failed = true;
            if __cleanup.is_none() && __primary_failed { rt.report_cleanup_error(&error, At(0, 42740, 42808)); } else if __cleanup.is_none() { __cleanup = Some(rt.cleanup_exit_result(error)); } else { rt.report_cleanup_error(&error, At(0, 42740, 42808)); }
        }
    }
}
if let Some(exit) = __cleanup { return Err(exit); } match __outcome { Ok(Flow::Normal(())) => {}, Ok(Flow::Return(result)) => { return result }, Ok(Flow::Break) => { unreachable!("break outside a loop") }, Ok(Flow::Continue) => { unreachable!("continue outside a loop") }, Err(exit) => return Err(exit) }
}
unreachable!("a body without a value")
}

fn xsh_145_sqlite_alias(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(145);
return Ok(s0.to_owned());
}

fn xsh_146_case_sqlite_identity(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>, s1: i64, s2: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(146);
let len2 = (s2.len() as i64);
let _ = match { let s4 = s0.to_owned(); { let s5 = image.constants[135].clone(); { let a0 = s4.clone(); let a1 = s5.clone(); rt.sqlite_call(xsh::native_lex::read::SqliteOp::Execute, vec![Some(a0), Some(a1), None], At(0, 43260, 43300)).map(|value| value.borrow().int()) } } } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 43260, 43301))) };
let mut s6 = { let a0 = s0; rt.enter_call(145); let result = xsh_145_sqlite_alias(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 145, At(0, 43316, 43332))) }?;
let mut s10 = match { let s7 = s6.clone(); { let s8 = image.constants[137].clone(); { let s9 = V::list(vec![V::int(s1)]); { let a0 = s7.clone(); let a1 = s8.clone(); let a2 = s9.clone(); rt.sqlite_call(xsh::native_lex::read::SqliteOp::Execute, vec![Some(a0), Some(a1), Some(a2)], At(0, 43347, 43397)).map(|value| value.borrow().int()) } } } } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 43347, 43398))) };
let mut s14 = match { let s11 = s0.to_owned(); { let s12 = image.constants[137].clone(); { let s13 = V::list(vec![V::int(rt.add(s1, len2, At(0, 43458, 43477))?)]); { let a0 = s11.clone(); let a1 = s12.clone(); let a2 = s13.clone(); rt.sqlite_call(xsh::native_lex::read::SqliteOp::Execute, vec![Some(a0), Some(a1), Some(a2)], At(0, 43414, 43479)).map(|value| value.borrow().int()) } } } } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 43414, 43480))) };
return Ok::<V, Exit>(V::list(vec![V::int(s10), V::int(s14)]));
}

fn xsh_149_case_hybrid_sqlite_boundary(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>, s1: i64, s2: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(149);
let len2 = (s2.len() as i64);
let _ = match { let s4 = s0.to_owned(); { let s5 = image.constants[138].clone(); { let a0 = s4.clone(); let a1 = s5.clone(); rt.sqlite_call(xsh::native_lex::read::SqliteOp::Execute, vec![Some(a0), Some(a1), None], At(0, 44202, 44242)).map(|value| value.borrow().int()) } } } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 44202, 44243))) };
let _ = match { let s6 = s0.to_owned(); { let s7 = image.constants[121].clone(); { let s8 = V::list(vec![V::str(s2)]); { let a0 = s6.clone(); let a1 = s7.clone(); let a2 = s8.clone(); rt.sqlite_call(xsh::native_lex::read::SqliteOp::Execute, vec![Some(a0), Some(a1), Some(a2)], At(0, 44254, 44307)).map(|value| value.borrow().int()) } } } } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 44254, 44308))) };
let mut s9 = match { let a0 = s0.to_owned(); let a1 = V::str(s2); rt.enter_call(147); let result = rt.call_interpreted(BOUNDARIES_149[0], vec![a0, a1], At(0, 44325, 44354)); result.map(|value| value.borrow().int()) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 44325, 44355))) };
let mut s10 = match { let a0 = s0.to_owned(); let a1 = image.constants[69].clone(); rt.enter_call(147); let result = rt.call_interpreted(BOUNDARIES_149[1], vec![a0, a1], At(0, 44372, 44406)); result.map(|value| value.borrow().int()) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 44372, 44407))) };
let mut s11 = match { let a0 = s0.to_owned(); let a1 = s0.to_owned(); let a2 = V::str(s2); rt.enter_call(148); let result = rt.call_interpreted(BOUNDARIES_149[2], vec![a0, a1, a2], At(0, 44422, 44454)); result } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 44422, 44455))) };
let mut s15 = match { let s12 = s11.clone(); { let s13 = image.constants[121].clone(); { let s14 = image.constants[139].clone(); { let a0 = s12.clone(); let a1 = s13.clone(); let a2 = s14.clone(); rt.sqlite_call(xsh::native_lex::read::SqliteOp::Execute, vec![Some(a0), Some(a1), Some(a2)], At(0, 44473, 44532)).map(|value| value.borrow().int()) } } } } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 44473, 44533))) };
let mut s19 = match { let s16 = s0.to_owned(); { let s17 = image.constants[121].clone(); { let s18 = image.constants[140].clone(); { let a0 = s16.clone(); let a1 = s17.clone(); let a2 = s18.clone(); rt.sqlite_call(xsh::native_lex::read::SqliteOp::Execute, vec![Some(a0), Some(a1), Some(a2)], At(0, 44549, 44606)).map(|value| value.borrow().int()) } } } } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 44549, 44607))) };
return Ok::<V, Exit>({ let mut items = Vec::with_capacity(6); let item = V::int(s9); items.push(item); let item = V::int(s10); items.push(item); let item = V::int(s15); items.push(item); let item = V::int(s19); items.push(item); let item = V::int(s1); items.push(item); let item = V::int(len2); items.push(item); V::list(items) });
}

fn xsh_150_case_let_discard(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(150);
let len1 = (s1.len() as i64);
let _ = ();
let _ = (if (s0 > (0_i64)) { { (1_i64) } } else { { (2_i64) } });
let _ = match rt.bytes_zero((if (s0 < (0_i64)) { { (0_i64) } } else { { (2_i64) } }), At(0, 44869, 44906)) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 44869, 44907))) };
let _ = { let result = { let a0 = s0; rt.enter_call(1); let result = xsh_1_checked(rt, image, a0); result.map_err(|exit| rt.left(exit, 1, At(0, 44918, 44928))) }.map(V::int); rt.settle(result)? };
let mut s3 = len1;
if (s0 > (3_i64)) { let _ = { let s4 = V::str(s1); { let s5 = s0; error_value("Case", "Case", "Failed", vec![("message", s4.clone()), ("code", V::int(s5))]) } };
s3 = { let value = (5_i64); rt.add(s3, value, At(0, 45017, 45027))? };
 }
let _ = rt.split(s1, ",");
if (s0 == (1_i64)) { let _ = match { let a0 = s0; rt.enter_call(1); let result = xsh_1_checked(rt, image, a0); result.map_err(|exit| rt.left(exit, 1, At(0, 45078, 45088))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 45078, 45089))) };
s3 = { let value = (200_i64); rt.add(s3, value, At(0, 45091, 45103))? };
 }
return Ok::<i64, Exit>(rt.add(s3, s0, At(0, 45111, 45120))?);
}

fn xsh_151_default_total(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>, s1: R<'_>, s2: R<'_>, s3: R<'_>, s4: R<'_>, s5: i64) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(151);
let l1 = s1.int_list();
let len1 = l1.len();


return Ok({ let left = { let left = { let left = { let left = { let left = { let left = rt.add(rt.add(rt.add(image.shape13.field(s0, 1, At(0, 45470, 45483))?.int(), (image.shape13.field(s0, 4, At(0, 45486, 45499))?.text().len() as i64), At(0, 45470, 45510))?, image.shape13.field(s0, 3, At(0, 45513, 45526))?.list_int_count(), At(0, 45470, 45532))?, image.shape13.field(s0, 2, At(0, 45535, 45548))?.count(), At(0, 45470, 45554))?; let right = (({ let a0 = image.shape13.field(s0, 0, At(0, 45567, 45581))?; rt.enter_call(27); let result = xsh_27_size_name(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 27, At(0, 45557, 45582))) }?).borrow().text().len() as i64); rt.add(left, right, At(0, 45470, 45593))? }; let right = len1; rt.add(left, right, At(0, 45470, 45607))? }; let right = s2.count(); rt.add(left, right, At(0, 45470, 45621))? }; let right = ((match present(s3.to_owned()) { None => image.constants[24].clone(), Some(value) => { let s7 = value; s7 } }).borrow().text().len() as i64); rt.add(left, right, At(0, 45470, 45647))? }; let right = (({ let a0 = s4; rt.enter_call(27); let result = xsh_27_size_name(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 27, At(0, 45650, 45667))) }?).borrow().text().len() as i64); rt.add(left, right, At(0, 45470, 45678))? }; let right = s5; rt.add(left, right, At(0, 45470, 45685))? });
}

fn xsh_152_case_defaults(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(152);
let mut s3 = { let a0 = { let f0 = image.constants[146].clone(); let f1 = V::int((3_i64)); let f2 = V::empty_map(); let f3 = V::empty_list(); let f4 = image.constants[147].clone(); let f5 = V::null(); image.shape13.record([f0, f1, f2, f3, f4, f5]) }; let a1 = image.constants[49].borrow(); let a2 = V::empty_map(); let a3 = V::null(); let a4 = image.constants[144].borrow(); let a5 = (1_i64); rt.enter_call(151); let result = xsh_151_default_total(rt, image, a0.borrow(), a1, a2.borrow(), a3.borrow(), a4, a5); result.map_err(|exit| rt.escaped(exit, 151, At(0, 45841, 45856))) }?;
let mut s4 = V::empty_map();
{ let key = s1; let value = V::int(s0); rt.text_map_store(&mut s4, key, value); }
let mut s5 = { let a0 = { let f0 = V::int(s0); let f1 = V::str(s1); let f2 = V::list(vec![V::int(s0)]); let f3 = s4.clone(); let f4 = image.constants[148].clone(); let f5 = V::null(); image.shape13.record([f4, f0, f3, f2, f1, f5]) }; let a1 = V::list(vec![V::int(s0), V::int(rt.add(s0, (1_i64), At(0, 45977, 45982))?)]); let a2 = s4.borrow(); let a3 = V::null(); let a4 = image.constants[149].borrow(); let a5 = s0; rt.enter_call(151); let result = xsh_151_default_total(rt, image, a0.borrow(), a1.borrow(), a2, a3.borrow(), a4, a5); result.map_err(|exit| rt.escaped(exit, 151, At(0, 45919, 46007))) }?;
let mut s7 = { let a0 = { let f0 = image.constants[146].clone(); let f1 = V::int((3_i64)); let f2 = V::empty_map(); let f3 = V::empty_list(); let f4 = image.constants[147].clone(); let f5 = V::null(); image.shape13.record([f0, f1, f2, f3, f4, f5]) }; let a1 = image.constants[49].borrow(); let a2 = V::empty_map(); let a3 = V::str(s1); let a4 = image.constants[144].borrow(); let a5 = (1_i64); rt.enter_call(151); let result = xsh_151_default_total(rt, image, a0.borrow(), a1, a2.borrow(), a3.borrow(), a4, a5); result.map_err(|exit| rt.escaped(exit, 151, At(0, 46022, 46047))) }?;
let mut s10 = { let a0 = { let f0 = image.constants[150].clone(); let f1 = image.constants[151].clone(); let f2 = V::int((3_i64)); let f3 = V::empty_map(); let f4 = V::empty_list(); let f5 = V::null(); image.shape13.record([f1, f2, f3, f4, f0, f5]) }; let a1 = image.constants[49].borrow(); let a2 = V::empty_map(); let a3 = V::null(); let a4 = image.constants[144].borrow(); let a5 = s0; rt.enter_call(151); let result = xsh_151_default_total(rt, image, a0.borrow(), a1, a2.borrow(), a3.borrow(), a4, a5); result.map_err(|exit| rt.escaped(exit, 151, At(0, 46063, 46108))) }?;
return Ok(V::list(vec![V::int(s3), V::int(s5), V::int(s7), V::int(s10)]));
}

fn xsh_153_case_str_map_index(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(153);
let len1 = (s1.len() as i64);
let mut s3 = V::empty_map();
{ let key = "a"; let value = V::int(s0); rt.text_map_store(&mut s3, key, value); }
{ let key = s1; let value = V::int(len1); rt.text_map_store(&mut s3, key, value); }
{ let key = "b"; let value = V::int(rt.add(s0, (1_i64), At(0, 46438, 46443))?); rt.text_map_store(&mut s3, key, value); }
let mut s4 = V::empty_map();
{ let key = s1; let value = { let f0 = V::str(s1); let f1 = V::int(s0); image.shape10.record([f1, f0]) }; rt.text_map_store(&mut s4, key, value); }
let mut s5 = rt.text_at(s4.borrow(), s1, At(0, 46520, 46530))?.to_owned();
if ((s0 == (2_i64)) && (s1 == "")) { return Ok(V::list(vec![V::int(rt.text_at(s3.borrow(), "missing", At(0, 46541, 46558))?.int()), V::int(image.shape10.field(s5.borrow(), 0, At(0, 46560, 46566))?.int())]));
 }
return Ok({ let mut items = Vec::with_capacity(6); let item = V::int(rt.text_at(s3.borrow(), "a", At(0, 46598, 46609))?.int()); items.push(item); let item = V::int(rt.text_at(s3.borrow(), s1, At(0, 46611, 46623))?.int()); items.push(item); let item = V::int(rt.text_at(s3.borrow(), "b", At(0, 46625, 46636))?.int()); items.push(item); let item = V::int(image.shape10.field(s5.borrow(), 0, At(0, 46638, 46644))?.int()); items.push(item); let item = V::int((image.shape10.field(s5.borrow(), 1, At(0, 46646, 46654))?.text().len() as i64)); items.push(item); let item = V::int(image.shape10.field(rt.text_at(s4.borrow(), s1, At(0, 46667, 46677))?, 0, At(0, 46667, 46680))?.int()); items.push(item); V::list(items) });
}

fn xsh_154_case_partial_targets(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(154);
let len1 = (s1.len() as i64);
let mut s3 = V::list(vec![V::int(s0), V::int(len1)]);
{ let entries = rt.map_entries(image.constants[152].borrow()); for (key, value) in entries { rt.poll(At(0, 46846, 46906))?; let mut s4 = key;  { let item = V::int((s4.text().len() as i64)); rt.list_push(&mut s3, item); }
 } }
{ let entries = rt.map_entries(image.constants[153].borrow()); for (key, value) in entries { rt.poll(At(0, 46909, 46966))?;  let mut s5 = value.borrow().int(); { let item = V::int(s5); rt.list_push(&mut s3, item); }
 } }
{ let entries = rt.map_entries(image.constants[154].borrow()); for (key, value) in entries { rt.poll(At(0, 46969, 47036))?; let mut s6 = key;  { let item = V::int(rt.mul((s6.text().len() as i64), (10_i64), At(0, 47013, 47033))?); rt.list_push(&mut s3, item); }
 } }
{ let entries = rt.map_entries(image.constants[155].borrow()); for (key, value) in entries { rt.poll(At(0, 47039, 47100))?;  let mut s7 = value.borrow().int(); { let item = V::int(rt.mul(s7, (100_i64), At(0, 47085, 47097))?); rt.list_push(&mut s3, item); }
 } }
return Ok(s3);
}

fn xsh_155_call_name(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(155);
if (s0 < (0_i64)) { return Ok(image.constants[58].clone());
 } else if (s1 == "") { return Ok(image.constants[50].clone());
 } else { return Ok(rt.byte_slice(s1, (0_i64), (1_i64), At(0, 47207, 47228))?);
 }
unreachable!("a body without a value")
}

fn xsh_156_call_num(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(156);
return Ok((s0 & (3_i64)));
}

fn xsh_157_case_membership_calls(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(157);
let mut s3 = rt.split(s1, ",");
let mut s4 = V::list(vec![V::int({ let a0 = s0; rt.enter_call(156); let result = xsh_156_call_num(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 156, At(0, 47464, 47475))) }?), V::int({ let a0 = rt.add(s0, (1_i64), At(0, 47486, 47491))?; rt.enter_call(156); let result = xsh_156_call_num(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 156, At(0, 47477, 47492))) }?)]);
return Ok({ let mut items = Vec::with_capacity(5); let item = (if { let a0_value = { let a0 = s0; let a1 = s1; rt.enter_call(155); let result = xsh_155_call_name(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 155, At(0, 47500, 47518))) }?; let a0 = a0_value.borrow(); let a1 = s3.borrow(); rt.member(a0, a1, At(0, 47500, 47527))? } { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); let item = (if !{ let a0_value = { let a0 = rt.add(s0, (1_i64), At(0, 47559, 47564))?; let a1 = s1; rt.enter_call(155); let result = xsh_155_call_name(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 155, At(0, 47549, 47571))) }?; let a0 = a0_value.borrow(); let a1 = s3.borrow(); rt.member(a0, a1, At(0, 47549, 47584))? } { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); let item = (if { let a0_value = { let a0 = s0; let a1 = s1; rt.enter_call(155); let result = xsh_155_call_name(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 155, At(0, 47606, 47624))) }?; let a0 = a0_value.borrow(); let a1 = image.constants[156].borrow(); rt.member(a0, a1, At(0, 47606, 47640))? } { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); let item = (if !{ let a0_value = { let a0 = rt.add(s0, (1_i64), At(0, 47672, 47677))?; let a1 = s1; rt.enter_call(155); let result = xsh_155_call_name(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 155, At(0, 47662, 47684))) }?; let a0 = a0_value.borrow(); let a1 = image.constants[157].borrow(); rt.member(a0, a1, At(0, 47662, 47704))? } { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); let item = (if { let a0_value = V::int({ let a0 = rt.add(s0, (2_i64), At(0, 47735, 47740))?; rt.enter_call(156); let result = xsh_156_call_num(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 156, At(0, 47726, 47741))) }?); let a0 = a0_value.borrow(); let a1 = s4.borrow(); rt.member(a0, a1, At(0, 47726, 47752))? } { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); V::list(items) });
}

fn xsh_158_case_nested_stores(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(158);
let mut s3 = { let f0 = { let f0 = V::int(s0); let f1 = V::list(vec![V::int(s0)]); let f2 = V::empty_map(); image.shape15.record([f0, f1, f2]) }; let f1 = V::empty_map(); let f2 = V::str(s1); image.shape14.record([f0, f2, f1]) };
let mut s4 = s3.clone();
{ let mut t0 = image.shape14.field(s3.borrow(), 0, At(0, 48151, 48178))?.to_owned(); { let value = V::int(rt.add(s0, (10_i64), At(0, 48171, 48177))?); image.shape15.store(&mut t0, 0, value, At(0, 48151, 48178))?; } image.shape14.store(&mut s3, 0, t0, At(0, 48151, 48178))?; }
{ let mut t1 = image.shape14.field(s3.borrow(), 0, At(0, 48180, 48209))?.to_owned(); { let item = V::int(rt.add(s0, (1_i64), At(0, 48202, 48207))?); image.shape15.push(&mut t1, 1, item, At(0, 48180, 48209))?; } image.shape14.store(&mut s3, 0, t1, At(0, 48180, 48209))?; }
{ let mut t2 = image.shape14.field(s3.borrow(), 0, At(0, 48211, 48237))?.to_owned(); { let mut t3 = image.shape15.field(t2.borrow(), 1, At(0, 48211, 48237))?.to_owned(); { let key = (0_i64); let rhs = (3_i64); let old = rt.list_at(t3.borrow(), key, At(0, 48211, 48237))?.int(); let value = rt.add(old, rhs, At(0, 48211, 48237))?; rt.list_store(&mut t3, key, V::int(value), At(0, 48211, 48237))?; } image.shape15.store(&mut t2, 1, t3, At(0, 48211, 48237))?; } image.shape14.store(&mut s3, 0, t2, At(0, 48211, 48237))?; }
{ let mut t4 = image.shape14.field(s3.borrow(), 0, At(0, 48239, 48268))?.to_owned(); { let mut t5 = image.shape15.field(t4.borrow(), 1, At(0, 48239, 48268))?.to_owned(); { let key = (1_i64); let value = V::int(rt.add(s0, (5_i64), At(0, 48262, 48267))?); rt.list_store(&mut t5, key, value, At(0, 48239, 48268))?; } image.shape15.store(&mut t4, 1, t5, At(0, 48239, 48268))?; } image.shape14.store(&mut s3, 0, t4, At(0, 48239, 48268))?; }
{ let mut t6 = image.shape14.field(s3.borrow(), 0, At(0, 48270, 48299))?.to_owned(); { let key_value = V::str(s1); let value = V::int(s0); image.shape15.field_text_map_store(&mut t6, 2, key_value.text(), value, At(0, 48270, 48299))?; } image.shape14.store(&mut s3, 0, t6, At(0, 48270, 48299))?; }
{ let key_value = V::str(s1); let value = V::int(rt.add(s0, (2_i64), At(0, 48323, 48328))?); image.shape14.field_text_map_store(&mut s3, 2, key_value.text(), value, At(0, 48301, 48329))?; }
{ let value = { let value = image.constants[158].clone(); V::concat(&[image.shape14.field(s3.borrow(), 1, At(0, 48331, 48350))?.text(), value.text()]) }; image.shape14.store(&mut s3, 1, value, At(0, 48331, 48350))?; }
let mut s5 = image.constants[159].clone();
{ let outer = (s0 & (1_i64)); let inner = (1_i64); let value = V::int(s0); rt.list_row_map_store(&mut s5, outer, inner, value, At(0, 48396, 48424))?; }
{ let outer = (0_i64); let inner = (2_i64); let value = V::int(rt.add(s0, (1_i64), At(0, 48440, 48445))?); rt.list_row_map_store(&mut s5, outer, inner, value, At(0, 48426, 48446))?; }
return Ok({ let mut items = Vec::with_capacity(13); let item = V::int(image.shape15.field(image.shape14.field(s4.borrow(), 0, At(0, 48449, 48460))?, 0, At(0, 48449, 48466))?.int()); items.push(item); let item = V::int(image.shape15.field(image.shape14.field(s4.borrow(), 0, At(0, 48468, 48479))?, 1, At(0, 48468, 48485))?.list_int_count()); items.push(item); let item = V::int(image.shape15.field(image.shape14.field(s4.borrow(), 0, At(0, 48493, 48504))?, 2, At(0, 48493, 48511))?.count()); items.push(item); let item = V::int(image.shape14.field(s4.borrow(), 2, At(0, 48519, 48532))?.count()); items.push(item); let item = V::int(image.shape15.field(image.shape14.field(s3.borrow(), 0, At(0, 48540, 48551))?, 0, At(0, 48540, 48557))?.int()); items.push(item); let item = V::int(image.shape15.field(image.shape14.field(s3.borrow(), 0, At(0, 48559, 48570))?, 1, At(0, 48559, 48576))?.list_int_count()); items.push(item); let item = V::int(rt.list_int_at(image.shape15.field(image.shape14.field(s3.borrow(), 0, At(0, 48584, 48595))?, 1, At(0, 48584, 48601))?, (0_i64), At(0, 48584, 48604))?); items.push(item); let item = V::int(rt.list_int_at(image.shape15.field(image.shape14.field(s3.borrow(), 0, At(0, 48606, 48617))?, 1, At(0, 48606, 48623))?, (1_i64), At(0, 48606, 48626))?); items.push(item); let item = V::int(rt.text_at(image.shape15.field(image.shape14.field(s3.borrow(), 0, At(0, 48628, 48639))?, 2, At(0, 48628, 48646))?, s1, At(0, 48628, 48652))?.int()); items.push(item); let item = V::int(rt.text_at(image.shape14.field(s3.borrow(), 2, At(0, 48654, 48667))?, s1, At(0, 48654, 48673))?.int()); items.push(item); let item = V::int((image.shape14.field(s3.borrow(), 1, At(0, 48675, 48686))?.text().len() as i64)); items.push(item); let item = match rt.list_at(s5.borrow(), (0_i64), At(0, 48699, 48707))?.int_entry((2_i64)) { Some(value) => value.to_owned(), None => V::int(rt.sub((0_i64), (1_i64), At(0, 48718, 48720))?) }; items.push(item); let item = match rt.list_at(s5.borrow(), (1_i64), At(0, 48722, 48730))?.int_entry((1_i64)) { Some(value) => value.to_owned(), None => match rt.list_at(s5.borrow(), (0_i64), At(0, 48741, 48749))?.int_entry((1_i64)) { Some(value) => value.to_owned(), None => V::int(rt.sub((0_i64), (2_i64), At(0, 48760, 48762))?) } }; items.push(item); V::list(items) });
}

fn xsh_159_unit_check(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<(), Exit> {
let _profile_frame = rt.profile_frame(159);
if (s0 == (2_i64)) { return Ok::<(), Exit>(());
 }
{ let list = rt.split(s1, ","); let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(0, 48942, 49033))?; position += 1; let mut s3 = value; if (s3.text() == "a") { return Err::<(), Exit>(raise("Case", "Case", "Failed", vec![("message", V::str(s1)), ("code", V::int(s0))]));
 }
 } }
return Ok::<(), Exit>(());
}

fn xsh_160_case_unit_returns(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<(), Exit> {
let _profile_frame = rt.profile_frame(160);
match { let a0 = s0; let a1 = s1; rt.enter_call(159); let result = xsh_159_unit_check(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 159, At(0, 49114, 49133))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 49114, 49134))) };
let _ = { let result = { let a0 = rt.sub(s0, (2_i64), At(0, 49155, 49160))?; let a1 = "a"; rt.enter_call(159); let result = xsh_159_unit_check(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 159, At(0, 49144, 49166))) }; rt.settle(result.map(|()| V::unit()))? };
if (s0 == (1_i64)) { return Ok::<(), Exit>(());
 }
match { let a0 = rt.add(s0, (1_i64), At(0, 49208, 49213))?; let a1 = s1; rt.enter_call(159); let result = xsh_159_unit_check(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 159, At(0, 49197, 49220))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 49197, 49221))) };
return Ok(());
}

fn xsh_161_size_result(rt: &mut Runtime<'_>, image: &Image, s0: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(161);
return { let subject = V::str(s0); match subject.borrow().text() { "Empty" => { Ok::<V, Exit>(image.constants[160].clone()) }, "Short" => { Ok::<V, Exit>(image.constants[161].clone()) }, _ => { Err::<V, Exit>(raise("Case", "Case", "Failed", vec![("message", V::str(s0)), ("code", V::int(rt.sub((0_i64), (1_i64), At(0, 49486, 49488))?))])) } } };
}

fn xsh_162_case_str_match_result(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(162);
let mut s3 = match { let a0 = (if ((s0 == (7_i64)) || (s1 == "ab")) { "Short" } else { "Empty" }); rt.enter_call(161); let result = xsh_161_size_result(rt, image, a0); result.map_err(|exit| rt.left(exit, 161, At(0, 49581, 49648))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 49581, 49649))) };
let mut s4 = match { let a0 = s1; rt.enter_call(161); let result = xsh_161_size_result(rt, image, a0); result.map_err(|exit| rt.left(exit, 161, At(0, 49667, 49684))) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[162].clone() } };
return Ok::<V, Exit>(V::list(vec![{ let a0 = s3.borrow(); rt.enter_call(27); let result = xsh_27_size_name(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 27, At(0, 49700, 49716))) }?, { let a0 = s4.borrow(); rt.enter_call(27); let result = xsh_27_size_name(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 27, At(0, 49718, 49737))) }?]));
}

fn xsh_163_case_bytes_predicates(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(163);
let mut s3 = image.constants[163].clone();
let mut s4 = V::bytes(s1.as_bytes());
let mut s5 = { let mut items = Vec::with_capacity(6); let item = (if { let a0 = s3.borrow(); let a1 = image.constants[164].borrow(); rt.bytes_starts_with(a0, a1) } { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); let item = (if { let a0 = s3.borrow(); let a1 = image.constants[165].borrow(); rt.bytes_starts_with(a0, a1) } { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); let item = (if { let a0 = s3.borrow(); let a1 = image.constants[166].borrow(); rt.bytes_ends_with(a0, a1) } { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); let item = (if { let a0 = s3.borrow(); let a1 = image.constants[60].borrow(); rt.bytes_ends_with(a0, a1) } { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); let item = (if { let a0 = s4.borrow(); let a1 = image.constants[167].borrow(); rt.bytes_starts_with(a0, a1) } { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); let item = (if { let a0 = s4.borrow(); let a1 = image.constants[168].borrow(); rt.bytes_ends_with(a0, a1) } { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); V::list(items) };
if { let a0 = s3.borrow(); let a1 = image.constants[165].borrow(); rt.bytes_starts_with(a0, a1) } { { let item = V::int((7_i64)); rt.list_push(&mut s5, item); }
 }
if { let a0 = s3.borrow(); let a1 = image.constants[169].borrow(); rt.bytes_ends_with(a0, a1) } { { let item = V::int((8_i64)); rt.list_push(&mut s5, item); }
 }
if { let a0 = s4.borrow(); let a1 = image.constants[167].borrow(); rt.bytes_starts_with(a0, a1) } { { let item = V::int((9_i64)); rt.list_push(&mut s5, item); }
 }
if { let a0 = s4.borrow(); let a1 = image.constants[168].borrow(); rt.bytes_ends_with(a0, a1) } { { let item = V::int((10_i64)); rt.list_push(&mut s5, item); }
 }
{ let item = V::int(rt.add(s3.borrow().bytes_count(), s0, At(0, 50422, 50436))?); rt.list_push(&mut s5, item); }
return Ok(s5);
}

fn xsh_164_case_field_list_store(rt: &mut Runtime<'_>, image: &Image, call_site: CallSite, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(164);
let mut s3 = (if (s0 < (0_i64)) { { (0_i64) } } else if (s0 > (40_i64)) { { (40_i64) } } else { { s0 } });
let mut s4 = rt.rem(s3, (5_i64), At(0, 50768, 50777))?;
let mut s5 = V::concat(&[s1, "!"]);
let mut s6 = V::empty_list();
let mut s7 = V::empty_list();
let mut s8 = V::empty_list();
let mut s9 = (0_i64);
while (s9 < s3) { rt.poll_while(call_site, At(0, 50870, 50971))?; { let item = V::int(rt.add(s9, s4, At(0, 50902, 50910))?); rt.list_push(&mut s6, item); }
{ let item = V::bool((rt.rem(s9, (2_i64), At(0, 50926, 50931))? == (0_i64))); rt.list_push(&mut s7, item); }
{ let item = V::str(s1); rt.list_push(&mut s8, item); }
s9 = { let value = (1_i64); rt.add(s9, value, At(0, 50961, 50968))? };
 }
let mut s10 = { let f0 = s6.clone(); let f1 = s7.clone(); let f2 = s8.clone(); image.shape16.record([f0, f1, f2]) };
let mut s11 = (0_i64);
while (s11 < (3_i64)) { rt.poll_while(call_site, At(0, 51037, 51226))?; let mut s12 = (0_i64);
while (s12 < s3) { rt.poll_while(call_site, At(0, 51072, 51208))?; { let key = s12; let value = V::int(rt.add(s12, s11, At(0, 51113, 51121))?); image.shape16.field_list_store(&mut s10, 0, key, value, At(0, 51096, 51122))?; }
{ let key = s12; let value = V::bool((rt.rem(s11, (2_i64), At(0, 51145, 51153))? == (0_i64))); image.shape16.field_list_store(&mut s10, 1, key, value, At(0, 51128, 51159))?; }
{ let key = s12; let value = s5.clone(); image.shape16.field_list_store(&mut s10, 2, key, value, At(0, 51165, 51190))?; }
s12 = { let value = (1_i64); rt.add(s12, value, At(0, 51196, 51203))? };
 }
s11 = { let value = (1_i64); rt.add(s11, value, At(0, 51213, 51223))? };
 }
let mut s13 = s10.clone();
if (s3 > (0_i64)) { { let key = (0_i64); let value = V::int((77_i64)); image.shape16.field_list_store(&mut s10, 0, key, value, At(0, 51269, 51289))?; }
{ let key = (0_i64); let value = (if rt.list_at(image.shape16.field(s13.borrow(), 1, At(0, 51311, 51323))?, (0_i64), At(0, 51311, 51326))?.bool() { V::bool(false) } else { V::bool(true) }); image.shape16.field_list_store(&mut s10, 1, key, value, At(0, 51293, 51327))?; }
{ let key = (0_i64); let value = image.constants[170].clone(); image.shape16.field_list_store(&mut s10, 2, key, value, At(0, 51331, 51357))?; }
 }
let mut s14 = (0_i64);
let mut s15 = (0_i64);
while (s15 < s3) { rt.poll_while(call_site, At(0, 51391, 51686))?; s14 = { let value = rt.list_int_at(image.shape16.field(s10.borrow(), 0, At(0, 51422, 51433))?, s15, At(0, 51422, 51436))?; rt.add(s14, value, At(0, 51413, 51437))? };
if rt.list_at(image.shape16.field(s10.borrow(), 1, At(0, 51444, 51455))?, s15, At(0, 51444, 51458))?.bool() { s14 = { let value = (3_i64); rt.add(s14, value, At(0, 51461, 51471))? };
 }
s14 = { let value = (rt.list_at(image.shape16.field(s10.borrow(), 2, At(0, 51487, 51497))?, s15, At(0, 51487, 51500))?.text().len() as i64); rt.add(s14, value, At(0, 51478, 51512))? };
if (rt.list_int_at(image.shape16.field(s13.borrow(), 0, At(0, 51519, 51531))?, s15, At(0, 51519, 51534))? == (77_i64)) { s14 = { let value = (1000_i64); rt.add(s14, value, At(0, 51543, 51556))? };
 }
if (rt.list_at(image.shape16.field(s13.borrow(), 1, At(0, 51566, 51578))?, s15, At(0, 51566, 51581))?.bool() != rt.list_at(image.shape16.field(s10.borrow(), 1, At(0, 51585, 51596))?, s15, At(0, 51585, 51599))?.bool()) { s14 = { let value = (100_i64); rt.add(s14, value, At(0, 51602, 51614))? };
 }
if (rt.list_at(image.shape16.field(s13.borrow(), 2, At(0, 51624, 51635))?, s15, At(0, 51624, 51638))?.text() != rt.list_at(image.shape16.field(s10.borrow(), 2, At(0, 51642, 51652))?, s15, At(0, 51642, 51655))?.text()) { s14 = { let value = (10_i64); rt.add(s14, value, At(0, 51658, 51669))? };
 }
s15 = { let value = (1_i64); rt.add(s15, value, At(0, 51676, 51683))? };
 }
return Ok::<i64, Exit>(s14);
}

fn xsh_165_case_bytes_patch_handover(rt: &mut Runtime<'_>, image: &Image, call_site: CallSite, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(165);
let mut s3 = (if (s0 < (0_i64)) { { (0_i64) } } else if (s0 > (60_i64)) { { (60_i64) } } else { { s0 } });
let mut s4 = V::bytes(s1.as_bytes());
let mut s5 = s4.clone();
let mut s6 = image.constants[67].clone();
let mut s7 = (0_i64);
while (s7 < s3) { rt.poll_while(call_site, At(0, 52043, 52128))?; { let offset = rt.rem(s7, (7_i64), At(0, 52093, 52098))?; let patch = s6.borrow(); match rt.bytes_with_handover(&mut s5, offset, patch, At(0, 52071, 52106)) { Some(value) => s5 = value, None => () } };
s7 = { let value = (1_i64); rt.add(s7, value, At(0, 52118, 52125))? };
 }
let mut s10 = match rt.bytes_with(s5.borrow(), (100000_i64), s6.borrow(), At(0, 52144, 52180)) { None => s5.clone(), Some(value) => { let s9 = value; s9.clone() } };
let mut s11 = s5.clone();
{ let offset = (0_i64); let patch = image.constants[171].borrow(); match rt.bytes_with_handover(&mut s5, offset, patch, At(0, 52214, 52244)) { Some(value) => s5 = value, None => () } };
let mut s13 = rt.slice_value(s4.borrow(), Option::<i64>::None, Some((2_i64)), At(0, 52265, 52274))?;
{ let offset = (1_i64); let patch = image.constants[172].borrow(); match rt.bytes_with_handover(&mut s13, offset, patch, At(0, 52284, 52315)) { Some(value) => s13 = value, None => () } };
s5 = match rt.bytes_with(s5.borrow(), (1_i64), (rt.slice_value(s5.borrow(), Option::<i64>::None, Some((1_i64)), At(0, 52357, 52365))?).borrow(), At(0, 52332, 52366)) { None => s5.clone(), Some(value) => { let s15 = value; s15.clone() } };
let mut s17 = match rt.bytes_with(s4.borrow(), (100000_i64), s6.borrow(), At(0, 52388, 52425)) { None => image.constants[38].clone(), Some(value) => { let s16 = value; s16.clone() } };
return Ok::<V, Exit>(V::concat(&[({ let a0 = s4.borrow(); rt.bytes_hex(a0) }).borrow().text(), "|", ({ let a0 = s5.borrow(); rt.bytes_hex(a0) }).borrow().text(), "|", ({ let a0 = s10.borrow(); rt.bytes_hex(a0) }).borrow().text(), "|", ({ let a0 = s11.borrow(); rt.bytes_hex(a0) }).borrow().text(), "|", ({ let a0 = s13.borrow(); rt.bytes_hex(a0) }).borrow().text(), "|", ({ let a0 = s17.borrow(); rt.bytes_hex(a0) }).borrow().text()]));
}

fn xsh_166_case_list_build(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(166);
let len1 = (s1.len() as i64);
let mut s3 = V::list(vec![V::int(s0), V::int(len1)]);
let mut s4 = V::list(vec![V::int(rt.add(s0, (1_i64), At(0, 52742, 52747))?), V::int((4_i64))]);
let mut s5 = { let mut __items = rt.list_builder(4); let item = s3.clone(); __items.splice(item, At(0, 52767, 52772))?; let item = V::int((9_i64)); __items.push(item, At(0, 52774, 52775))?; let item = s4.clone(); __items.splice(item, At(0, 52777, 52782))?; let item = V::int(s0); __items.push(item, At(0, 52784, 52785))?; __items.finish() };
let mut s6 = { let mut __items = rt.list_builder(2); let item = rt.split(s1, ","); __items.splice(item, At(0, 52802, 52818))?; let item = image.constants[173].clone(); __items.push(item, At(0, 52820, 52825))?; __items.finish() };
return Ok({ let mut __items = rt.list_builder(2); let item = s5; __items.splice(item, At(0, 52830, 52836))?; let item = V::int(s6.borrow().list_count()); __items.push(item, At(0, 52838, 52849))?; __items.finish() });
}

fn xsh_167_case_list_build_shared(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(167);
let mut s3 = V::list(vec![V::str(s1), { let mut text = String::new(); let part = V::int(s0); rt.show(&mut text, &part, At(0, 52941, 52942))?; V::string(text) }]);
let mut s4 = { let mut __items = rt.list_builder(2); let item = s3.clone(); __items.splice(item, At(0, 52961, 52968))?; let item = image.constants[80].clone(); __items.push(item, At(0, 52970, 52973))?; __items.finish() };
{ let item = image.constants[82].clone(); rt.list_push(&mut s3, item); }
return Ok({ let mut __items = rt.list_builder(2); let item = s4; __items.splice(item, At(0, 52996, 53002))?; let item = s3; __items.splice(item, At(0, 53004, 53011))?; __items.finish() });
}

fn xsh_168_case_list_build_alias(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(168);
let len1 = (s1.len() as i64);
let mut s3 = image.constants[174].clone();
let mut s4 = { let mut __items = rt.list_builder(2); let item = s3.clone(); __items.splice(item, At(0, 53179, 53186))?; let item = V::int(s0); __items.push(item, At(0, 53188, 53189))?; __items.finish() };
{ let key = (0_i64); let value = V::int((99_i64)); rt.list_store(&mut s3, key, value, At(0, 53193, 53208))?; }
{ let item = V::int((100_i64)); rt.list_push(&mut s3, item); }
return Ok({ let mut items = Vec::with_capacity(6); let item = V::int(rt.list_int_at(s4.borrow(), (0_i64), At(0, 53229, 53237))?); items.push(item); let item = V::int(s4.borrow().list_int_count()); items.push(item); let item = V::int(rt.list_int_at(s3.borrow(), (0_i64), At(0, 53252, 53261))?); items.push(item); let item = V::int(s3.borrow().list_int_count()); items.push(item); let item = V::int(rt.list_int_at(s4.borrow(), (20_i64), At(0, 53277, 53286))?); items.push(item); let item = V::int(len1); items.push(item); V::list(items) });
}

fn xsh_169_path_join_case(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(169);
let mut s3 = { let mut __path: Vec<u8> = Vec::new(); let part = s0.to_owned(); rt.path_value(&mut __path, part.borrow(), At(0, 53425, 53431))?; rt.path_text(&mut __path, "/"); let part = V::str(s1); rt.path_value(&mut __path, part.borrow(), At(0, 53434, 53438))?; rt.path_text(&mut __path, ".sock"); rt.path_finish(__path, At(0, 53421, 53445))? };
let mut s4 = { let mut __path: Vec<u8> = Vec::new(); let part = s3.clone(); rt.path_value(&mut __path, part.borrow(), At(0, 53465, 53471))?; rt.path_text(&mut __path, "/run"); rt.path_finish(__path, At(0, 53461, 53477))? };
let mut s5 = { let a0 = s3.borrow(); rt.path_method(a0, "display", vec![], At(0, 53492, 53508))? };
let mut s6 = { let a0 = s0; rt.path_method(a0, "display", vec![], At(0, 53530, 53546))? };
return Ok({ let mut text = String::new(); text.push_str(s5.text()); text.push_str("|"); text.push_str(({ let a0 = s4.borrow(); rt.path_method(a0, "name", vec![], At(0, 53560, 53573))? }).borrow().text()); text.push_str("|"); text.push_str(s6.text()); V::string(text) });
}

fn xsh_170_case_path_format(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(170);
let mut s3 = image.constants[175].clone();
let mut s4 = image.constants[176].clone();
let mut s5 = { let mut __path: Vec<u8> = Vec::new(); let part = s3.clone(); rt.path_value(&mut __path, part.borrow(), At(0, 53719, 53727))?; rt.path_text(&mut __path, "/"); let part = V::int(s0); rt.path_value(&mut __path, part.borrow(), At(0, 53730, 53731))?; rt.path_text(&mut __path, "/"); let part = V::str(s1); rt.path_value(&mut __path, part.borrow(), At(0, 53734, 53738))?; rt.path_finish(__path, At(0, 53715, 53740))? };
let mut s6 = { let a0 = s5.borrow(); rt.path_method(a0, "display", vec![], At(0, 53755, 53773))? };
return Ok({ let mut text = String::new(); text.push_str(({ let a0 = s3.borrow(); let a1 = s1; rt.enter_call(169); let result = xsh_169_path_join_case(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 169, At(0, 53779, 53809))) }?).borrow().text()); text.push_str(";"); text.push_str(({ let a0 = s4.borrow(); let a1 = s1; rt.enter_call(169); let result = xsh_169_path_join_case(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 169, At(0, 53812, 53842))) }?).borrow().text()); text.push_str(";"); text.push_str(s6.text()); text.push_str(";"); text.push_str(({ let a0 = s5.borrow(); rt.path_method(a0, "name", vec![], At(0, 53853, 53868))? }).borrow().text()); V::string(text) });
}

fn xsh_171_error_param_label(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(171);
return Ok({ let subject = s0.to_owned(); if subject.borrow().error_is("Case", "Failed") && subject.borrow().error_field("message").is_some() && subject.borrow().error_field("code").is_some() { let field2 = subject.borrow().error_field("message").expect("a checked error field"); let mut s2 = field2; let field3 = subject.borrow().error_field("code").expect("a checked error field"); let mut s3 = field3.borrow().int(); { { let mut text = String::new(); let part = V::int(s3); rt.show(&mut text, &part, At(0, 54053, 54057))?; text.push_str(":"); text.push_str(s2.text()); V::string(text) } } } else if subject.borrow().error_is("OtherCase", "Boom") { { image.constants[177].clone() } } else { { { let base = s0.to_owned(); let element = rt.error_value_field(base.borrow(), "message", At(0, 54111, 54126))?.to_owned(); element } } } });
}

fn xsh_172_error_param_message(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(172);
return Ok({ let base = s0.to_owned(); let element = rt.error_value_field(base.borrow(), "message", At(0, 54186, 54201))?.to_owned(); element });
}

fn xsh_173_case_error_param(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(173);
let mut s5 = { let s3 = V::str(s1); { let s4 = s0; error_value("Case", "Case", "Failed", vec![("message", s3.clone()), ("code", V::int(s4))]) } };
let mut s6 = error_value("OtherCase", "OtherCase", "Boom", vec![("message", V::str(s1))]);
return Ok({ let mut text = String::new(); text.push_str(({ let a0 = s5.borrow(); rt.enter_call(171); let result = xsh_171_error_param_label(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 171, At(0, 54347, 54373))) }?).borrow().text()); text.push_str("|"); text.push_str(({ let a0 = s6.borrow(); rt.enter_call(171); let result = xsh_171_error_param_label(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 171, At(0, 54376, 54400))) }?).borrow().text()); text.push_str("|"); text.push_str(({ let a0 = s5.borrow(); rt.enter_call(172); let result = xsh_172_error_param_message(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 172, At(0, 54403, 54431))) }?).borrow().text()); text.push_str("|"); text.push_str(({ let base = s6.clone(); let element = rt.error_value_field(base.borrow(), "message", At(0, 54434, 54447))?.to_owned(); element }).borrow().text()); V::string(text) });
}

fn xsh_174_case_print(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(174);
let len1 = (s1.len() as i64);
{ let mut line = String::new(); let value = { let mut text = String::new(); text.push_str("n="); let part = V::int(s0); rt.show(&mut text, &part, At(0, 54572, 54573))?; text.push_str(" text="); text.push_str(s1); V::string(text) }; rt.show(&mut line, &value, At(0, 54561, 54588))?; rt.print_stdout(&line); }
if (s0 == (7_i64)) { { let mut line = String::new(); let value = { let mut text = String::new(); text.push_str("seven"); V::string(text) }; rt.show(&mut line, &value, At(0, 54602, 54616))?; rt.print_stderr(&line); }
 }
return Ok(rt.add(s0, len1, At(0, 54621, 54640))?);
}

fn xsh_175_case_abort(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(175);
let len1 = (s1.len() as i64);
if (s0 >= (0_i64)) { if (s0 == (7_i64)) { let _ = { let status = (256_i64); return Err(rt.abort(status, At(0, 54782, 54790))) };
 }
return Ok(rt.add(s0, len1, At(0, 54797, 54816))?);
 } else { return Ok({ let status = (2_i64); return Err(rt.abort(status, At(0, 54832, 54839))) });
 }
unreachable!("a body without a value")
}

fn xsh_176_case_defer(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(176);
let len1 = (s1.len() as i64);
let mut s3 = V::empty_list();
if (s0 > rt.sub((0_i64), (100_i64), At(0, 55004, 55008))?) { { match {
let mut s4: i64 = 0;
let mut __d0 = false;
let mut __d1 = false;
let __outcome: Result<Flow<(), V>, Exit> = (|| -> Result<Flow<(), V>, Exit> {
__d0 = true;
s4 = len1;
__d1 = true;
if (s4 < (2_i64)) { { let item = V::int((10_i64)); rt.list_push(&mut s3, item); }
 } else { { let item = V::int((20_i64)); rt.list_push(&mut s3, item); }
 }
let value = { () }; Ok(Flow::Normal(value))
})();
let mut __failed: bool = match &__outcome { Err(exit) => rt.exit_leaves_with_error(exit), Ok(Flow::Return(Err(exit))) => rt.exit_leaves_with_error(exit), _ => false };
let __primary_failed = matches!(&__outcome, Err(_) | Ok(Flow::Return(Err(_))));
let mut __cleanup: Option<Exit> = None;
if __d1 {
    match (|| -> Result<(), Exit> { let _ = { { let item = V::int(s4); rt.list_push(&mut s3, item); }
 };  Ok(()) })() {
        Ok(()) => {}
        Err(exit) => {
            let error = rt.defer_failure(exit, At(0, 55075, 55103));
            __failed = true;
            if __cleanup.is_none() && __primary_failed { rt.report_cleanup_error(&error, At(0, 55075, 55103)); } else if __cleanup.is_none() { __cleanup = Some(rt.cleanup_exit_result(error)); } else { rt.report_cleanup_error(&error, At(0, 55075, 55103)); }
        }
    }
}
if __d0 {
    match (|| -> Result<(), Exit> { let _ = { { let item = V::int(s0); rt.list_push(&mut s3, item); }
 };  Ok(()) })() {
        Ok(()) => {}
        Err(exit) => {
            let error = rt.defer_failure(exit, At(0, 55015, 55038));
            __failed = true;
            if __cleanup.is_none() && __primary_failed { rt.report_cleanup_error(&error, At(0, 55015, 55038)); } else if __cleanup.is_none() { __cleanup = Some(rt.cleanup_exit_result(error)); } else { rt.report_cleanup_error(&error, At(0, 55015, 55038)); }
        }
    }
}
match __cleanup { Some(exit) => Err(exit), None => __outcome }
} { Ok(Flow::Normal(value)) => value, Ok(Flow::Return(result)) => { return result }, Ok(Flow::Break) => { unreachable!("break outside a loop") }, Ok(Flow::Continue) => { unreachable!("continue outside a loop") }, Err(exit) => return Err(exit) } } }
return Ok::<V, Exit>(s3);
}

fn xsh_177_case_defer_loop(rt: &mut Runtime<'_>, image: &Image, call_site: CallSite, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(177);
let mut s3 = V::empty_list();
let mut s4 = (0_i64);
while (s4 < (3_i64)) { rt.poll_while(call_site, At(0, 55298, 55415))?; { match {
let mut __d0 = false;
let __outcome: Result<Flow<(), V>, Exit> = (|| -> Result<Flow<(), V>, Exit> {
__d0 = true;
s4 = { let value = (1_i64); rt.add(s4, value, At(0, 55343, 55350))? };
if ((s4 > s0) || (s1 == "stop")) { return Ok(Flow::Break);
 }
{ let item = V::int(rt.add((100_i64), s4, At(0, 55403, 55410))?); rt.list_push(&mut s3, item); }
let value = { () }; Ok(Flow::Normal(value))
})();
let mut __failed: bool = match &__outcome { Err(exit) => rt.exit_leaves_with_error(exit), Ok(Flow::Return(Err(exit))) => rt.exit_leaves_with_error(exit), _ => false };
let __primary_failed = matches!(&__outcome, Err(_) | Ok(Flow::Return(Err(_))));
let mut __cleanup: Option<Exit> = None;
if __d0 {
    match (|| -> Result<(), Exit> { let _ = { { let item = V::int(s4); rt.list_push(&mut s3, item); }
 };  Ok(()) })() {
        Ok(()) => {}
        Err(exit) => {
            let error = rt.defer_failure(exit, At(0, 55316, 55339));
            __failed = true;
            if __cleanup.is_none() && __primary_failed { rt.report_cleanup_error(&error, At(0, 55316, 55339)); } else if __cleanup.is_none() { __cleanup = Some(rt.cleanup_exit_result(error)); } else { rt.report_cleanup_error(&error, At(0, 55316, 55339)); }
        }
    }
}
match __cleanup { Some(exit) => Err(exit), None => __outcome }
} { Ok(Flow::Normal(value)) => value, Ok(Flow::Return(result)) => { return result }, Ok(Flow::Break) => { break }, Ok(Flow::Continue) => { continue }, Err(exit) => return Err(exit) } } }
return Ok::<V, Exit>(s3);
}

fn xsh_178_defer_fallible(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(178);
let len1 = (s1.len() as i64);
if (s0 < (0_i64)) { return Err::<i64, Exit>({ let s3 = V::str(s1); { let s4 = s0; raise("Case", "Case", "Failed", vec![("message", s3), ("code", V::int(s4))]) } });
 }
return Ok::<i64, Exit>(rt.add(s0, len1, At(0, 55553, 55572))?);
}

fn xsh_179_case_defer_flow(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(179);
let mut s3 = V::empty_list();
let mut s5 = { let result = { match {
let mut s4: i64 = 0;
let mut __d0 = false;
let mut __d1 = false;
let mut __d2 = false;
let __outcome: Result<Flow<V, V>, Exit> = (|| -> Result<Flow<V, V>, Exit> {
__d0 = true;
__d1 = true;
s4 = match { let a0 = s0; let a1 = s1; rt.enter_call(178); let result = xsh_178_defer_fallible(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 178, At(0, 55832, 55855))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 55832, 55856))) };
__d2 = true;
{ let item = V::int((3_i64)); rt.list_push(&mut s3, item); }
let value = { V::int(s4) }; Ok(Flow::Normal(value))
})();
let mut __failed: bool = match &__outcome { Err(exit) => rt.exit_leaves_with_error(exit), Ok(Flow::Return(Err(exit))) => rt.exit_leaves_with_error(exit), _ => false };
let __primary_failed = matches!(&__outcome, Err(_) | Ok(Flow::Return(Err(_))));
let mut __cleanup: Option<Exit> = None;
if __d2 {
    match (|| -> Result<(), Exit> { let _ = { { let item = V::int((2_i64)); rt.list_push(&mut s3, item); }
 };  Ok(()) })() {
        Ok(()) => {}
        Err(exit) => {
            let error = rt.defer_failure(exit, At(0, 55861, 55884));
            __failed = true;
            if __cleanup.is_none() && __primary_failed { rt.report_cleanup_error(&error, At(0, 55861, 55884)); } else if __cleanup.is_none() { __cleanup = Some(rt.cleanup_exit_result(error)); } else { rt.report_cleanup_error(&error, At(0, 55861, 55884)); }
        }
    }
}
if __d1 && __failed {
    match (|| -> Result<(), Exit> { let _ = { { let item = V::int((4_i64)); rt.list_push(&mut s3, item); }
 };  Ok(()) })() {
        Ok(()) => {}
        Err(exit) => {
            let error = rt.defer_failure(exit, At(0, 55790, 55816));
            __failed = true;
            if __cleanup.is_none() && __primary_failed { rt.report_cleanup_error(&error, At(0, 55790, 55816)); } else if __cleanup.is_none() { __cleanup = Some(rt.cleanup_exit_result(error)); } else { rt.report_cleanup_error(&error, At(0, 55790, 55816)); }
        }
    }
}
if __d0 {
    match (|| -> Result<(), Exit> { let _ = { { let item = V::int((1_i64)); rt.list_push(&mut s3, item); }
 };  Ok(()) })() {
        Ok(()) => {}
        Err(exit) => {
            let error = rt.defer_failure(exit, At(0, 55763, 55786));
            __failed = true;
            if __cleanup.is_none() && __primary_failed { rt.report_cleanup_error(&error, At(0, 55763, 55786)); } else if __cleanup.is_none() { __cleanup = Some(rt.cleanup_exit_result(error)); } else { rt.report_cleanup_error(&error, At(0, 55763, 55786)); }
        }
    }
}
match __cleanup { Some(exit) => Err(exit), None => __outcome }
} { Ok(Flow::Normal(value)) => Ok::<V, Exit>(value), Ok(Flow::Return(result)) => { return result }, Ok(Flow::Break) => { unreachable!("break outside a loop") }, Ok(Flow::Continue) => { unreachable!("continue outside a loop") }, Err(exit) => Err(rt.captured(exit)) } }; rt.settle(result)? };
{ let subject = s5.clone(); match subject.borrow().result_ok(false) { Some(value) => { let mut s6 = value.borrow().int(); return Ok::<V, Exit>({ let mut __items = rt.list_builder(2); let item = s3; __items.splice(item, At(0, 55951, 55957))?; let item = V::int(s6); __items.push(item, At(0, 55959, 55964))?; __items.finish() });
 }, None => { return Ok::<V, Exit>(s3);
 } } }
unreachable!("a body without a value")
}

fn xsh_180_case_try(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(180);
let mut s3 = { let result = { match {
let __outcome: Result<Flow<V, V>, Exit> = (|| -> Result<Flow<V, V>, Exit> {
let value = { V::int({ let left = match { let a0 = s0; let a1 = s1; rt.enter_call(178); let result = xsh_178_defer_fallible(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 178, At(0, 56073, 56096))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 56073, 56097))) }; let right = (1_i64); rt.add(left, right, At(0, 56073, 56101))? }) }; Ok(Flow::Normal(value))
})();
let mut __failed: bool = match &__outcome { Err(exit) => rt.exit_leaves_with_error(exit), Ok(Flow::Return(Err(exit))) => rt.exit_leaves_with_error(exit), _ => false };
let __primary_failed = matches!(&__outcome, Err(_) | Ok(Flow::Return(Err(_))));
let mut __cleanup: Option<Exit> = None;
match __cleanup { Some(exit) => Err(exit), None => __outcome }
} { Ok(Flow::Normal(value)) => Ok::<V, Exit>(value), Ok(Flow::Return(result)) => { return result }, Ok(Flow::Break) => { unreachable!("break outside a loop") }, Ok(Flow::Continue) => { unreachable!("continue outside a loop") }, Err(exit) => Err(rt.captured(exit)) } }; rt.settle(result)? };
let mut s4 = { let result = { match {
let __outcome: Result<Flow<V, V>, Exit> = (|| -> Result<Flow<V, V>, Exit> {
let value = { match { let a0 = rt.sub(s0, (2_i64), At(0, 56137, 56142))?; let a1 = s1; rt.enter_call(178); let result = xsh_178_defer_fallible(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 178, At(0, 56122, 56149))) }.map(V::int) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 56122, 56150))) } }; Ok(Flow::Normal(value))
})();
let mut __failed: bool = match &__outcome { Err(exit) => rt.exit_leaves_with_error(exit), Ok(Flow::Return(Err(exit))) => rt.exit_leaves_with_error(exit), _ => false };
let __primary_failed = matches!(&__outcome, Err(_) | Ok(Flow::Return(Err(_))));
let mut __cleanup: Option<Exit> = None;
match __cleanup { Some(exit) => Err(exit), None => __outcome }
} { Ok(Flow::Normal(value)) => Ok::<V, Exit>(value), Ok(Flow::Return(result)) => { return result }, Ok(Flow::Break) => { unreachable!("break outside a loop") }, Ok(Flow::Continue) => { unreachable!("continue outside a loop") }, Err(exit) => Err(rt.captured(exit)) } }; rt.settle(result)? };
{ let subject = s3.clone(); match subject.borrow().result_ok(false) { Some(value) => { let mut s5 = value.borrow().int(); return Ok::<V, Exit>(V::list(vec![V::int(s5), match unwrap(s4) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; V::int(rt.sub((0_i64), (1_i64), At(0, 56198, 56200))?) } }]));
 }, None => { return Ok::<V, Exit>(V::list(vec![V::int(rt.sub((0_i64), (1_i64), At(0, 56216, 56218))?), V::int((2_i64))]));
 } } }
unreachable!("a body without a value")
}

fn xsh_181_defer_action_fails(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<(), Exit> {
let _profile_frame = rt.profile_frame(181);
if (s0 < (0_i64)) { return Err::<(), Exit>({ let s3 = V::str(s1); { let s4 = s0; raise("Case", "Case", "Failed", vec![("message", s3), ("code", V::int(s4))]) } });
 }
return Ok::<(), Exit>(());
}

fn xsh_182_case_defer_failure(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(182);
let len1 = (s1.len() as i64);
{
let mut __d0 = false;
let __outcome: Result<Flow<(), i64>, Exit> = (|| -> Result<Flow<(), i64>, Exit> {
__d0 = true;
if (s0 == (7_i64)) { return Ok(Flow::Return(Err::<i64, Exit>({ let s3 = image.constants[178].clone(); { let s4 = s0; raise("Case", "Case", "Failed", vec![("message", s3.clone()), ("code", V::int(s4))]) } })));
 }
return Ok(Flow::Return(Ok::<i64, Exit>(len1)));
Ok(Flow::Normal(()))
})();
let mut __failed: bool = match &__outcome { Err(exit) => rt.exit_leaves_with_error(exit), Ok(Flow::Return(Err(exit))) => rt.exit_leaves_with_error(exit), _ => false };
let __primary_failed = matches!(&__outcome, Err(_) | Ok(Flow::Return(Err(_))));
let mut __cleanup: Option<Exit> = None;
if __d0 {
    match (|| -> Result<(), Exit> { let _ = match { let a0 = s0; let a1 = s1; rt.enter_call(181); let result = xsh_181_defer_action_fails(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 181, At(0, 56517, 56544))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 56517, 56544))) };  Ok(()) })() {
        Ok(()) => {}
        Err(exit) => {
            let error = rt.defer_failure(exit, At(0, 56511, 56545));
            __failed = true;
            if __cleanup.is_none() && __primary_failed { rt.report_cleanup_error(&error, At(0, 56511, 56545)); } else if __cleanup.is_none() { __cleanup = Some(rt.cleanup_exit_result(error)); } else { rt.report_cleanup_error(&error, At(0, 56511, 56545)); }
        }
    }
}
if let Some(exit) = __cleanup { return Err(exit); } match __outcome { Ok(Flow::Normal(())) => {}, Ok(Flow::Return(result)) => { return result }, Ok(Flow::Break) => { unreachable!("break outside a loop") }, Ok(Flow::Continue) => { unreachable!("continue outside a loop") }, Err(exit) => return Err(exit) }
}
unreachable!("a body without a value")
}

fn xsh_183_case_defer_block_failure(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(183);
let len1 = (s1.len() as i64);
{
let mut __d0 = false;
let __outcome: Result<Flow<(), i64>, Exit> = (|| -> Result<Flow<(), i64>, Exit> {
__d0 = true;
return Ok(Flow::Return(Ok::<i64, Exit>(len1)));
Ok(Flow::Normal(()))
})();
let mut __failed: bool = match &__outcome { Err(exit) => rt.exit_leaves_with_error(exit), Ok(Flow::Return(Err(exit))) => rt.exit_leaves_with_error(exit), _ => false };
let __primary_failed = matches!(&__outcome, Err(_) | Ok(Flow::Return(Err(_))));
let mut __cleanup: Option<Exit> = None;
if __d0 {
    match (|| -> Result<(), Exit> { let _ = { match { let a0 = s0; let a1 = s1; rt.enter_call(181); let result = xsh_181_defer_action_fails(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 181, At(0, 56718, 56745))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 56718, 56745))) };
 };  Ok(()) })() {
        Ok(()) => {}
        Err(exit) => {
            let error = rt.defer_failure(exit, At(0, 56710, 56748));
            __failed = true;
            if __cleanup.is_none() && __primary_failed { rt.report_cleanup_error(&error, At(0, 56710, 56748)); } else if __cleanup.is_none() { __cleanup = Some(rt.cleanup_exit_result(error)); } else { rt.report_cleanup_error(&error, At(0, 56710, 56748)); }
        }
    }
}
if let Some(exit) = __cleanup { return Err(exit); } match __outcome { Ok(Flow::Normal(())) => {}, Ok(Flow::Return(result)) => { return result }, Ok(Flow::Break) => { unreachable!("break outside a loop") }, Ok(Flow::Continue) => { unreachable!("continue outside a loop") }, Err(exit) => return Err(exit) }
}
unreachable!("a body without a value")
}

fn xsh_184_case_defer_return(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(184);
let len1 = (s1.len() as i64);
{
let mut __d0 = false;
let __outcome: Result<Flow<(), i64>, Exit> = (|| -> Result<Flow<(), i64>, Exit> {
__d0 = true;
if (s0 == (0_i64)) { return Ok(Flow::Return(Ok::<i64, Exit>(len1)));
 }
return Ok(Flow::Return(Ok::<i64, Exit>(s0)));
Ok(Flow::Normal(()))
})();
let mut __failed: bool = match &__outcome { Err(exit) => rt.exit_leaves_with_error(exit), Ok(Flow::Return(Err(exit))) => rt.exit_leaves_with_error(exit), _ => false };
let __primary_failed = matches!(&__outcome, Err(_) | Ok(Flow::Return(Err(_))));
let mut __cleanup: Option<Exit> = None;
if __d0 {
    match (|| -> Result<(), Exit> { let _ = { if (s0 == (0_i64)) { let _ = { let status = (4_i64); return Err(rt.abort(status, At(0, 56852, 56858))) };
 }
 };  Ok(()) })() {
        Ok(()) => {}
        Err(exit) => {
            let error = rt.defer_failure(exit, At(0, 56844, 56873));
            __failed = true;
            if __cleanup.is_none() && __primary_failed { rt.report_cleanup_error(&error, At(0, 56844, 56873)); } else if __cleanup.is_none() { __cleanup = Some(rt.cleanup_exit_result(error)); } else { rt.report_cleanup_error(&error, At(0, 56844, 56873)); }
        }
    }
}
if let Some(exit) = __cleanup { return Err(exit); } match __outcome { Ok(Flow::Normal(())) => {}, Ok(Flow::Return(result)) => { return result }, Ok(Flow::Break) => { unreachable!("break outside a loop") }, Ok(Flow::Continue) => { unreachable!("continue outside a loop") }, Err(exit) => return Err(exit) }
}
unreachable!("a body without a value")
}

fn xsh_185_defer_box_copy(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>, s1: i64) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(185);
{
let mut s3: V = V::unit();
let mut __d0 = false;
let __outcome: Result<Flow<(), i64>, Exit> = (|| -> Result<Flow<(), i64>, Exit> {
s3 = s0.to_owned();
__d0 = true;
{ let item = V::int((100_i64)); image.shape17.push(&mut s3, 0, item, At(0, 57083, 57102))?; }
return Ok(Flow::Return(Ok::<i64, Exit>(rt.add(image.shape17.field(s3.borrow(), 0, At(0, 57107, 57116))?.list_int_count(), (image.shape17.field(s3.borrow(), 1, At(0, 57125, 57134))?.text().len() as i64), At(0, 57107, 57145))?)));
Ok(Flow::Normal(()))
})();
let mut __failed: bool = match &__outcome { Err(exit) => rt.exit_leaves_with_error(exit), Ok(Flow::Return(Err(exit))) => rt.exit_leaves_with_error(exit), _ => false };
let __primary_failed = matches!(&__outcome, Err(_) | Ok(Flow::Return(Err(_))));
let mut __cleanup: Option<Exit> = None;
if __d0 {
    match (|| -> Result<(), Exit> { let _ = { { let item = V::int(s1); image.shape17.push(&mut s3, 0, item, At(0, 57062, 57078))?; }
 };  Ok(()) })() {
        Ok(()) => {}
        Err(exit) => {
            let error = rt.defer_failure(exit, At(0, 57054, 57081));
            __failed = true;
            if __cleanup.is_none() && __primary_failed { rt.report_cleanup_error(&error, At(0, 57054, 57081)); } else if __cleanup.is_none() { __cleanup = Some(rt.cleanup_exit_result(error)); } else { rt.report_cleanup_error(&error, At(0, 57054, 57081)); }
        }
    }
}
if let Some(exit) = __cleanup { return Err(exit); } match __outcome { Ok(Flow::Normal(())) => {}, Ok(Flow::Return(result)) => { return result }, Ok(Flow::Break) => { unreachable!("break outside a loop") }, Ok(Flow::Continue) => { unreachable!("continue outside a loop") }, Err(exit) => return Err(exit) }
}
unreachable!("a body without a value")
}

fn xsh_186_case_defer_taken(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(186);
let len1 = (s1.len() as i64);
let mut s3 = { let f0 = V::list(vec![V::int(s0)]); let f1 = V::str(s1); image.shape17.record([f0, f1]) };
return { let a0 = s3.borrow(); let a1 = len1; rt.enter_call(185); let result = xsh_185_defer_box_copy(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 185, At(0, 57245, 57281))) };
}

fn xsh_187_case_module_unpack(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(187);
let mut s3 = V::bytes(s1.as_bytes());
let mut s4 = (if (s0 < (1_i64)) { { (2_i64) } } else if (s0 > (8_i64)) { { (8_i64) } } else { { s0 } });
let mut s5 = (if (s0 < (0_i64)) { { (0_i64) } } else if (s0 > (3_i64)) { { (3_i64) } } else { { s0 } });
let mut s6 = match unwrap({ let a0 = s3.clone(); let a1 = V::int(s4); let a2 = V::int(s5); rt.module_call(RuntimeOp::BytesUnpackBe, vec![Some(a0), Some(a1), Some(a2)], At(0, 57644, 57680), 0u8) }?).map(|value| value.borrow().int()) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 57644, 57681))) };
let mut s7 = match unwrap({ let a0 = s3.clone(); let a1 = V::int((2_i64)); let a2 = V::int(s5); rt.module_call(RuntimeOp::BytesUnpackLe, vec![Some(a0), Some(a1), Some(a2)], At(0, 57697, 57729), 0u8) }?).map(|value| value.borrow().int()) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 57697, 57730))) };
let mut s8 = match unwrap({ let a0 = s3.clone(); let a1 = V::int((2_i64)); rt.module_call(RuntimeOp::BytesUnpackBe, vec![Some(a0), Some(a1)], At(0, 57749, 57773), 0u8) }?).map(|value| value.borrow().int()) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 57749, 57774))) };
return Ok::<V, Exit>({ let mut items = Vec::with_capacity(6); let item = V::int(s6); items.push(item); let item = V::int(s7); items.push(item); let item = V::int(s8); items.push(item); let item = V::int(s4); items.push(item); let item = V::int(s5); items.push(item); let item = V::int(s3.borrow().bytes_count()); items.push(item); V::list(items) });
}

fn xsh_188_case_module_crypto(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(188);
let mut s3 = image.constants[179].clone();
let mut s4 = V::bytes(s1.as_bytes());
let mut s5 = match unwrap({ let a0 = s3.clone(); rt.module_call(RuntimeOp::CryptoEd25519Public, vec![Some(a0)], At(0, 57997, 58024), 0u8) }?) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[68].clone() } };
let mut s6 = match unwrap({ let a0 = s3.clone(); let a1 = s4.clone(); rt.module_call(RuntimeOp::CryptoEd25519Sign, vec![Some(a0), Some(a1)], At(0, 58050, 58084), 0u8) }?) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[68].clone() } };
let mut s7 = match unwrap({ let a0 = s4.clone(); let a1 = s5.clone(); let a2 = s6.clone(); rt.module_call(RuntimeOp::CryptoEd25519Verify, vec![Some(a0), Some(a1), Some(a2)], At(0, 58109, 58158), 0u8) }?).map(|value| value.borrow().bool()) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; false } };
let mut s8 = match unwrap({ let a0 = rt.bytes_concat((V::list(vec![s4.clone(), image.constants[180].clone()])).borrow(), At(0, 58207, 58236))?; let a1 = s5.clone(); let a2 = s6.clone(); rt.module_call(RuntimeOp::CryptoEd25519Verify, vec![Some(a0), Some(a1), Some(a2)], At(0, 58185, 58256), 0u8) }?).map(|value| value.borrow().bool()) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; false } };
let mut s9 = match unwrap({ let a0 = s4.clone(); let a1 = image.constants[181].clone(); let a2 = s6.clone(); rt.module_call(RuntimeOp::CryptoEd25519Verify, vec![Some(a0), Some(a1), Some(a2)], At(0, 58282, 58333), 0u8) }?).map(|value| value.borrow().bool()) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; false } };
let mut s10 = match unwrap({ let a0 = s3.clone(); rt.module_call(RuntimeOp::CryptoX25519Public, vec![Some(a0)], At(0, 58359, 58385), 0u8) }?) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[68].clone() } };
let mut s11 = match rt.bytes_from_ints(image.constants[182].borrow(), At(0, 58405, 58502)) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[68].clone() } };
let mut s12 = match rt.bytes_from_ints(image.constants[183].borrow(), At(0, 58522, 58683)) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[68].clone() } };
let mut s13 = match unwrap({ let a0 = s11.clone(); let a1 = image.constants[184].clone(); let a2 = s12.clone(); rt.module_call(RuntimeOp::CryptoHmacSha256Verify, vec![Some(a0), Some(a1), Some(a2)], At(0, 58707, 58755), 0u8) }?).map(|value| value.borrow().bool()) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; false } };
let mut s14 = match unwrap({ let a0 = s11.clone(); let a1 = image.constants[185].clone(); let a2 = s12.clone(); rt.module_call(RuntimeOp::CryptoHmacSha256Verify, vec![Some(a0), Some(a1), Some(a2)], At(0, 58782, 58831), 0u8) }?).map(|value| value.borrow().bool()) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; false } };
return Ok({ let mut items = Vec::with_capacity(7); let item = V::bool(s7); items.push(item); let item = V::bool(s8); items.push(item); let item = V::bool(s9); items.push(item); let item = V::bool((s10.borrow().bytes_count() == (32_i64))); items.push(item); let item = V::bool(s13); items.push(item); let item = V::bool(s14); items.push(item); let item = V::bool((s0 < (0_i64))); items.push(item); V::list(items) });
}

fn xsh_189_case_module_hmac(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(189);
let mut s3 = match rt.bytes_from_ints(image.constants[182].borrow(), At(0, 59007, 59104)) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 59007, 59105))) };
let mut s4 = match unwrap({ let a0 = s3.clone(); let a1 = V::bytes(s1.as_bytes()); rt.module_call(RuntimeOp::CryptoHmacSha256, vec![Some(a0), Some(a1)], At(0, 59121, 59167), 0u8) }?) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 59121, 59168))) };
let _ = s4.clone();
let mut s5 = match rt.bytes_from_ints(image.constants[183].borrow(), At(0, 59198, 59359)) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 59198, 59360))) };
let mut s6 = match unwrap({ let a0 = s3.clone(); let a1 = image.constants[184].clone(); let a2 = s5.clone(); rt.module_call(RuntimeOp::CryptoHmacSha256Verify, vec![Some(a0), Some(a1), Some(a2)], At(0, 59377, 59425), 0u8) }?).map(|value| value.borrow().bool()) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 59377, 59426))) };
let mut s7 = match unwrap({ let a0 = s3.clone(); let a1 = V::bytes(s1.as_bytes()); let a2 = s5.clone(); rt.module_call(RuntimeOp::CryptoHmacSha256Verify, vec![Some(a0), Some(a1), Some(a2)], At(0, 59444, 59502), 0u8) }?).map(|value| value.borrow().bool()) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 59444, 59503))) };
return Ok::<V, Exit>(V::list(vec![V::bool(s6), V::bool(s7), V::bool((s1 == "Hi There")), V::bool((s0 < (0_i64)))]));
}

fn xsh_190_case_module_json(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(190);
let mut s3 = { let f0 = V::int(s0); let f1 = V::str(s1); let f2 = V::bool((s1 == "")); let f3 = V::list(vec![V::bool((s0 > (0_i64))), V::bool((s0 < (3_i64)))]); image.shape18.record([f0, f2, f3, f1]) };
let mut s4 = match unwrap({ let a0 = s3.clone(); rt.module_call(RuntimeOp::JsonEncode, vec![Some(a0)], At(0, 59724, 59742), 0u8) }?) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 59724, 59743))) };
let mut s7 = match unwrap({ let a0 = s3.clone(); let a1 = V::bool(true); rt.module_call(RuntimeOp::JsonEncode, vec![Some(a0), Some(a1)], At(0, 59759, 59791), 0u8) }?) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 59759, 59792))) };
let mut s11 = match unwrap({ let a0 = s3.clone(); let a1 = V::bool(true); let a2 = V::bool(true); rt.module_call(RuntimeOp::JsonEncode, vec![Some(a0), Some(a1), Some(a2)], At(0, 59807, 59859), 0u8) }?) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 59807, 59860))) };
let mut s14 = match unwrap({ let a0 = s3.clone(); let a3 = V::bool(true); rt.module_call(RuntimeOp::JsonEncode, vec![Some(a0), None, None, Some(a3)], At(0, 59876, 59908), 0u8) }?) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 59876, 59909))) };
let mut s17 = match unwrap({ let a0 = s3.clone(); let a4 = image.constants[186].clone(); rt.module_call(RuntimeOp::JsonEncode, vec![Some(a0), None, None, None, Some(a4)], At(0, 59926, 59976), 0u8) }?) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 59926, 59977))) };
return Ok::<V, Exit>({ let mut items = Vec::with_capacity(5); let item = s4; items.push(item); let item = s7; items.push(item); let item = s11; items.push(item); let item = s14; items.push(item); let item = s17; items.push(item); V::list(items) });
}

fn xsh_191_case_module_hash(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(191);
let mut s3 = V::bytes(s1.as_bytes());
let _ = { let a0 = s3.clone(); rt.module_call(RuntimeOp::HashSha256, vec![Some(a0)], At(0, 60128, 60145), 0u8) }?;
let mut s4 = { { let a0 = s3.clone(); rt.module_call(RuntimeOp::HashCrc32, vec![Some(a0)], At(0, 60158, 60174), 0u8) }?.borrow().int() };
return Ok(V::list(vec![V::int(s4), V::int(s3.borrow().bytes_count()), V::int(s0)]));
}

fn xsh_192_case_module_net_constants(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(192);
let len1 = (s1.len() as i64);
let mut s3 = { rt.module_call(RuntimeOp::LinuxNetConstants, vec![], At(0, 60284, 60305), 0u8) }?;
return Ok({ let mut items = Vec::with_capacity(10); let item = V::int(image.shape19.field(s3.borrow(), 0, At(0, 60309, 60326))?.int()); items.push(item); let item = V::int(image.shape19.field(s3.borrow(), 1, At(0, 60328, 60346))?.int()); items.push(item); let item = V::int(image.shape19.field(s3.borrow(), 322, At(0, 60348, 60369))?.int()); items.push(item); let item = V::int(image.shape19.field(s3.borrow(), 317, At(0, 60371, 60391))?.int()); items.push(item); let item = V::int(image.shape19.field(s3.borrow(), 329, At(0, 60396, 60416))?.int()); items.push(item); let item = V::int(image.shape19.field(s3.borrow(), 359, At(0, 60418, 60439))?.int()); items.push(item); let item = V::int(image.shape19.field(s3.borrow(), 192, At(0, 60441, 60464))?.int()); items.push(item); let item = V::int(image.shape19.field(s3.borrow(), 191, At(0, 60466, 60493))?.int()); items.push(item); let item = (if (s0 < (0_i64)) { { V::int((0_i64)) } } else { { V::int(s0) } }); items.push(item); let item = V::int(len1); items.push(item); V::list(items) });
}

fn xsh_193_case_module_path(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(193);
let mut s3 = V::bytes(s1.as_bytes());
let mut s4 = V::empty_list();
{ let subject = { let result = unwrap({ let a0 = s3.clone(); rt.module_call(RuntimeOp::PathParseBytes, vec![Some(a0)], At(0, 60673, 60694), 0u8) }?); rt.settle(result)? }; if let Some(value) = subject.borrow().result_ok(false) { let mut s5 = value; { let value = V::list(vec![V::int((1_i64)), V::int((({ let a0 = s5.borrow(); rt.path_method(a0, "display", vec![], At(0, 60726, 60740))? }).borrow().text().len() as i64))]); rt.list_extend(&mut s4, &value); }
 } else if let Some(value) = subject.borrow().result_err(false) { let mut s6 = value; { let value = V::list(vec![V::int((0_i64)), V::int((({ let base = s6.clone(); let element = rt.error_value_field(base.borrow(), "message", At(0, 60786, 60799))?.to_owned(); element }).borrow().text().len() as i64))]); rt.list_extend(&mut s4, &value); }
 } else { unreachable!("a match that names every variant") } }
let mut s7 = match rt.bytes_from_ints(image.constants[187].borrow(), At(0, 60830, 60858)) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 60830, 60859))) };
{ let subject = { let result = unwrap({ let a0 = s7.clone(); rt.module_call(RuntimeOp::PathParseBytes, vec![Some(a0)], At(0, 60880, 60901), 0u8) }?); rt.settle(result)? }; match subject.borrow().result_ok(false) { Some(value) => { let mut s8 = value; { let value = V::list(vec![V::int((2_i64)), V::int((({ let a0 = s8.borrow(); rt.path_method(a0, "display", vec![], At(0, 60919, 60933))? }).borrow().text().len() as i64))]); rt.list_extend(&mut s4, &value); }
 }, None => { { let item = V::int((3_i64)); rt.list_push(&mut s4, item); }
 } } }
let mut s9 = match unwrap({ let a0 = image.constants[68].clone(); rt.module_call(RuntimeOp::PathParseBytes, vec![Some(a0)], At(0, 60990, 61001), 0u8) }?) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 60990, 61001))) };
{ let value = V::list(vec![V::int((({ let a0 = s9.borrow(); rt.path_method(a0, "display", vec![], At(0, 61012, 61027))? }).borrow().text().len() as i64)), (if (s0 < (0_i64)) { { V::int((0_i64)) } } else { { V::int(s0) } })]); rt.list_extend(&mut s4, &value); }
return Ok::<V, Exit>(s4);
}

fn xsh_194_case_hybrid_module_time(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(194);
let len1 = (s1.len() as i64);
let mut s3 = rt.sub(s0, s0, At(0, 61292, 61297))?;
match unwrap({ let a0 = { let a0 = V::int(s3); rt.module_call(RuntimeOp::TimeMillis, vec![Some(a0)], At(0, 61311, 61328), 0u8) }?; rt.module_call(RuntimeOp::TimeSleep, vec![Some(a0)], At(0, 61300, 61329), 16u8) }?).map(|_| ()) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 61300, 61330))) };
return Ok::<V, Exit>(V::list(vec![V::int(s0), V::int(len1)]));
}

fn xsh_195_case_hybrid_module_path_kind(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(195);
let len1 = (s1.len() as i64);
let mut s3 = match unwrap({ rt.module_call(RuntimeOp::FsCwd, vec![], At(0, 61467, 61475), 1u8) }?) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 61467, 61476))) };
let mut s4 = match unwrap({ let a0 = s3.clone(); rt.module_call(RuntimeOp::FsPathKind, vec![Some(a0)], At(0, 61490, 61500), 1u8) }?) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[1].clone() } };
return Ok::<V, Exit>(V::list(vec![(if same(s4.borrow(), image.constants[188].borrow()) { { V::int((1_i64)) } } else { { V::int((0_i64)) } }), V::int(s0), V::int(len1)]));
}

fn xsh_196_case_hybrid_module_io(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(196);
let len1 = (s1.len() as i64);
match unwrap({ rt.module_call(RuntimeOp::IoFlushStdout, vec![], At(0, 61666, 61683), 64u8) }?).map(|_| ()) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 61666, 61684))) };
return Ok::<V, Exit>(V::list(vec![V::int(s0), V::int(len1)]));
}

fn xsh_197_case_hybrid_module_process(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(197);
let len1 = (s1.len() as i64);
let mut s3 = match unwrap({ rt.module_call(RuntimeOp::ProcessCurrentPid, vec![], At(0, 61824, 61845), 4u8) }?).map(|value| value.borrow().int()) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 61824, 61846))) };
return Ok::<V, Exit>(V::list(vec![(if (s3 > (0_i64)) { { V::int((1_i64)) } } else { { V::int((0_i64)) } }), V::int(s0), V::int(len1)]));
}

fn xsh_198_recursive_countdown(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(198);
if (s0 < (1_i64)) { return Ok((0_i64));
 } else { return Ok({ let left = if rt.native_room() { { let a0 = rt.sub(s0, (1_i64), At(0, 62163, 62168))?; rt.enter_call(198); let result = xsh_198_recursive_countdown(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 198, At(0, 62143, 62169))) } } else { { let a0 = V::int(rt.sub(s0, (1_i64), At(0, 62163, 62168))?); rt.enter_call(198); let result = rt.call_interpreted_deferred(198, FALLBACKS_198[0], vec![a0], At(0, 62143, 62169)); result.map(|value| value.borrow().int()) } }?; let right = (1_i64); rt.add(left, right, At(0, 62143, 62173))? });
 }
unreachable!("a body without a value")
}

fn xsh_199_default_options(rt: &mut Runtime<'_>, image: &Image) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(199);
return Ok({ let f0 = V::int((3_i64)); image.shape20.record([f0]) });
}

fn xsh_200_defaulted_options(rt: &mut Runtime<'_>, image: &Image, s0: i64, p1: V) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(200);
let mut __default1: Option<V> = None;
let s1 = if p1.borrow().is_omitted() { __default1 = Some({ rt.enter_call(199); let result = xsh_199_default_options(rt, image); result.map_err(|exit| rt.escaped(exit, 199, At(0, 62426, 62443))) }?); __default1.as_ref().expect("a default").borrow() } else { p1.borrow() };

return Ok(rt.add(s0, image.shape20.field(s1, 0, At(0, 62460, 62473))?.int(), At(0, 62456, 62473))?);
}

fn xsh_201_case_computed_default(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(201);
let len1 = (s1.len() as i64);
return Ok({ let left = { let a0 = s0; let a1 = V::omitted(); rt.enter_call(200); let result = xsh_200_defaulted_options(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 200, At(0, 62534, 62554))) }?; let right = { let a0 = s0; let a1 = { let f0 = V::int(len1); image.shape20.record([f0]) }; rt.enter_call(200); let result = xsh_200_defaulted_options(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 200, At(0, 62557, 62603))) }?; rt.add(left, right, At(0, 62534, 62603))? });
}

fn xsh_202_defaulted_lines_row(rt: &mut Runtime<'_>, image: &Image) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(202);
return Ok({ let f0 = image.constants[117].clone(); let f1 = V::int((2_i64)); image.shape10.record([f1, f0]) });
}

fn xsh_204_case_hybrid_computed_default(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(204);
return Ok({ let left = { let a0 = V::str(s1); let a1 = V::omitted(); rt.enter_call(203); let result = rt.call_interpreted(BOUNDARIES_204[0], vec![a0, a1], At(0, 62860, 62891)); result.map(|value| value.borrow().int()) }?; let right = s0; rt.add(left, right, At(0, 62860, 62895))? });
}

fn xsh_205_case_recursive_countdown(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(205);
let len1 = (s1.len() as i64);
let mut s3 = (if (s0 > (17_i64)) { { (17_i64) } } else if (s0 < (1_i64)) { { (0_i64) } } else { { s0 } });
return Ok({ let left = if rt.native_room() { { let a0 = s3; rt.enter_call(198); let result = xsh_198_recursive_countdown(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 198, At(0, 63017, 63039))) } } else { { let a0 = V::int(s3); rt.enter_call(198); let result = rt.call_interpreted_deferred(205, FALLBACKS_205[0], vec![a0], At(0, 63017, 63039)); result.map(|value| value.borrow().int()) } }?; let right = len1; rt.add(left, right, At(0, 63017, 63057))? });
}

fn xsh_206_recursive_even(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<bool, Exit> {
let _profile_frame = rt.profile_frame(206);
if (s0 < (1_i64)) { return Ok(true);
 } else { return Ok(if rt.native_room() { { let a0 = rt.sub(s0, (1_i64), At(0, 63140, 63145))?; rt.enter_call(207); let result = xsh_207_recursive_odd(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 207, At(0, 63126, 63146))) } } else { { let a0 = V::int(rt.sub(s0, (1_i64), At(0, 63140, 63145))?); rt.enter_call(207); let result = rt.call_interpreted_deferred(206, FALLBACKS_206[0], vec![a0], At(0, 63126, 63146)); result.map(|value| value.borrow().bool()) } }?);
 }
unreachable!("a body without a value")
}

fn xsh_207_recursive_odd(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<bool, Exit> {
let _profile_frame = rt.profile_frame(207);
if (s0 < (1_i64)) { return Ok(false);
 } else { return Ok(if rt.native_room() { { let a0 = rt.sub(s0, (1_i64), At(0, 63232, 63237))?; rt.enter_call(206); let result = xsh_206_recursive_even(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 206, At(0, 63217, 63238))) } } else { { let a0 = V::int(rt.sub(s0, (1_i64), At(0, 63232, 63237))?); rt.enter_call(206); let result = rt.call_interpreted_deferred(207, FALLBACKS_207[0], vec![a0], At(0, 63217, 63238)); result.map(|value| value.borrow().bool()) } }?);
 }
unreachable!("a body without a value")
}

fn xsh_208_case_recursive_mutual(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(208);
let len1 = (s1.len() as i64);
let mut s3 = (if (s0 > (17_i64)) { { (17_i64) } } else if (s0 < (1_i64)) { { (0_i64) } } else { { s0 } });
if if rt.native_room() { { let a0 = s3; rt.enter_call(206); let result = xsh_206_recursive_even(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 206, At(0, 63362, 63379))) } } else { { let a0 = V::int(s3); rt.enter_call(206); let result = rt.call_interpreted_deferred(208, FALLBACKS_208[0], vec![a0], At(0, 63362, 63379)); result.map(|value| value.borrow().bool()) } }? { return Ok(rt.add(s3, len1, At(0, 63382, 63401))?);
 } else { return Ok(rt.sub(s3, len1, At(0, 63411, 63430))?);
 }
unreachable!("a body without a value")
}

fn xsh_209_case_recursive_deep(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(209);
let len1 = (s1.len() as i64);
let mut s3 = (if (s0 < (0_i64)) { { (3_i64) } } else if (s0 == (0_i64)) { { (0_i64) } } else { { (12000_i64) } });
return Ok({ let left = if rt.native_room() { { let a0 = s3; rt.enter_call(198); let result = xsh_198_recursive_countdown(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 198, At(0, 63556, 63582))) } } else { { let a0 = V::int(s3); rt.enter_call(198); let result = rt.call_interpreted_deferred(209, FALLBACKS_209[0], vec![a0], At(0, 63556, 63582)); result.map(|value| value.borrow().int()) } }?; let right = len1; rt.add(left, right, At(0, 63556, 63600))? });
}

fn xsh_210_case_pattern_if(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(210);
let mut s3 = (if (s0 < (0_i64)) { { image.constants[189].clone() } } else if (s0 < (2_i64)) { { { let f0 = V::int(s0); rt.tag("Frame", "Payload", vec![f0]) } } } else { { { let f0 = V::int(s0); let f1 = V::str(s1); rt.tag("Frame", "Note", vec![f0, f1]) } } });
let mut s4 = (0_i64);
{ let subject = s3.clone(); if subject.borrow().is("Payload") && subject.borrow().tag_arity() == 1 { let field5 = subject.borrow().tag_field(0, At(0, 0, 0))?; let mut s5 = field5.int(); s4 = { let value = s5; rt.add(s4, value, At(0, 63890, 63904))? };
 } else { s4 = { let value = (5_i64); rt.add(s4, value, At(0, 63914, 63924))? };
 } }
{ let subject = s3.clone(); if subject.borrow().is("Note") && subject.borrow().tag_arity() == 2 { let field6 = subject.borrow().tag_field(0, At(0, 0, 0))?; let mut s6 = field6.int(); let field7 = subject.borrow().tag_field(1, At(0, 0, 0))?; let mut s7 = field7.to_owned(); s4 = { let value = rt.add(s6, (s7.text().len() as i64), At(0, 63976, 64001))?; rt.add(s4, value, At(0, 63967, 64001))? };
 } else { s4 = { let value = (20_i64); rt.add(s4, value, At(0, 64011, 64022))? };
 } }
{ let subject = s3.clone(); if subject.borrow().is("Idle") { s4 = { let value = (40_i64); rt.add(s4, value, At(0, 64050, 64061))? };
 } else {  } }
return Ok(s4);
}

fn xsh_211_push_item(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>, s1: i64) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(211);
let l0 = s0.int_list();
return Ok({ let mut list = s0.to_owned(); let item = V::int(s1); rt.list_push(&mut list, item); list });
}

fn xsh_212_push_word(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(212);
return Ok({ let mut list = s0.to_owned(); let item = V::str(s1); rt.list_push(&mut list, item); list });
}

fn xsh_213_extend_items(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>, s1: R<'_>) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(213);
let l0 = s0.int_list();
let l1 = s1.int_list();
return Ok({ let mut list = s0.to_owned(); let other = s1.to_owned(); rt.list_extend(&mut list, &other); list });
}

fn xsh_214_case_list_push(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(214);
let len1 = (s1.len() as i64);
let mut s3 = { let a0 = image.constants[49].borrow(); let a1 = s0; rt.enter_call(211); let result = xsh_211_push_item(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 211, At(0, 64395, 64411))) }?;
s3 = { let a0 = s3.borrow(); let a1 = len1; rt.enter_call(211); let result = xsh_211_push_item(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 211, At(0, 64422, 64455))) }?;
let mut s4 = { let a0 = image.constants[49].borrow(); let a1 = s1; rt.enter_call(212); let result = xsh_212_push_word(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 212, At(0, 64470, 64489))) }?;
let mut s5 = { let a0 = s3.borrow(); let a1 = image.constants[190].borrow(); rt.enter_call(213); let result = xsh_213_extend_items(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 213, At(0, 64504, 64531))) }?;
return Ok(rt.add(rt.add(s5.borrow().list_int_count(), s4.borrow().list_count(), At(0, 64534, 64559))?, match s5.borrow().get((0_i64)) { Some(value) => value.int(), None => (0_i64) }, At(0, 64534, 64581))?);
}

fn xsh_215_case_list_pattern(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(215);
let len1 = (s1.len() as i64);
let mut s3 = V::list(vec![V::int(s0), V::int(len1)]);
let mut s4 = (0_i64);
{ let subject = s3.clone(); if subject.borrow().list_count() == 2 { let field5 = subject.borrow().get(0_i64).expect("index in list"); let mut s5 = field5.int(); let field6 = subject.borrow().get(1_i64).expect("index in list"); let mut s6 = field6.int(); s4 = { let value = rt.add(s5, s6, At(0, 64731, 64745))?; rt.add(s4, value, At(0, 64722, 64745))? };
 } else { s4 = { let value = (100_i64); rt.add(s4, value, At(0, 64755, 64767))? };
 } }
let mut s7 = (if (s0 < (0_i64)) { { image.constants[191].clone() } } else if (s0 < (2_i64)) { { image.constants[192].clone() } } else { { image.constants[193].clone() } });
let mut s8 = image.constants[194].clone();
if rt.member(s7.borrow(), s8.borrow(), At(0, 64897, 64910))? { s4 = { let value = (3_i64); rt.add(s4, value, At(0, 64913, 64923))? };
 } else { s4 = { let value = (4_i64); rt.add(s4, value, At(0, 64933, 64943))? };
 }
return Ok(rt.add(s4, s3.borrow().list_int_count(), At(0, 64948, 64967))?);
}

fn xsh_216_increment_map(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(216);
return Ok({ let mut map = V::empty_map(); { let entries = rt.map_entries(s0); for (key, value) in entries { rt.poll(At(0, 65040, 65066))?; let mut s2 = key; let mut s3 = value.borrow().int(); let key = s2.clone(); let item = V::int(rt.add(s3, (1_i64), At(0, 65030, 65039))?); rt.map_insert(&mut map, &key, item, At(0, 65024, 65067))?; } } map });
}

fn xsh_217_case_map_comp(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(217);
let len1 = (s1.len() as i64);
let mut s3 = V::empty_map();
{ let key = "a"; let value = V::int((1_i64)); rt.text_map_store(&mut s3, key, value); }
{ let key = "b"; let value = V::int(s0); rt.text_map_store(&mut s3, key, value); }
let mut s4 = { let a0 = s3.borrow(); rt.enter_call(216); let result = xsh_216_increment_map(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 216, At(0, 65198, 65219))) }?;
let mut s5 = (0_i64);
{ let entries = rt.map_entries(s4.borrow()); for (key, value) in entries { rt.poll(At(0, 65238, 65332))?; let mut s6 = key; let mut s7 = value.borrow().int(); s5 = { let value = rt.add(rt.add(s7, (s6.text().len() as i64), At(0, 65287, 65310))?, len1, At(0, 65287, 65328))?; rt.add(s5, value, At(0, 65278, 65329))? };
 } }
return Ok(rt.add(s5, match s4.borrow().text_entry("a") { Some(value) => value.int(), None => rt.sub((0_i64), (1_i64), At(0, 65364, 65366))? }, At(0, 65335, 65367))?);
}

fn xsh_218_case_record_let(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(218);
let mut s3 = { let f0 = V::int(s0); let f1 = V::str(s1); let f2 = { let f0 = V::str(s1); let f1 = V::int(rt.add(s0, (1_i64), At(0, 65532, 65537))?); image.shape10.record([f1, f0]) }; image.shape21.record([f1, f2, f0]) };
let __record0 = s3.clone(); let __source0 = __record0.borrow(); let mut s4 = { let value = image.shape21.field(__source0, 2, At(0, 65542, 65589))?; value.int() }; let mut s5 = { let value = image.shape10.field(image.shape21.field(__source0, 1, At(0, 65542, 65589))?, 0, At(0, 65542, 65589))?; value.int() }; 
let __record1 = s3.clone(); let __source1 = __record1.borrow(); let mut s6 = { let value = image.shape21.field(__source1, 0, At(0, 65591, 65612))?; value.to_owned() }; 
return Ok(rt.add(rt.add(s4, s5, At(0, 65614, 65624))?, (s6.text().len() as i64), At(0, 65614, 65642))?);
}

fn xsh_219_float_weighted(rt: &mut Runtime<'_>, image: &Image, s0: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(219);
return Ok({ let f0 = V::str(s0); let f1 = image.constants[195].clone(); image.shape22.record([f0, f1]) });
}

fn xsh_220_weighted_name(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(220);
return Ok(image.shape22.field(s0, 0, At(0, 65956, 65964))?.to_owned());
}

fn xsh_221_case_hybrid_float_record(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(221);
let mut s3 = { let a0 = s1; rt.enter_call(219); let result = xsh_219_float_weighted(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 219, At(0, 66043, 66063))) }?;
let mut s4 = { let a0 = s3.borrow(); rt.enter_call(220); let result = xsh_220_weighted_name(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 220, At(0, 66077, 66095))) }?;
return Ok({ let f0 = s4; let f1 = image.shape22.field(s3.borrow(), 1, At(0, 66113, 66123))?.to_owned(); image.shape22.record([f0, f1]) });
}

fn xsh_222_float_scaled(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>, s1: R<'_>) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(222);
return Ok(rt.value_binary(xsh::native_lex::read::BinaryOp::Add, rt.value_binary(xsh::native_lex::read::BinaryOp::Mul, s0.to_owned(), s1.to_owned(), At(0, 66184, 66194))?, image.constants[196].clone(), At(0, 66184, 66201))?);
}

fn xsh_223_float_math(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(223);
return Ok(rt.value_binary(xsh::native_lex::read::BinaryOp::Div, { let a0_value = rt.value_binary(xsh::native_lex::read::BinaryOp::Add, { let a0 = s0; rt.value_method(a0, "abs", vec![], At(0, 66245, 66252))? }, { let a0 = s0; rt.value_method(a0, "sqrt", vec![], At(0, 66255, 66263))? }, At(0, 66245, 66263))?; let a0 = a0_value.borrow(); let a1 = image.constants[197].clone(); rt.value_method(a0, "pow", vec![a1], At(0, 66244, 66273))? }, image.constants[198].clone(), At(0, 66244, 66279))?);
}

fn xsh_224_float_compare(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>, s1: R<'_>) -> Result<bool, Exit> {
let _profile_frame = rt.profile_frame(224);
return Ok(((s0.float() < s1.float()) || ((s0.float() <= (rt.value_binary(xsh::native_lex::read::BinaryOp::Mul, s1.to_owned(), image.constants[197].clone(), At(0, 66349, 66356))?).borrow().float()) && !same(s0, s1))));
}

fn xsh_225_float_pair(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(225);
return Ok(V::list(vec![rt.value_binary(xsh::native_lex::read::BinaryOp::Mul, rt.list_at(s0, (0_i64), At(0, 66429, 66438))?.to_owned(), image.constants[197].clone(), At(0, 66429, 66444))?, rt.value_binary(xsh::native_lex::read::BinaryOp::Sub, rt.list_at(s0, (1_i64), At(0, 66446, 66455))?.to_owned(), image.constants[199].clone(), At(0, 66446, 66461))?]));
}

fn xsh_226_float_row_total(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(226);
return Ok(rt.value_binary(xsh::native_lex::read::BinaryOp::Add, image.shape23.field(s0, 2, At(0, 66515, 66525))?.to_owned(), match present(image.shape23.field(s0, 0, At(0, 66529, 66537))?.to_owned()) { None => image.constants[196].clone(), Some(value) => { let s2 = value; s2 } }, At(0, 66515, 66546))?);
}

fn xsh_227_float_round(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(227);
return { let a0 = s0; rt.value_method_result(a0, "round", vec![], At(0, 66603, 66612)) }.map(|value| value.borrow().int());
}

fn xsh_228_float_pack(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(228);
return unwrap({ let a0 = s0.to_owned(); let a1 = image.constants[200].clone(); let a2 = image.constants[36].clone(); rt.module_call(RuntimeOp::BytesPackFloat, vec![Some(a0), Some(a1), Some(a2)], At(0, 66670, 66711), 0u8) }?);
}

fn xsh_229_float_unpack(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(229);
return unwrap({ let a0 = s0.to_owned(); let a1 = V::int((0_i64)); let a2 = image.constants[200].clone(); let a3 = image.constants[36].clone(); rt.module_call(RuntimeOp::BytesUnpackFloat, vec![Some(a0), Some(a1), Some(a2), Some(a3)], At(0, 66774, 66823), 0u8) }?);
}

fn xsh_230_case_float(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(230);
let mut s3 = rt.value_binary(xsh::native_lex::read::BinaryOp::Add, rt.int_float(s0), image.constants[199].clone(), At(0, 66883, 66898))?;
let mut s4 = { let a0 = s3.borrow(); let a1 = image.constants[197].borrow(); rt.enter_call(222); let result = xsh_222_float_scaled(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 222, At(0, 66914, 66937))) }?;
let mut s8 = { let s5 = image.constants[147].clone(); { let s6 = s4.clone(); { let s7 = (if (s0 > (0_i64)) { { s3.clone() } } else { { V::null() } }); { let f0 = s5.clone(); let f1 = s6.clone(); let f2 = s7.clone(); image.shape23.record([f2, f0, f1]) } } } };
let mut s9 = { let a0 = V::list(vec![image.shape23.field(s8.borrow(), 2, At(0, 67050, 67060))?.to_owned(), { let a0 = rt.value_binary(xsh::native_lex::read::BinaryOp::Add, { let a0 = s3.borrow(); rt.value_method(a0, "abs", vec![], At(0, 67073, 67083))? }, image.constants[201].clone(), At(0, 67073, 67089))?; rt.enter_call(223); let result = xsh_223_float_math(rt, image, a0.borrow()); result.map_err(|exit| rt.escaped(exit, 223, At(0, 67062, 67090))) }?]); rt.enter_call(225); let result = xsh_225_float_pair(rt, image, a0.borrow()); result.map_err(|exit| rt.escaped(exit, 225, At(0, 67038, 67092))) }?;
let mut s10 = { let a0 = { let f0 = image.constants[202].clone(); let f1 = rt.list_at(s9.borrow(), (0_i64), At(0, 67151, 67158))?.to_owned(); let f2 = rt.list_at(s9.borrow(), (1_i64), At(0, 67166, 67173))?.to_owned(); image.shape23.record([f2, f0, f1]) }; rt.enter_call(226); let result = xsh_226_float_row_total(rt, image, a0.borrow()); result.map_err(|exit| rt.escaped(exit, 226, At(0, 67107, 67175))) }?;
if { let a0 = s3.borrow(); let a1 = s10.borrow(); rt.enter_call(224); let result = xsh_224_float_compare(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 224, At(0, 67181, 67207))) }? { return Ok(s10);
 } else { return Ok(rt.value_binary(xsh::native_lex::read::BinaryOp::Mul, s10, rt.value_binary(xsh::native_lex::read::BinaryOp::Mul, image.constants[201].clone(), image.constants[203].clone(), At(0, 67233, 67237))?, At(0, 67225, 67237))?);
 }
unreachable!("a body without a value")
}

fn xsh_231_case_float_round(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(231);
let len1 = (s1.len() as i64);
let mut s3 = rt.value_binary(xsh::native_lex::read::BinaryOp::Add, rt.value_binary(xsh::native_lex::read::BinaryOp::Mul, rt.int_float(s0), image.constants[199].clone(), At(0, 67307, 67322))?, image.constants[204].clone(), At(0, 67307, 67329))?;
return Ok({ let left = match { let a0 = s3.borrow(); rt.enter_call(227); let result = xsh_227_float_round(rt, image, a0); result.map_err(|exit| rt.left(exit, 227, At(0, 67333, 67351))) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; rt.sub((0_i64), (99_i64), At(0, 67355, 67358))? } }; let right = len1; rt.add(left, right, At(0, 67332, 67377))? });
}

fn xsh_232_case_float_bytes(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(232);
let len1 = (s1.len() as i64);
let mut s3 = match { let a0 = rt.value_binary(xsh::native_lex::read::BinaryOp::Sub, rt.value_binary(xsh::native_lex::read::BinaryOp::Mul, rt.int_float(s0), image.constants[199].clone(), At(0, 67459, 67474))?, image.constants[195].clone(), At(0, 67459, 67480))?; rt.enter_call(228); let result = xsh_228_float_pack(rt, image, a0.borrow()); result.map_err(|exit| rt.left(exit, 228, At(0, 67448, 67481))) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[38].clone() } };
let mut s4 = match { let a0 = s3.borrow(); rt.enter_call(229); let result = xsh_229_float_unpack(rt, image, a0); result.map_err(|exit| rt.left(exit, 229, At(0, 67510, 67530))) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; rt.value_binary(xsh::native_lex::read::BinaryOp::Mul, image.constants[201].clone(), image.constants[203].clone(), At(0, 67534, 67538))? } };
return Ok(match unwrap({ let a0 = rt.value_binary(xsh::native_lex::read::BinaryOp::Add, s4, rt.int_float(len1), At(0, 67558, 67592))?; let a1 = image.constants[200].clone(); let a2 = image.constants[37].clone(); rt.module_call(RuntimeOp::BytesPackFloat, vec![Some(a0), Some(a1), Some(a2)], At(0, 67541, 67612), 0u8) }?) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[205].clone() } });
}

fn xsh_234_case_hybrid_float_boundary(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(234);
let mut s3 = match { let a0 = rt.value_binary(xsh::native_lex::read::BinaryOp::Add, rt.int_float(s0), image.constants[199].clone(), At(0, 67973, 67988))?; let a1 = V::str(s1); rt.enter_call(233); let result = rt.call_interpreted(BOUNDARIES_234[0], vec![a0, a1], At(0, 67954, 67995)); result } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; rt.value_binary(xsh::native_lex::read::BinaryOp::Mul, image.constants[206].clone(), image.constants[203].clone(), At(0, 67999, 68003))? } };
return Ok::<V, Exit>(rt.value_binary(xsh::native_lex::read::BinaryOp::Add, s3, image.constants[204].clone(), At(0, 68009, 68022))?);
}

fn xsh_244_spread_narrow(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(244);
return Ok(s0.to_owned());
}

fn xsh_245_spread_widen(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(245);
return Ok({ let base = s0.to_owned(); let mut record = rt.record_spread(base)?; let field = V::int((3_i64)); record.field("b", field); record.finish()? });
}

fn xsh_246_spread_change(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(246);
return Ok({ let base = s0.to_owned(); let mut record = rt.record_spread(base)?; let field = V::str(s1); record.field("a", field); let field = image.constants[207].clone(); record.field("z", field); let field = V::int((4_i64)); record.field("b", field); record.finish()? });
}

fn xsh_247_case_spread_width_parameter(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(247);
let mut s3 = { let f0 = V::int(s0); let f1 = V::str(s1); let f2 = image.constants[208].clone(); image.shape24.record([f0, f2, f1]) };
return Ok({ let a0 = s3.borrow(); rt.enter_call(245); let result = xsh_245_spread_widen(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 245, At(0, 84841, 84859))) }?);
}

fn xsh_248_case_spread_hidden_override(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(248);
let mut s3 = { let f0 = V::int(s0); let f1 = V::int((9_i64)); let f2 = image.constants[208].clone(); image.shape24.record([f0, f2, f1]) };
return Ok({ let a0 = s3.borrow(); let a1 = s1; rt.enter_call(246); let result = xsh_246_spread_change(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 246, At(0, 84977, 85002))) }?);
}

fn xsh_249_case_spread_width_join(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(249);
let mut s5 = (if (s0 > (0_i64)) { { let mut s3 = { let f0 = V::int(s0); let f1 = V::str(s1); image.shape25.record([f0, f1]) };
{ let a0 = s3.borrow(); rt.enter_call(244); let result = xsh_244_spread_narrow(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 244, At(0, 85133, 85152))) }? } } else { { let mut s4 = { let f0 = V::int(s0); let f1 = image.constants[208].clone(); image.shape26.record([f0, f1]) };
{ let a0 = s4.borrow(); rt.enter_call(244); let result = xsh_244_spread_narrow(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 244, At(0, 85205, 85224))) }? } });
return Ok({ let base = s5; let mut record = rt.record_spread(base)?; let field = V::int((3_i64)); record.field("b", field); record.finish()? });
}

fn xsh_250_spread_fault_base(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(250);
let mut s2 = { let f0 = V::int(rt.div((10_i64), s0, At(0, 85315, 85321))?); let f1 = V::int((11_i64)); image.shape27.record([f0, f1]) };
return Ok(s2);
}

fn xsh_251_case_spread_fault_order(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(251);
return Ok({ let base = { let a0 = s0; rt.enter_call(250); let result = xsh_250_spread_fault_base(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 250, At(0, 85414, 85434))) }?; let mut record = rt.record_spread(base)?; let field = V::int(rt.div((20_i64), rt.sub(s0, (1_i64), At(0, 85445, 85450))?, At(0, 85439, 85451))?); record.field("a", field); let field = V::int(rt.div((30_i64), rt.sub(s0, (2_i64), At(0, 85462, 85467))?, At(0, 85456, 85468))?); record.field("a", field); let field = V::int((7_i64)); record.field("a", field); record.finish()? });
}

fn xsh_255_case_hybrid_hv_vcpu(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: i64, s2: i64, s3: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(255);
let len3 = (s3.len() as i64);
match unwrap({ let a0 = V::int(s1); let a1 = image.constants[209].clone(); let a2 = V::int(s2); rt.module_call(RuntimeOp::DarwinHvSetReg, vec![Some(a0), Some(a1), Some(a2)], At(0, 87639, 87670), 4u8) }?).map(|_| ()) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 87639, 87671))) };
let mut s5 = match unwrap({ let a0 = V::int(s1); rt.module_call(RuntimeOp::DarwinHvExited, vec![Some(a0)], At(0, 87686, 87708), 4u8) }?).map(|value| value.borrow().int()) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 87686, 87709))) };
match unwrap({ let a0 = V::int(s1); rt.module_call(RuntimeOp::DarwinHvResume, vec![Some(a0)], At(0, 87712, 87734), 4u8) }?).map(|_| ()) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 87712, 87735))) };
let mut s6 = (10000_i64);
let mut s9 = match unwrap({ let a0 = V::list(vec![{ let f0 = V::int(s5); let f1 = image.constants[210].clone(); image.shape28.record([f1, f0]) }]); let a1 = { let a0 = V::int(s6); rt.module_call(RuntimeOp::TimeMillis, vec![Some(a0)], At(0, 87835, 87858), 0u8) }?; rt.module_call(RuntimeOp::UnixPollFds, vec![Some(a0), Some(a1)], At(0, 87774, 87859), 6u8) }?) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 87774, 87860))) };
let mut s10 = match unwrap({ let a0 = V::int(s1); rt.module_call(RuntimeOp::DarwinHvTakeExit, vec![Some(a0)], At(0, 87874, 87899), 4u8) }?) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 87874, 87900))) };
let mut s11 = (if s10.borrow().is("Canceled") { { (1_i64) } } else { { (0_i64) } });
let mut s12 = match unwrap({ let a0 = V::int(s1); let a1 = image.constants[211].clone(); rt.module_call(RuntimeOp::DarwinHvGetReg, vec![Some(a0), Some(a1)], At(0, 87967, 87995), 4u8) }?).map(|value| value.borrow().int()) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 87967, 87996))) };
let mut s13 = match unwrap({ let a0 = V::int(s1); let a1 = image.constants[212].clone(); rt.module_call(RuntimeOp::DarwinHvGetReg, vec![Some(a0), Some(a1)], At(0, 88008, 88036), 4u8) }?).map(|value| value.borrow().int()) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 88008, 88037))) };
let mut s14 = match unwrap({ let a0 = V::int(s1); let a1 = image.constants[213].clone(); rt.module_call(RuntimeOp::DarwinHvGetReg, vec![Some(a0), Some(a1)], At(0, 88049, 88077), 4u8) }?).map(|value| value.borrow().int()) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 88049, 88078))) };
match unwrap({ let a0 = V::int(s1); rt.module_call(RuntimeOp::DarwinHvVcpuDestroy, vec![Some(a0)], At(0, 88081, 88109), 4u8) }?).map(|_| ()) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 88081, 88110))) };
match unwrap({ let a0 = V::int(s0); rt.module_call(RuntimeOp::DarwinHvVmDestroy, vec![Some(a0)], At(0, 88112, 88136), 4u8) }?).map(|_| ()) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 88112, 88137))) };
let _ = { let result = unwrap({ let a0 = V::int(s5); rt.module_call(RuntimeOp::UnixCloseFd, vec![Some(a0)], At(0, 88147, 88168), 4u8) }?).map(|_| ()); rt.settle(result.map(|()| V::unit()))? };
return Ok::<V, Exit>({ let mut items = Vec::with_capacity(6); let item = V::int(s9.borrow().list_count()); items.push(item); let item = V::int(s11); items.push(item); let item = V::int(s12); items.push(item); let item = V::int(s13); items.push(item); let item = V::int(rt.sub(s14, (1075838976_i64), At(0, 88206, 88221))?); items.push(item); let item = V::int(rt.add(s2, len3, At(0, 88223, 88242))?); items.push(item); V::list(items) });
}

fn xsh_258_probe_capture_read(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(258);
let mut __capture_stamp: u64 = rt.capture_stamp();
let mut s2: i64 = rt.capture_int(258, 2)?;
return Ok(rt.add(s2, s0, At(0, 89110, 89128))?);
}

fn xsh_259_probe_capture_write(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(259);
let mut __capture_stamp: u64 = rt.capture_stamp();
let mut s2: i64 = rt.capture_int(259, 2)?;
{ s2 = s0;
__capture_stamp = rt.publish_capture_int(259, 2, s2)?; }
return Ok(s2);
}

fn xsh_260_probe_capture_step(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(260);
let mut __capture_stamp: u64 = rt.capture_stamp();
let mut s2: i64 = rt.capture_int(260, 2)?;
{ s2 = rt.add(s2, s0, At(0, 89270, 89288))?;
__capture_stamp = rt.publish_capture_int(260, 2, s2)?; }
return Ok(s2);
}

fn xsh_261_probe_capture_roundtrip(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(261);
let mut __capture_stamp: u64 = rt.capture_stamp();
let mut s2: i64 = rt.capture_int(261, 2)?;
let mut s3 = s2;
let _ = { let a0 = s0; rt.enter_call(260); let result = xsh_260_probe_capture_step(rt, image, a0); if __capture_stamp != rt.capture_stamp() { s2 = rt.capture_int(261, 2)?; __capture_stamp = rt.capture_stamp(); } result.map_err(|exit| rt.escaped(exit, 260, At(0, 89394, 89415))) }?;
return Ok(rt.sub(s2, s3, At(0, 89418, 89441))?);
}

fn xsh_262_probe_capture_row_read(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(262);
let mut __capture_stamp: u64 = rt.capture_stamp();
let mut s2: V = rt.capture_value(262, 2)?;
return Ok(rt.add({ let base = s2; let element = image.shape20.field(base.borrow(), 0, At(0, 89556, 89574))?.int(); element }, s0, At(0, 89556, 89578))?);
}

fn xsh_263_probe_capture_row_store(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(263);
let mut __capture_stamp: u64 = rt.capture_stamp();
let mut s2: V = rt.capture_value(263, 2)?;
{ { let value = V::int(s0); image.shape20.store(&mut s2, 0, value, At(0, 89628, 89651))?; }
__capture_stamp = rt.publish_capture_value(263, 2, s2.clone())?; }
return Ok({ let base = s2; let element = image.shape20.field(base.borrow(), 0, At(0, 89652, 89670))?.int(); element });
}

fn xsh_264_probe_capture_items_add(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(264);
let mut __capture_stamp: u64 = rt.capture_stamp();
let mut s2: V = rt.capture_value(264, 2)?;
{ { let item = V::int(s0); rt.list_push(&mut s2, item); }
__capture_stamp = rt.publish_capture_value(264, 2, s2.clone())?; }
return Ok((s2).borrow().list_int_count());
}

fn xsh_265_probe_capture_items_sum(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(265);
let mut __capture_stamp: u64 = rt.capture_stamp();
let mut s2: V = rt.capture_value(265, 2)?;
return Ok(rt.add((s2).borrow().list_int_count(), s0, At(0, 89813, 89837))?);
}

fn xsh_268_handle_root_identity(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(268);
return Ok(s0.to_owned());
}

fn xsh_272_case_hybrid_handle_boundary(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>, s1: i64, s2: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(272);
let len2 = (s2.len() as i64);
let mut s4 = match { let value = { let mut __path: Vec<u8> = Vec::new(); rt.path_text(&mut __path, "probe.bin"); rt.path_finish(__path, At(0, 91786, 91799))? }; rt.require(value, &image.checks[5], At(0, 91786, 91809)) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 91786, 91810))) };
let mut s5 = match { let a0 = s0.to_owned(); rt.enter_call(270); let result = rt.call_interpreted(BOUNDARIES_272[0], vec![a0], At(0, 91825, 91849)); result } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 91825, 91850))) };
let mut s6 = { let a0 = s5.borrow(); rt.enter_call(268); let result = xsh_268_handle_root_identity(rt, image, a0); result.map_err(|exit| rt.escaped(exit, 268, At(0, 91864, 91891))) }?;
let _ = match { let s7 = s6.clone(); { let s8 = s4.clone(); { let s9 = V::bytes(s2.as_bytes()); unwrap({ let a0 = s7.clone(); let a1 = s8.clone(); let a2 = s9.clone(); rt.module_call(RuntimeOp::FsRootWrite, vec![Some(a0), Some(a1), Some(a2)], At(0, 91902, 91941), 1u8) }?).map(|_| ()) } } } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 91902, 91942))) };
let mut s12 = match { let s10 = s0.to_owned(); { let s11 = s4.clone(); unwrap({ let a0 = s10.clone(); let a1 = s11.clone(); rt.module_call(RuntimeOp::FsRootRead, vec![Some(a0), Some(a1)], At(0, 91958, 91979), 1u8) }?) } } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 91958, 91980))) };
let mut s13 = match { let a0 = s0.to_owned(); let a1 = s4.clone(); rt.enter_call(269); let result = rt.call_interpreted(BOUNDARIES_272[1], vec![a0, a1], At(0, 92001, 92031)); result.map(|value| value.borrow().int()) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 92001, 92032))) };
let _ = match { let s14 = s5.clone(); { let s15 = s4.clone(); { let s16 = V::bytes((V::concat(&[s2, "!"])).borrow().text().as_bytes()); unwrap({ let a0 = s14.clone(); let a1 = s15.clone(); let a2 = s16.clone(); rt.module_call(RuntimeOp::FsRootWrite, vec![Some(a0), Some(a1), Some(a2)], At(0, 92043, 92089), 1u8) }?).map(|_| ()) } } } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 92043, 92090))) };
let mut s17 = match { let a0 = s6.clone(); let a1 = s4.clone(); rt.enter_call(269); let result = rt.call_interpreted(BOUNDARIES_272[2], vec![a0, a1], At(0, 92110, 92140)); result.map(|value| value.borrow().int()) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 92110, 92141))) };
let _ = match { let s18 = s0.to_owned(); { let s19 = s4.clone(); { let s20 = V::bytes(({ let mut text = String::new(); let part = V::int(s1); rt.show(&mut text, &part, At(0, 92188, 92189))?; text.push_str(":"); V::string(text) }).borrow().text().as_bytes()); unwrap({ let a0 = s18.clone(); let a1 = s19.clone(); let a2 = s20.clone(); rt.module_call(RuntimeOp::FsRootWrite, vec![Some(a0), Some(a1), Some(a2)], At(0, 92152, 92194), 1u8) }?).map(|_| ()) } } } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 92152, 92195))) };
let mut s23 = ((match { let s21 = s5.clone(); { let s22 = s4.clone(); unwrap({ let a0 = s21.clone(); let a1 = s22.clone(); rt.module_call(RuntimeOp::FsRootReadText, vec![Some(a0), Some(a1)], At(0, 92214, 92235), 1u8) }?) } } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 92214, 92235))) }).borrow().text().len() as i64);
let _ = { let s24 = s0.to_owned(); { let result = unwrap({ let a0 = s24.clone(); rt.module_call(RuntimeOp::FsCloseRoot, vec![Some(a0)], At(0, 92258, 92270), 1u8) }?).map(|_| ()); rt.settle(result.map(|()| V::unit()))? } };
return Ok::<V, Exit>({ let mut items = Vec::with_capacity(6); let item = V::int(s12.borrow().bytes_count()); items.push(item); let item = V::int(s13); items.push(item); let item = V::int(s17); items.push(item); let item = V::int(s23); items.push(item); let item = V::int(s1); items.push(item); let item = V::int(len2); items.push(item); V::list(items) });
}

fn xsh_273_case_hybrid_handle_optional(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>, s1: i64, s2: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(273);
let len2 = (s2.len() as i64);
let mut s4 = match { let value = { let mut __path: Vec<u8> = Vec::new(); rt.path_text(&mut __path, "optional.bin"); rt.path_finish(__path, At(0, 92558, 92574))? }; rt.require(value, &image.checks[6], At(0, 92558, 92584)) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 92558, 92585))) };
let _ = match { let s5 = s0.to_owned(); { let s6 = s4.clone(); { let s7 = V::bytes(s2.as_bytes()); unwrap({ let a0 = s5.clone(); let a1 = s6.clone(); let a2 = s7.clone(); rt.module_call(RuntimeOp::FsRootWrite, vec![Some(a0), Some(a1), Some(a2)], At(0, 92596, 92635), 1u8) }?).map(|_| ()) } } } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 92596, 92636))) };
let mut s8 = { let f0 = s0.to_owned(); let f1 = V::null(); image.shape29.record([f1, f0]) };
let mut s9 = match { let a0 = image.shape29.field(s8.borrow(), 1, At(0, 92718, 92729))?.to_owned(); let a1 = s4.clone(); rt.enter_call(271); let result = rt.call_interpreted(BOUNDARIES_273[0], vec![a0, a1], At(0, 92696, 92736)); result.map(|value| value.borrow().int()) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 92696, 92737))) };
let mut s10 = match { let a0 = V::null(); let a1 = s4.clone(); rt.enter_call(271); let result = rt.call_interpreted(BOUNDARIES_273[1], vec![a0, a1], At(0, 92753, 92786)); result.map(|value| value.borrow().int()) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 92753, 92787))) };
let _ = { let s11 = s0.to_owned(); { let result = unwrap({ let a0 = s11.clone(); rt.module_call(RuntimeOp::FsCloseRoot, vec![Some(a0)], At(0, 92798, 92810), 1u8) }?).map(|_| ()); rt.settle(result.map(|()| V::unit()))? } };
return Ok::<V, Exit>(V::list(vec![V::int(s9), V::int(s10), V::int(s1), V::int(len2)]));
}

fn xsh_275_plain_escape_leaf(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(275);
let len1 = (s1.len() as i64);
if (s0 < (0_i64)) { return Err::<i64, Exit>({ let s3 = { let mut text = String::new(); text.push_str("plain "); let part = V::int(len1); rt.show(&mut text, &part, At(0, 94061, 94076))?; V::string(text) }; { let s4 = s0; raise("Case", "Case", "Failed", vec![("message", s3), ("code", V::int(s4))]) } });
 }
return Ok::<i64, Exit>(rt.add(s0, len1, At(0, 94106, 94125))?);
}

fn xsh_276_plain_escape_mid(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(276);
let len1 = (s1.len() as i64);
{
let mut s3: i64 = 0;
let mut __d0 = false;
let __outcome: Result<Flow<(), i64>, Exit> = (|| -> Result<Flow<(), i64>, Exit> {
__d0 = true;
s3 = match { let a0 = s0; let a1 = s1; rt.enter_call(275); let result = xsh_275_plain_escape_leaf(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 275, At(0, 94257, 94283))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 94257, 94284))) };
return Ok(Flow::Return(Ok(rt.add(s3, len1, At(0, 94287, 94310))?)));
Ok(Flow::Normal(()))
})();
let mut __failed: bool = match &__outcome { Err(exit) => rt.exit_leaves_with_error(exit), Ok(Flow::Return(Err(exit))) => rt.exit_leaves_with_error(exit), _ => false };
let __primary_failed = matches!(&__outcome, Err(_) | Ok(Flow::Return(Err(_))));
let mut __cleanup: Option<Exit> = None;
if __d0 {
    match (|| -> Result<(), Exit> { let _ = { { let mut line = String::new(); let value = { let mut text = String::new(); text.push_str("mid cleanup "); let part = V::int(s0); rt.show(&mut text, &part, At(0, 94219, 94220))?; text.push_str(" "); let part = V::int(len1); rt.show(&mut text, &part, At(0, 94223, 94238))?; V::string(text) }; rt.show(&mut line, &value, At(0, 94198, 94240))?; rt.print_stdout(&line); }
 };  Ok(()) })() {
        Ok(()) => {}
        Err(exit) => {
            let error = rt.defer_failure(exit, At(0, 94190, 94243));
            __failed = true;
            if __cleanup.is_none() && __primary_failed { rt.report_cleanup_error(&error, At(0, 94190, 94243)); } else if __cleanup.is_none() { __cleanup = Some(rt.cleanup_exit(error)); } else { rt.report_cleanup_error(&error, At(0, 94190, 94243)); }
        }
    }
}
if let Some(exit) = __cleanup { return Err(exit); } match __outcome { Ok(Flow::Normal(())) => {}, Ok(Flow::Return(result)) => { return result }, Ok(Flow::Break) => { unreachable!("break outside a loop") }, Ok(Flow::Continue) => { unreachable!("continue outside a loop") }, Err(exit) => return Err(exit) }
}
unreachable!("a body without a value")
}

fn xsh_277_case_plain_escape(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(277);
let len1 = (s1.len() as i64);
{
let mut __d0 = false;
let __outcome: Result<Flow<(), i64>, Exit> = (|| -> Result<Flow<(), i64>, Exit> {
__d0 = true;
return Ok(Flow::Return(Ok({ let left = { let a0 = s0; let a1 = s1; rt.enter_call(276); let result = xsh_276_plain_escape_mid(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 276, At(0, 94431, 94456))) }?; let right = (1_i64); rt.add(left, right, At(0, 94431, 94460))? })));
Ok(Flow::Normal(()))
})();
let mut __failed: bool = match &__outcome { Err(exit) => rt.exit_leaves_with_error(exit), Ok(Flow::Return(Err(exit))) => rt.exit_leaves_with_error(exit), _ => false };
let __primary_failed = matches!(&__outcome, Err(_) | Ok(Flow::Return(Err(_))));
let mut __cleanup: Option<Exit> = None;
if __d0 {
    match (|| -> Result<(), Exit> { let _ = { { let mut line = String::new(); let value = { let mut text = String::new(); text.push_str("case cleanup "); let part = V::int(s0); rt.show(&mut text, &part, At(0, 94405, 94406))?; text.push_str(" "); let part = V::int(len1); rt.show(&mut text, &part, At(0, 94409, 94424))?; V::string(text) }; rt.show(&mut line, &value, At(0, 94383, 94426))?; rt.print_stdout(&line); }
 };  Ok(()) })() {
        Ok(()) => {}
        Err(exit) => {
            let error = rt.defer_failure(exit, At(0, 94375, 94429));
            __failed = true;
            if __cleanup.is_none() && __primary_failed { rt.report_cleanup_error(&error, At(0, 94375, 94429)); } else if __cleanup.is_none() { __cleanup = Some(rt.cleanup_exit(error)); } else { rt.report_cleanup_error(&error, At(0, 94375, 94429)); }
        }
    }
}
if let Some(exit) = __cleanup { return Err(exit); } match __outcome { Ok(Flow::Normal(())) => {}, Ok(Flow::Return(result)) => { return result }, Ok(Flow::Break) => { unreachable!("break outside a loop") }, Ok(Flow::Continue) => { unreachable!("continue outside a loop") }, Err(exit) => return Err(exit) }
}
unreachable!("a body without a value")
}

fn xsh_278_plain_escape_holder(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(278);
return Ok::<i64, Exit>({ let left = { let a0 = s0; let a1 = s1; rt.enter_call(276); let result = xsh_276_plain_escape_mid(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 276, At(0, 94538, 94563))) }?; let right = (2_i64); rt.add(left, right, At(0, 94538, 94567))? });
}

fn xsh_279_case_plain_escape_result(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(279);
return Ok::<i64, Exit>(match { let a0 = s0; let a1 = s1; rt.enter_call(278); let result = xsh_278_plain_escape_holder(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 278, At(0, 94733, 94761))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 94733, 94762))) });
}

fn xsh_280_case_plain_escape_cleanup(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(280);
let len1 = (s1.len() as i64);
{
let mut __d0 = false;
let __outcome: Result<Flow<(), i64>, Exit> = (|| -> Result<Flow<(), i64>, Exit> {
__d0 = true;
return Ok(Flow::Return(Ok::<i64, Exit>({ let left = { let a0 = s0; let a1 = s1; rt.enter_call(276); let result = xsh_276_plain_escape_mid(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 276, At(0, 94905, 94930))) }?; let right = (6_i64); rt.add(left, right, At(0, 94905, 94934))? })));
Ok(Flow::Normal(()))
})();
let mut __failed: bool = match &__outcome { Err(exit) => rt.exit_leaves_with_error(exit), Ok(Flow::Return(Err(exit))) => rt.exit_leaves_with_error(exit), _ => false };
let __primary_failed = matches!(&__outcome, Err(_) | Ok(Flow::Return(Err(_))));
let mut __cleanup: Option<Exit> = None;
if __d0 {
    match (|| -> Result<(), Exit> { let _ = { { let mut line = String::new(); let value = { let mut text = String::new(); text.push_str("result cleanup "); let part = V::int(s0); rt.show(&mut text, &part, At(0, 94876, 94877))?; text.push_str(" "); let part = V::int(len1); rt.show(&mut text, &part, At(0, 94880, 94895))?; V::string(text) }; rt.show(&mut line, &value, At(0, 94852, 94897))?; rt.print_stdout(&line); }
 };  Ok(()) })() {
        Ok(()) => {}
        Err(exit) => {
            let error = rt.defer_failure(exit, At(0, 94844, 94900));
            __failed = true;
            if __cleanup.is_none() && __primary_failed { rt.report_cleanup_error(&error, At(0, 94844, 94900)); } else if __cleanup.is_none() { __cleanup = Some(rt.cleanup_exit_result(error)); } else { rt.report_cleanup_error(&error, At(0, 94844, 94900)); }
        }
    }
}
if let Some(exit) = __cleanup { return Err(exit); } match __outcome { Ok(Flow::Normal(())) => {}, Ok(Flow::Return(result)) => { return result }, Ok(Flow::Break) => { unreachable!("break outside a loop") }, Ok(Flow::Continue) => { unreachable!("continue outside a loop") }, Err(exit) => return Err(exit) }
}
unreachable!("a body without a value")
}

fn xsh_281_case_plain_escape_try(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(281);
let mut s3 = { let result = { match {
let __outcome: Result<Flow<V, i64>, Exit> = (|| -> Result<Flow<V, i64>, Exit> {
let value = { V::int({ let a0 = s0; let a1 = s1; rt.enter_call(276); let result = xsh_276_plain_escape_mid(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 276, At(0, 95031, 95056))) }?) }; Ok(Flow::Normal(value))
})();
let mut __failed: bool = match &__outcome { Err(exit) => rt.exit_leaves_with_error(exit), Ok(Flow::Return(Err(exit))) => rt.exit_leaves_with_error(exit), _ => false };
let __primary_failed = matches!(&__outcome, Err(_) | Ok(Flow::Return(Err(_))));
let mut __cleanup: Option<Exit> = None;
match __cleanup { Some(exit) => Err(exit), None => __outcome }
} { Ok(Flow::Normal(value)) => Ok::<V, Exit>(value), Ok(Flow::Return(result)) => { return result }, Ok(Flow::Break) => { unreachable!("break outside a loop") }, Ok(Flow::Continue) => { unreachable!("continue outside a loop") }, Err(exit) => Err(rt.captured(exit)) } }; rt.settle(result)? };
return { let subject = s3; if let Some(value) = subject.borrow().result_ok(false) { let mut s4 = value.borrow().int(); { Ok::<i64, Exit>(rt.add(s4, (3_i64), At(0, 95096, 95105))?) } } else if let Some(value) = subject.borrow().result_err(false) { let mut s5 = value; { Err::<i64, Exit>({ let error = s5; raise_value(error) }) } } else { unreachable!("a match that names every variant") } };
}

fn xsh_282_case_plain_escape_caught(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(282);
let mut s3 = { let result = { match {
let __outcome: Result<Flow<V, V>, Exit> = (|| -> Result<Flow<V, V>, Exit> {
let value = { V::int({ let a0 = s0; let a1 = s1; rt.enter_call(276); let result = xsh_276_plain_escape_mid(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 276, At(0, 95240, 95265))) }?) }; Ok(Flow::Normal(value))
})();
let mut __failed: bool = match &__outcome { Err(exit) => rt.exit_leaves_with_error(exit), Ok(Flow::Return(Err(exit))) => rt.exit_leaves_with_error(exit), _ => false };
let __primary_failed = matches!(&__outcome, Err(_) | Ok(Flow::Return(Err(_))));
let mut __cleanup: Option<Exit> = None;
match __cleanup { Some(exit) => Err(exit), None => __outcome }
} { Ok(Flow::Normal(value)) => Ok::<V, Exit>(value), Ok(Flow::Return(result)) => { return result }, Ok(Flow::Break) => { unreachable!("break outside a loop") }, Ok(Flow::Continue) => { unreachable!("continue outside a loop") }, Err(exit) => Err(rt.captured(exit)) } }; rt.settle(result)? };
return Ok({ let subject = s3; if let Some(value) = subject.borrow().result_ok(false) { let mut s4 = value.borrow().int(); { V::list(vec![V::int((0_i64)), V::int(s4)]) } } else if let Some(value) = subject.borrow().result_err(false) { let mut s5 = value; { V::list(vec![V::int((1_i64)), V::int((({ let base = s5; let element = rt.error_value_field(base.borrow(), "message", At(0, 95337, 95352))?.to_owned(); element }).borrow().text().len() as i64)), V::int(s0)]) } } else { unreachable!("a match that names every variant") } });
}

fn xsh_283_case_plain_escape_try_question(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(283);
return Ok::<i64, Exit>({ let left = match { match {
let __outcome: Result<Flow<i64, i64>, Exit> = (|| -> Result<Flow<i64, i64>, Exit> {
let value = { { let a0 = s0; let a1 = s1; rt.enter_call(276); let result = xsh_276_plain_escape_mid(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 276, At(0, 95466, 95491))) }? }; Ok(Flow::Normal(value))
})();
let mut __failed: bool = match &__outcome { Err(exit) => rt.exit_leaves_with_error(exit), Ok(Flow::Return(Err(exit))) => rt.exit_leaves_with_error(exit), _ => false };
let __primary_failed = matches!(&__outcome, Err(_) | Ok(Flow::Return(Err(_))));
let mut __cleanup: Option<Exit> = None;
match __cleanup { Some(exit) => Err(exit), None => __outcome }
} { Ok(Flow::Normal(value)) => Ok::<i64, Exit>(value), Ok(Flow::Return(result)) => { return result }, Ok(Flow::Break) => { unreachable!("break outside a loop") }, Ok(Flow::Continue) => { unreachable!("continue outside a loop") }, Err(exit) => Err(rt.captured(exit)) } } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 95460, 95494))) }; let right = (4_i64); rt.add(left, right, At(0, 95460, 95498))? });
}

fn xsh_284_case_plain_escape_fallback(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(284);
return Ok(match { let a0 = s0; let a1 = s1; rt.enter_call(278); let result = xsh_278_plain_escape_holder(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 278, At(0, 95667, 95695))) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; (11_i64) } });
}

fn xsh_285_plain_escape_step(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<(), Exit> {
let _profile_frame = rt.profile_frame(285);
let len1 = (s1.len() as i64);
if (s0 < (0_i64)) { return Err::<(), Exit>(failure(({ let mut text = String::new(); text.push_str("step "); let part = V::int(len1); rt.show(&mut text, &part, At(0, 95772, 95787))?; V::string(text) }).borrow().text()));
 }
return Ok(());
}

fn xsh_286_case_plain_escape_statement(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(286);
let len1 = (s1.len() as i64);
match { let a0 = s0; let a1 = s1; rt.enter_call(285); let result = xsh_285_plain_escape_step(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 285, At(0, 95952, 95978))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 95952, 95979))) };
return Ok(rt.add(s0, len1, At(0, 95981, 96000))?);
}

fn xsh_288_operand_record(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(288);
let len1 = (s1.len() as i64);
return Ok({ let f0 = V::int(rt.add(s0, len1, At(0, 97476, 97495))?); let f1 = V::str(s1); image.shape30.record([f1, f0]) });
}

fn xsh_289_operand_text(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(289);
if (s0 == (0_i64)) { return Ok(rt.lower(s1, At(0, 97573, 97585))?);
 } else { return Ok(V::concat(&[s1, ({ let mut text = String::new(); text.push_str("!"); let part = V::int(s0); rt.show(&mut text, &part, At(0, 97606, 97607))?; V::string(text) }).borrow().text()]));
 }
unreachable!("a body without a value")
}

fn xsh_290_operand_list(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(290);
let len1 = (s1.len() as i64);
return Ok(V::list(vec![V::int(s0), V::int(len1), V::int(rt.mul(s0, (2_i64), At(0, 97690, 97695))?)]));
}

fn xsh_291_case_operand_call(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(291);
let len1 = (s1.len() as i64);
let mut s3 = { let a0 = s0; let a1 = s1; rt.enter_call(290); let result = xsh_290_operand_list(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 290, At(0, 97888, 97909))) }?;
let mut s4 = { let a1 = { let left = { let base = { let a0 = (0_i64); let a1 = s1; rt.enter_call(290); let result = xsh_290_operand_list(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 290, At(0, 97931, 97952))) }?; let element = { let index = (0_i64); rt.list_at(base.borrow(), index, At(0, 97931, 97955))?.int() }; element }; let right = rt.rem(len1, (3_i64), At(0, 97958, 97977))?; rt.add(left, right, At(0, 97931, 97977))? }; rt.list_int_at(s3.borrow(), a1, At(0, 97926, 97978))? };
let mut s5 = { let base = { let a0 = s0; let a1 = s1; rt.enter_call(290); let result = xsh_290_operand_list(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 290, At(0, 97997, 98018))) }?; let element = { let index = (1_i64); rt.list_at(base.borrow(), index, At(0, 97997, 98021))?.int() }; element };
let mut s6 = { let a0 = s0; let a1 = s1; rt.enter_call(288); let result = xsh_288_operand_record(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 288, At(0, 98037, 98060))) }?;
let mut s7 = { let base = { let a0 = s0; let a1 = s1; rt.enter_call(288); let result = xsh_288_operand_record(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 288, At(0, 98075, 98098))) }?; let element = image.shape30.field(base.borrow(), 1, At(0, 98075, 98104))?.int(); element };
return Ok(V::list(vec![V::int(s4), V::int(s5), V::int(image.shape30.field(s6.borrow(), 1, At(0, 98128, 98140))?.int()), V::int(s7)]));
}

fn xsh_292_case_operand_method(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(292);
let len1 = (s1.len() as i64);
let mut s4 = { let mut __items = rt.list_builder(2); let item = V::str(s1); __items.push(item, At(0, 98336, 98340))?; let item = { let mut items = Vec::new(); { let list = image.constants[214].borrow(); let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(0, 98350, 98373))?; position += 1; let mut s3 = value; if (s3.text() != s1) { let item = s3.to_owned(); items.push(item); } } } V::list(items) }; __items.splice(item, At(0, 98342, 98391))?; __items.finish() };
let mut s5 = rt.join(s4.borrow(), image.constants[215].borrow(), At(0, 98408, 98423))?;
let mut s6 = { let a0_value = { let a0 = s0; let a1 = s1; rt.enter_call(289); let result = xsh_289_operand_text(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 289, At(0, 98440, 98461))) }?; let a0 = a0_value.text(); rt.lower(a0, At(0, 98440, 98469))? };
let mut s7 = { let a0_value = { let a0_value = { let a0 = s0; let a1 = s1; rt.enter_call(289); let result = xsh_289_operand_text(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 289, At(0, 98484, 98505))) }?; let a0 = a0_value.text(); rt.split(a0, ",") }; let a0 = a0_value.borrow(); rt.join(a0, image.constants[216].borrow(), At(0, 98484, 98526))? };
let mut s8 = { let a0_value = { let a0 = s0; let a1 = s1; rt.enter_call(289); let result = xsh_289_operand_text(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 289, At(0, 98539, 98560))) }?; let a0 = a0_value.text(); rt.byte_slice(a0, (0_i64), len1, At(0, 98539, 98591))? };
return Ok(V::list(vec![s6, s5, s7, s8]));
}

fn xsh_293_temporary_list_result(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(293);
if (s0 > (0_i64)) { return Err::<V, Exit>({ let s2 = image.constants[1].clone(); { let s3 = s0; raise("Case", "Case", "Failed", vec![("message", s2), ("code", V::int(s3))]) } });
 }
return Ok::<V, Exit>(V::list(vec![V::int(s0), V::int(rt.add(s0, (1_i64), At(0, 98836, 98841))?)]));
}

fn xsh_294_case_index_temporary(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(294);
let len1 = (s1.len() as i64);
let mut s3 = (if (s0 > (0_i64)) { { V::list(vec![V::int(s0), V::int(rt.add(s0, (1_i64), At(0, 99096, 99101))?), V::int(rt.add(s0, (2_i64), At(0, 99103, 99108))?)]) } } else { { V::null() } });
let mut s4 = image.constants[61].clone();
let mut s5 = (if ((s0 >= (0_i64)) && (s0 < (3_i64))) { { s0 } } else { { (0_i64) } });
let mut s7 = { let base = match present(s3.clone()) { None => s4.clone(), Some(value) => { let s6 = value; s6.clone() } }; let element = { let index = s5; rt.list_at(base.borrow(), index, At(0, 99225, 99254))?.int() }; element };
let mut s9 = { let base = match present(s3.clone()) { None => s4.clone(), Some(value) => { let s8 = value; s8.clone() } }; let element = rt.from_end(base.borrow(), 1, At(0, 99268, 99291))?.int(); element };
let mut s11 = { let base = match present(s3.clone()) { None => s4.clone(), Some(value) => { let s10 = value; s10.clone() } }; let element = rt.from_end(base.borrow(), 2, At(0, 99308, 99331))?.int(); element };
let mut s12 = { let base = (if (s0 > (0_i64)) { { V::list(vec![V::int(s0), V::int(rt.add(s0, (1_i64), At(0, 99367, 99372))?)]) } } else { { image.constants[190].clone() } }); let element = rt.from_end(base.borrow(), 1, At(0, 99351, 99396))?.int(); element };
let mut s13 = V::empty_map();
{ let key = "a"; let value = (if (s0 > (0_i64)) { { V::int(s0) } } else { { V::int((10_i64)) } }); rt.text_map_store(&mut s13, key, value); }
let mut s14 = (if (s0 > (0_i64)) { { s13.clone() } } else { { V::null() } });
let mut s16 = { let base = match present(s14.clone()) { None => s13.clone(), Some(value) => { let s15 = value; s15.clone() } }; let element = { let key = image.constants[81].clone(); rt.text_at(base.borrow(), key.text(), At(0, 99548, 99572))?.int() }; element };
let mut s17 = V::empty_map();
let mut s18 = (if (s0 > (0_i64)) { { s0 } } else { { (5_i64) } });
{ let key = s18; let value = (if (s0 > (0_i64)) { { V::int(s0) } } else { { V::int((15_i64)) } }); rt.int_map_store(&mut s17, key, value); }
let mut s19 = (if (s0 > (0_i64)) { { s17.clone() } } else { { V::null() } });
let mut s21 = { let base = match present(s19.clone()) { None => s17.clone(), Some(value) => { let s20 = value; s20.clone() } }; let element = { let key = s18; rt.int_at(base.borrow(), key, At(0, 99783, 99812))?.int() }; element };
let mut s22 = (if (s0 > (0_i64)) { { V::list(vec![V::int(len1)]) } } else { { V::null() } });
let mut s24 = { let base = match present(s22.clone()) { None => image.constants[217].clone(), Some(value) => { let s23 = value; s23.clone() } }; let element = { let index = (0_i64); rt.list_at(base.borrow(), index, At(0, 99899, 99916))?.int() }; element };
let mut s25 = { let base = match { let a0 = s0; rt.enter_call(293); let result = xsh_293_temporary_list_result(rt, image, a0); result.map_err(|exit| rt.left(exit, 293, At(0, 99938, 99962))) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[218].clone() } }; let element = { let index = (if (s0 > (0_i64)) { { (0_i64) } } else { { (1_i64) } }); rt.list_at(base.borrow(), index, At(0, 99937, 100002))?.int() }; element };
let mut s26 = { let base = match { let a0 = s0; rt.enter_call(293); let result = xsh_293_temporary_list_result(rt, image, a0); result.map_err(|exit| rt.left(exit, 293, At(0, 100024, 100048))) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[218].clone() } }; let element = rt.from_end(base.borrow(), 1, At(0, 100023, 100065))?.int(); element };
let mut s27 = (if (s0 > (0_i64)) { { V::list(vec![image.constants[219].clone(), V::str(s1)]) } } else { { V::null() } });
let mut s29 = (({ let base = match present(s27.clone()) { None => image.constants[220].clone(), Some(value) => { let s28 = value; s28.clone() } }; let element = { let index = (0_i64); rt.list_at(base.borrow(), index, At(0, 100151, 100182))?.to_owned() }; element }).borrow().text().len() as i64);
let mut s31 = (({ let base = match present(s27.clone()) { None => image.constants[220].clone(), Some(value) => { let s30 = value; s30.clone() } }; let element = rt.from_end(base.borrow(), 1, At(0, 100212, 100244))?.to_owned(); element }).borrow().text().len() as i64);
let mut s32 = (if (s0 > (0_i64)) { { image.constants[221].clone() } } else { { V::null() } });
let mut s34 = (if { let base = match present(s32.clone()) { None => image.constants[222].clone(), Some(value) => { let s33 = value; s33.clone() } }; let element = { let index = (0_i64); rt.list_at(base.borrow(), index, At(0, 100339, 100366))?.bool() }; element } { { (1_i64) } } else { { (0_i64) } });
let mut s35 = (if (s0 > (0_i64)) { { V::list(vec![V::list(vec![V::int(s0)]), V::list(vec![V::int(rt.add(s0, (1_i64), At(0, 100435, 100440))?)])]) } } else { { V::null() } });
let mut s37 = { let base = { let base = match present(s35.clone()) { None => image.constants[223].clone(), Some(value) => { let s36 = value; s36.clone() } }; let element = { let index = s5; rt.list_at(base.borrow(), index, At(0, 100472, 100504))?.to_owned() }; element }; let element = { let index = (0_i64); rt.list_at(base.borrow(), index, At(0, 100472, 100507))?.int() }; element };
let mut s39 = { let base = { let base = match present(s35.clone()) { None => image.constants[223].clone(), Some(value) => { let s38 = value; s38.clone() } }; let element = rt.from_end(base.borrow(), 1, At(0, 100526, 100552))?.to_owned(); element }; let element = { let index = (0_i64); rt.list_at(base.borrow(), index, At(0, 100526, 100555))?.int() }; element };
return Ok({ let mut items = Vec::with_capacity(14); let item = V::int(s7); items.push(item); let item = V::int(s9); items.push(item); let item = V::int(s11); items.push(item); let item = V::int(s12); items.push(item); let item = V::int(s16); items.push(item); let item = V::int(s21); items.push(item); let item = V::int(s24); items.push(item); let item = V::int(s25); items.push(item); let item = V::int(s26); items.push(item); let item = V::int(s29); items.push(item); let item = V::int(s31); items.push(item); let item = V::int(s34); items.push(item); let item = V::int(s37); items.push(item); let item = V::int(s39); items.push(item); V::list(items) });
}

fn xsh_295_case_index_temporary_fault(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(295);
let len1 = (s1.len() as i64);
let mut s3 = (if (s0 == (0_i64)) { { V::null() } } else { { V::list(vec![V::int(s0)]) } });
let mut s4 = (if (s0 > (0_i64)) { { len1 } } else { { s0 } });
return Ok({ let base = match present(s3) { None => V::empty_list(), Some(value) => { let s5 = value; s5 } }; let element = { let index = s4; rt.list_at(base.borrow(), index, At(0, 100997, 101020))?.int() }; element });
}

fn xsh_296_case_index_temporary_result_fault(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(296);
let _ = V::str(s1);
return Ok({ let base = match { let a0 = s0; rt.enter_call(293); let result = xsh_293_temporary_list_result(rt, image, a0); result.map_err(|exit| rt.left(exit, 293, At(0, 101109, 101133))) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; V::empty_list() } }; let element = { let index = (0_i64); rt.list_at(base.borrow(), index, At(0, 101108, 101143))?.int() }; element });
}

fn xsh_297_case_set_ops(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(297);
let mut s3 = { rt.module_call(RuntimeOp::SetEmpty, vec![], At(0, 101302, 101313), 0u8) }?;
s3 = { let set = s3; let item = V::str(s1); rt.set_add(set, item, At(0, 101323, 101337))? };
s3 = { let set = s3; let item = image.constants[224].clone(); rt.set_add(set, item, At(0, 101347, 101365))? };
s3 = { let set = s3; let item = image.constants[224].clone(); rt.set_add(set, item, At(0, 101375, 101393))? };
let mut s4 = { let set = s3.clone(); let item = image.constants[224].clone(); rt.set_remove(set, item, At(0, 101410, 101431))? };
let mut s5 = { let set = s4.clone(); rt.set_to_list(set, At(0, 101447, 101464))? };
let _ = s0;
return Ok({ let mut items = Vec::with_capacity(9); let item = V::int(s3.borrow().count()); items.push(item); let item = V::int(s4.borrow().count()); items.push(item); let item = (if rt.member((V::str(s1)).borrow(), s3.borrow(), At(0, 101523, 101535))? { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); let item = (if rt.member(image.constants[224].borrow(), s3.borrow(), At(0, 101561, 101577))? { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); let item = (if rt.member(image.constants[224].borrow(), s4.borrow(), At(0, 101603, 101622))? { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); let item = (if !rt.member((V::str(s1)).borrow(), s4.borrow(), At(0, 101648, 101667))? { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); let item = (if (s3.borrow().count() == 0) { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); let item = (if (s4.borrow().count() == 0) { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); let item = V::int(s5.borrow().list_count()); items.push(item); V::list(items) });
}

fn xsh_298_case_set_binary(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(298);
let len1 = (s1.len() as i64);
let mut s3 = { let list = V::list(vec![V::int(s0), V::int((1_i64)), V::int((2_i64))]); rt.list_to_set(list, At(0, 101874, 101893))? };
let mut s4 = { let list = V::list(vec![V::int((2_i64)), V::int((3_i64)), V::int(len1)]); rt.list_to_set(list, At(0, 101918, 101951))? };
let mut s5 = rt.set_binary(xsh::native_lex::read::BinaryOp::Union, s3.clone(), s4.clone(), At(0, 101966, 101978))?;
let mut s6 = rt.set_binary(xsh::native_lex::read::BinaryOp::Intersect, s3.clone(), s4.clone(), At(0, 101993, 102005))?;
let mut s7 = rt.set_binary(xsh::native_lex::read::BinaryOp::Sub, s3.clone(), s4.clone(), At(0, 102019, 102031))?;
return Ok({ let mut items = Vec::with_capacity(5); let item = V::int(s5.borrow().count()); items.push(item); let item = V::int(s6.borrow().count()); items.push(item); let item = V::int(s7.borrow().count()); items.push(item); let item = (if rt.member((V::int(s0)).borrow(), s5.borrow(), At(0, 102093, 102103))? { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); let item = (if rt.member((V::int(s0)).borrow(), s7.borrow(), At(0, 102129, 102138))? { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); V::list(items) });
}

fn xsh_300_case_hybrid_set(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(300);
let mut s3 = { let a0 = V::int(s0); let a1 = V::str(s1); rt.enter_call(299); let result = rt.call_interpreted(BOUNDARIES_300[0], vec![a0, a1], At(0, 102423, 102447)); result }?;
let mut s4 = { let set = s3.clone(); let item = image.constants[50].clone(); rt.set_add(set, item, At(0, 102462, 102477))? };
return Ok(V::list(vec![V::int(s3.borrow().count()), V::int(s4.borrow().count()), (if rt.member((V::str(s1)).borrow(), s4.borrow(), At(0, 102511, 102524))? { { V::int((1_i64)) } } else { { V::int((0_i64)) } })]));
}

fn xsh_301_case_alternation_match(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(301);
let len1 = (s1.len() as i64);
let mut s3 = (if (s0 < (0_i64)) { { image.constants[225].clone() } } else if (s0 == (0_i64)) { { image.constants[226].clone() } } else { { image.constants[227].clone() } });
return Ok({ let subject = s3; if ((subject.borrow()).is("Empty")) || ((subject.borrow()).is("Short")) { { len1 } } else if subject.borrow().is("Long") { { s0 } } else { unreachable!("a match that names every variant") } });
}

fn xsh_302_outcome_fetch(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(302);
if (s0 < (0_i64)) { return Err::<i64, Exit>({ let error = image.constants[228].clone(); raise_value(error) });
 }
return Ok::<i64, Exit>(rt.add(s0, (1_i64), At(0, 102974, 102979))?);
}

fn xsh_303_outcome_relay(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(303);
return Ok::<i64, Exit>({ let left = match { let a0 = s0; rt.enter_call(302); let result = xsh_302_outcome_fetch(rt, image, a0); result.map_err(|exit| rt.left(exit, 302, At(0, 103047, 103063))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 103047, 103064))) }; let right = (2_i64); rt.add(left, right, At(0, 103047, 103068))? });
}

fn xsh_304_case_enum_error(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(304);
let len1 = (s1.len() as i64);
let mut s3 = match { let a0 = s0; rt.enter_call(303); let result = xsh_303_outcome_relay(rt, image, a0); result.map_err(|exit| rt.left(exit, 303, At(0, 103164, 103180))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 103164, 103181))) };
return Ok::<V, Exit>(V::list(vec![V::int(s3), V::int(len1)]));
}

pub const NATIVE: &[Native<Image>] = &[
    Native { index: 0, name: "case_copies", depth: 1, fallible: true, run: |rt, image, args| { let call_site = rt.entry_call_site(); xsh_0_case_copies(rt, image, call_site, args.at(0).int(), args.at(1).text()) }, boundaries: &[], fallbacks: &[] },
    Native { index: 1, name: "checked", depth: 1, fallible: true, run: |rt, image, args| xsh_1_checked(rt, image, args.at(0).int()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 2, name: "case_kept_result", depth: 2, fallible: true, run: |rt, image, args| xsh_2_case_kept_result(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 3, name: "case_result_items", depth: 2, fallible: true, run: |rt, image, args| xsh_3_case_result_items(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 4, name: "case_result_choice", depth: 2, fallible: true, run: |rt, image, args| xsh_4_case_result_choice(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 5, name: "case_result_record", depth: 2, fallible: false, run: |rt, image, args| xsh_5_case_result_record(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 6, name: "case_unsigned_let", depth: 1, fallible: false, run: |rt, image, args| xsh_6_case_unsigned_let(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 7, name: "case_unsigned_assign", depth: 1, fallible: false, run: |rt, image, args| xsh_7_case_unsigned_assign(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 8, name: "case_parts", depth: 1, fallible: false, run: |rt, image, args| xsh_8_case_parts(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 9, name: "case_call_order", depth: 2, fallible: true, run: |rt, image, args| xsh_9_case_call_order(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 10, name: "case_written_list", depth: 1, fallible: false, run: |rt, image, args| xsh_10_case_written_list(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 11, name: "case_kept_items", depth: 1, fallible: false, run: |rt, image, args| xsh_11_case_kept_items(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 12, name: "case_guard", depth: 1, fallible: false, run: |rt, image, args| xsh_12_case_guard(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 13, name: "case_find", depth: 1, fallible: false, run: |rt, image, args| xsh_13_case_find(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 14, name: "case_edges", depth: 1, fallible: false, run: |rt, image, args| xsh_14_case_edges(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 15, name: "propagated", depth: 2, fallible: true, run: |rt, image, args| xsh_15_propagated(rt, image, args.at(0).int()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 16, name: "returned", depth: 3, fallible: true, run: |rt, image, args| xsh_16_returned(rt, image, args.at(0).int()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 17, name: "held", depth: 3, fallible: true, run: |rt, image, args| xsh_17_held(rt, image, args.at(0).int()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 18, name: "stated", depth: 4, fallible: true, run: |rt, image, args| xsh_18_stated(rt, image, args.at(0).int()).map(|()| V::unit()), boundaries: &[], fallbacks: &[] },
    Native { index: 19, name: "case_path_returned", depth: 4, fallible: true, run: |rt, image, args| xsh_19_case_path_returned(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 20, name: "case_path_kept", depth: 4, fallible: true, run: |rt, image, args| xsh_20_case_path_kept(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 21, name: "case_path_stated", depth: 5, fallible: true, run: |rt, image, args| xsh_21_case_path_stated(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 22, name: "case_path_handled", depth: 4, fallible: true, run: |rt, image, args| xsh_22_case_path_handled(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 23, name: "case_path_unpropagated", depth: 4, fallible: true, run: |rt, image, args| xsh_23_case_path_unpropagated(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 24, name: "case_spin", depth: 1, fallible: false, run: |rt, image, args| { let call_site = rt.entry_call_site(); xsh_24_case_spin(rt, image, call_site, args.at(0).int(), args.at(1).text()).map(V::int) }, boundaries: &[], fallbacks: &[] },
    Native { index: 25, name: "size_of", depth: 1, fallible: false, run: |rt, image, args| xsh_25_size_of(rt, image, args.at(0).text(), args.or(1, &image.constants[4]).int(), args.or(2, &image.constants[5])), boundaries: &[], fallbacks: &[] },
    Native { index: 26, name: "moved", depth: 1, fallible: false, run: |rt, image, args| xsh_26_moved(rt, image, args.at(0).to_owned(), args.at(1).int(), args.or(2, &image.constants[6]).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 27, name: "size_name", depth: 1, fallible: false, run: |rt, image, args| xsh_27_size_name(rt, image, args.at(0)), boundaries: &[], fallbacks: &[] },
    Native { index: 28, name: "case_variants", depth: 2, fallible: false, run: |rt, image, args| xsh_28_case_variants(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 29, name: "case_record_stores", depth: 2, fallible: false, run: |rt, image, args| xsh_29_case_record_stores(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 30, name: "wound", depth: 1, fallible: false, run: |rt, image, args| xsh_30_wound(rt, image, args.at(0).to_owned(), args.at(1).int()), boundaries: &[], fallbacks: &[] },
    Native { index: 31, name: "case_record_handed", depth: 2, fallible: false, run: |rt, image, args| xsh_31_case_record_handed(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 32, name: "case_bytes", depth: 1, fallible: false, run: |rt, image, args| xsh_32_case_bytes(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 33, name: "case_byte_overflow", depth: 1, fallible: false, run: |rt, image, args| xsh_33_case_byte_overflow(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 34, name: "case_division", depth: 1, fallible: false, run: |rt, image, args| xsh_34_case_division(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 35, name: "case_regex", depth: 1, fallible: false, run: |rt, image, args| xsh_35_case_regex(rt, image, args.at(0).int(), args.at(1).text()).map(V::bool), boundaries: &[], fallbacks: &[] },
    Native { index: 36, name: "case_numbers", depth: 1, fallible: false, run: |rt, image, args| xsh_36_case_numbers(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 37, name: "lookup", depth: 1, fallible: false, run: |rt, image, args| xsh_37_lookup(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 38, name: "case_optional_binding", depth: 2, fallible: false, run: |rt, image, args| xsh_38_case_optional_binding(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 39, name: "case_from_end", depth: 1, fallible: false, run: |rt, image, args| xsh_39_case_from_end(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 40, name: "case_decode", depth: 1, fallible: false, run: |rt, image, args| xsh_40_case_decode(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 41, name: "case_decode_error", depth: 1, fallible: true, run: |rt, image, args| xsh_41_case_decode_error(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 42, name: "case_ranges", depth: 1, fallible: false, run: |rt, image, args| xsh_42_case_ranges(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 43, name: "case_range_ends", depth: 1, fallible: false, run: |rt, image, args| xsh_43_case_range_ends(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 44, name: "case_map_index", depth: 1, fallible: false, run: |rt, image, args| xsh_44_case_map_index(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 45, name: "case_join", depth: 1, fallible: false, run: |rt, image, args| xsh_45_case_join(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 46, name: "case_constant_records", depth: 1, fallible: false, run: |rt, image, args| xsh_46_case_constant_records(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 49, name: "case_record_field_order", depth: 1, fallible: false, run: |rt, image, args| xsh_49_case_record_field_order(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 50, name: "record_list_item", depth: 1, fallible: true, run: |rt, image, args| xsh_50_record_list_item(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 51, name: "case_record_direct_list", depth: 2, fallible: true, run: |rt, image, args| xsh_51_case_record_direct_list(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 52, name: "record_mixed_item", depth: 1, fallible: true, run: |rt, image, args| xsh_52_record_mixed_item(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 53, name: "case_record_mixed_consumer", depth: 2, fallible: true, run: |rt, image, args| xsh_53_case_record_mixed_consumer(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 54, name: "record_narrow", depth: 1, fallible: false, run: |rt, image, args| xsh_54_record_narrow(rt, image, args.at(0)), boundaries: &[], fallbacks: &[] },
    Native { index: 55, name: "case_record_width", depth: 2, fallible: false, run: |rt, image, args| xsh_55_case_record_width(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 56, name: "long_list_item", depth: 1, fallible: true, run: |rt, image, args| xsh_56_long_list_item(rt, image, args.at(0).int(), args.at(1).int(), args.at(2).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 57, name: "case_long_list", depth: 2, fallible: true, run: |rt, image, args| xsh_57_case_long_list(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 58, name: "case_long_nested", depth: 1, fallible: false, run: |rt, image, args| xsh_58_case_long_nested(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 59, name: "case_long_record_snapshots", depth: 2, fallible: false, run: |rt, image, args| xsh_59_case_long_record_snapshots(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 60, name: "case_list_shapes", depth: 1, fallible: false, run: |rt, image, args| xsh_60_case_list_shapes(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 61, name: "long_word", depth: 1, fallible: false, run: |rt, image, args| xsh_61_long_word(rt, image, args.or(0, &image.constants[31]).int(), args.or(1, &image.constants[32]).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 62, name: "case_long_checks_defaults", depth: 2, fallible: true, run: |rt, image, args| xsh_62_case_long_checks_defaults(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 63, name: "case_word_ops", depth: 1, fallible: false, run: |rt, image, args| xsh_63_case_word_ops(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 64, name: "case_word_shift_count", depth: 1, fallible: false, run: |rt, image, args| xsh_64_case_word_shift_count(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 65, name: "case_bytes_reads", depth: 1, fallible: false, run: |rt, image, args| xsh_65_case_bytes_reads(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 66, name: "case_bytes_sum", depth: 1, fallible: false, run: |rt, image, args| xsh_66_case_bytes_sum(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 67, name: "case_bytes_slice", depth: 1, fallible: false, run: |rt, image, args| xsh_67_case_bytes_slice(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 68, name: "case_bytes_pack", depth: 1, fallible: true, run: |rt, image, args| xsh_68_case_bytes_pack(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 69, name: "case_bytes_pack_errors", depth: 1, fallible: false, run: |rt, image, args| xsh_69_case_bytes_pack_errors(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 70, name: "error_make", depth: 1, fallible: false, run: |rt, image, args| xsh_70_error_make(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 71, name: "case_error_raised", depth: 2, fallible: true, run: |rt, image, args| xsh_71_case_error_raised(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 72, name: "case_error_branch", depth: 1, fallible: true, run: |rt, image, args| xsh_72_case_error_branch(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 73, name: "case_error_fallback", depth: 3, fallible: false, run: |rt, image, args| xsh_73_case_error_fallback(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 74, name: "case_discard_comp", depth: 1, fallible: false, run: |rt, image, args| xsh_74_case_discard_comp(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 75, name: "case_bytes_module", depth: 1, fallible: true, run: |rt, image, args| xsh_75_case_bytes_module(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 76, name: "case_bytes_module_errors", depth: 1, fallible: false, run: |rt, image, args| xsh_76_case_bytes_module_errors(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 77, name: "frame_size_sum", depth: 1, fallible: false, run: |rt, image, args| xsh_77_frame_size_sum(rt, image, args.at(0)).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 78, name: "frame_rank", depth: 1, fallible: false, run: |rt, image, args| xsh_78_frame_rank(rt, image, args.at(0)).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 79, name: "case_variant_patterns", depth: 2, fallible: false, run: |rt, image, args| xsh_79_case_variant_patterns(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 80, name: "case_variant_fields", depth: 1, fallible: false, run: |rt, image, args| xsh_80_case_variant_fields(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 81, name: "variant_helper", depth: 1, fallible: false, run: |rt, image, args| xsh_81_variant_helper(rt, image, args.at(0).int()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 82, name: "case_variant_call", depth: 2, fallible: false, run: |rt, image, args| xsh_82_case_variant_call(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 83, name: "case_record_spread", depth: 1, fallible: false, run: |rt, image, args| xsh_83_case_record_spread(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 84, name: "case_const_spread", depth: 1, fallible: false, run: |rt, image, args| xsh_84_case_const_spread(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 85, name: "pick_index", depth: 1, fallible: false, run: |rt, image, args| xsh_85_pick_index(rt, image, args.at(0).int()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 86, name: "pick_key", depth: 1, fallible: false, run: |rt, image, args| xsh_86_pick_key(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 87, name: "pick_bytes", depth: 1, fallible: false, run: |rt, image, args| xsh_87_pick_bytes(rt, image, args.at(0).int()), boundaries: &[], fallbacks: &[] },
    Native { index: 88, name: "case_method_call_args", depth: 2, fallible: true, run: |rt, image, args| xsh_88_case_method_call_args(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 89, name: "case_list_slice", depth: 1, fallible: false, run: |rt, image, args| xsh_89_case_list_slice(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 90, name: "case_bytes_loop_slice", depth: 1, fallible: false, run: |rt, image, args| xsh_90_case_bytes_loop_slice(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 91, name: "case_str_map", depth: 1, fallible: false, run: |rt, image, args| xsh_91_case_str_map(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 92, name: "case_compound_stores", depth: 1, fallible: false, run: |rt, image, args| xsh_92_case_compound_stores(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 93, name: "case_str_methods", depth: 1, fallible: true, run: |rt, image, args| xsh_93_case_str_methods(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 94, name: "pick_rel", depth: 1, fallible: false, run: |rt, image, args| xsh_94_pick_rel(rt, image, args.at(0), args.at(1).int()), boundaries: &[], fallbacks: &[] },
    Native { index: 95, name: "case_utf8_nullmatch", depth: 2, fallible: true, run: |rt, image, args| xsh_95_case_utf8_nullmatch(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 96, name: "case_pipelines", depth: 1, fallible: false, run: |rt, image, args| xsh_96_case_pipelines(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 97, name: "problem_of", depth: 1, fallible: true, run: |rt, image, args| xsh_97_problem_of(rt, image, args.at(0).int()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 98, name: "problem_size", depth: 1, fallible: false, run: |rt, image, args| xsh_98_problem_size(rt, image, args.at(0)).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 99, name: "problem_result_size", depth: 1, fallible: false, run: |rt, image, args| xsh_99_problem_result_size(rt, image, args.at(0)).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 100, name: "problem_text", depth: 1, fallible: false, run: |rt, image, args| xsh_100_problem_text(rt, image, args.at(0), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 101, name: "case_error_patterns", depth: 2, fallible: false, run: |rt, image, args| xsh_101_case_error_patterns(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 102, name: "case_path_stores", depth: 1, fallible: false, run: |rt, image, args| xsh_102_case_path_stores(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 103, name: "tag_name", depth: 1, fallible: false, run: |rt, image, args| xsh_103_tag_name(rt, image, args.at(0).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 104, name: "code_of", depth: 1, fallible: false, run: |rt, image, args| xsh_104_code_of(rt, image, args.at(0).text(), args.at(1).int()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 105, name: "case_str_match", depth: 2, fallible: false, run: |rt, image, args| xsh_105_case_str_match(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 106, name: "find_limit", depth: 1, fallible: false, run: |rt, image, args| xsh_106_find_limit(rt, image, args.at(0).int(), args.at(1).int()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 107, name: "count_bytes", depth: 1, fallible: false, run: |rt, image, args| xsh_107_count_bytes(rt, image, args.at(0).text()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 108, name: "early", depth: 1, fallible: true, run: |rt, image, args| xsh_108_early(rt, image, args.at(0).int()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 109, name: "case_loops", depth: 2, fallible: false, run: |rt, image, args| xsh_109_case_loops(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 110, name: "case_list_concat", depth: 1, fallible: false, run: |rt, image, args| xsh_110_case_list_concat(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 111, name: "case_const_tags", depth: 2, fallible: false, run: |rt, image, args| xsh_111_case_const_tags(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 112, name: "byte_shift", depth: 1, fallible: false, run: |rt, image, args| xsh_112_byte_shift(rt, image, args.at(0).int(), args.at(1).int()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 113, name: "byte_width", depth: 1, fallible: false, run: |rt, image, args| xsh_113_byte_width(rt, image, args.at(0).int()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 114, name: "case_bytes_computed", depth: 2, fallible: true, run: |rt, image, args| xsh_114_case_bytes_computed(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 115, name: "case_result_patterns", depth: 1, fallible: true, run: |rt, image, args| xsh_115_case_result_patterns(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 116, name: "case_result_propagate", depth: 1, fallible: true, run: |rt, image, args| xsh_116_case_result_propagate(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 117, name: "case_result_statements", depth: 1, fallible: false, run: |rt, image, args| xsh_117_case_result_statements(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 118, name: "case_for_enumerate", depth: 1, fallible: false, run: |rt, image, args| xsh_118_case_for_enumerate(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 119, name: "case_for_enumerate_break", depth: 1, fallible: false, run: |rt, image, args| xsh_119_case_for_enumerate_break(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 120, name: "case_for_map", depth: 1, fallible: false, run: |rt, image, args| xsh_120_case_for_map(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 121, name: "case_method_results", depth: 1, fallible: true, run: |rt, image, args| xsh_121_case_method_results(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 122, name: "hybrid_countdown", depth: 2, fallible: false, run: |rt, image, args| xsh_122_hybrid_countdown(rt, image, args.at(0).int()).map(V::int), boundaries: &[], fallbacks: FALLBACKS_122 },
    Native { index: 123, name: "case_hybrid_recursive", depth: 2, fallible: false, run: |rt, image, args| xsh_123_case_hybrid_recursive(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: FALLBACKS_123 },
    Native { index: 125, name: "case_hybrid_construct", depth: 1, fallible: false, run: |rt, image, args| xsh_125_case_hybrid_construct(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: BOUNDARIES_125, fallbacks: &[] },
    Native { index: 126, name: "hybrid_forward", depth: 1, fallible: false, run: |rt, image, args| xsh_126_hybrid_forward(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: BOUNDARIES_126, fallbacks: &[] },
    Native { index: 127, name: "case_hybrid_transitive", depth: 2, fallible: false, run: |rt, image, args| xsh_127_case_hybrid_transitive(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 129, name: "case_hybrid_result", depth: 1, fallible: true, run: |rt, image, args| xsh_129_case_hybrid_result(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: BOUNDARIES_129, fallbacks: &[] },
    Native { index: 130, name: "case_hybrid_propagate", depth: 1, fallible: true, run: |rt, image, args| xsh_130_case_hybrid_propagate(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: BOUNDARIES_130, fallbacks: &[] },
    Native { index: 132, name: "case_hybrid_nested", depth: 1, fallible: true, run: |rt, image, args| xsh_132_case_hybrid_nested(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: BOUNDARIES_132, fallbacks: &[] },
    Native { index: 134, name: "case_hybrid_handled", depth: 1, fallible: true, run: |rt, image, args| xsh_134_case_hybrid_handled(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: BOUNDARIES_134, fallbacks: &[] },
    Native { index: 135, name: "hybrid_defer_fails", depth: 1, fallible: true, run: |rt, image, args| xsh_135_hybrid_defer_fails(rt, image, args.at(0).int()).map(|()| V::unit()), boundaries: &[], fallbacks: &[] },
    Native { index: 137, name: "case_hybrid_defer", depth: 1, fallible: true, run: |rt, image, args| xsh_137_case_hybrid_defer(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: BOUNDARIES_137, fallbacks: &[] },
    Native { index: 139, name: "case_sqlite_execute", depth: 1, fallible: true, run: |rt, image, args| xsh_139_case_sqlite_execute(rt, image, args.at(0), args.at(1).int(), args.at(2).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 140, name: "case_sqlite_query", depth: 1, fallible: true, run: |rt, image, args| xsh_140_case_sqlite_query(rt, image, args.at(0), args.at(1).int(), args.at(2).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 141, name: "case_sqlite_transaction", depth: 1, fallible: true, run: |rt, image, args| xsh_141_case_sqlite_transaction(rt, image, args.at(0), args.at(1).int(), args.at(2).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 142, name: "sqlite_closed_code", depth: 1, fallible: false, run: |rt, image, args| xsh_142_sqlite_closed_code(rt, image, args.at(0)).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 143, name: "case_sqlite_close", depth: 2, fallible: true, run: |rt, image, args| xsh_143_case_sqlite_close(rt, image, args.at(0), args.at(1).int(), args.at(2).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 144, name: "case_sqlite_defer", depth: 1, fallible: true, run: |rt, image, args| xsh_144_case_sqlite_defer(rt, image, args.at(0), args.at(1).int(), args.at(2).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 145, name: "sqlite_alias", depth: 1, fallible: false, run: |rt, image, args| xsh_145_sqlite_alias(rt, image, args.at(0)), boundaries: &[], fallbacks: &[] },
    Native { index: 146, name: "case_sqlite_identity", depth: 2, fallible: true, run: |rt, image, args| xsh_146_case_sqlite_identity(rt, image, args.at(0), args.at(1).int(), args.at(2).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 149, name: "case_hybrid_sqlite_boundary", depth: 1, fallible: true, run: |rt, image, args| xsh_149_case_hybrid_sqlite_boundary(rt, image, args.at(0), args.at(1).int(), args.at(2).text()), boundaries: BOUNDARIES_149, fallbacks: &[] },
    Native { index: 150, name: "case_let_discard", depth: 2, fallible: true, run: |rt, image, args| xsh_150_case_let_discard(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 151, name: "default_total", depth: 2, fallible: false, run: |rt, image, args| xsh_151_default_total(rt, image, args.or(0, &image.constants[141]), args.or(1, &image.constants[49]), args.or(2, &image.constants[142]), args.or(3, &image.constants[143]), args.or(4, &image.constants[144]), args.or(5, &image.constants[145]).int()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 152, name: "case_defaults", depth: 3, fallible: false, run: |rt, image, args| xsh_152_case_defaults(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 153, name: "case_str_map_index", depth: 1, fallible: false, run: |rt, image, args| xsh_153_case_str_map_index(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 154, name: "case_partial_targets", depth: 1, fallible: false, run: |rt, image, args| xsh_154_case_partial_targets(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 155, name: "call_name", depth: 1, fallible: false, run: |rt, image, args| xsh_155_call_name(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 156, name: "call_num", depth: 1, fallible: false, run: |rt, image, args| xsh_156_call_num(rt, image, args.at(0).int()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 157, name: "case_membership_calls", depth: 2, fallible: false, run: |rt, image, args| xsh_157_case_membership_calls(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 158, name: "case_nested_stores", depth: 1, fallible: false, run: |rt, image, args| xsh_158_case_nested_stores(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 159, name: "unit_check", depth: 1, fallible: true, run: |rt, image, args| xsh_159_unit_check(rt, image, args.at(0).int(), args.at(1).text()).map(|()| V::unit()), boundaries: &[], fallbacks: &[] },
    Native { index: 160, name: "case_unit_returns", depth: 2, fallible: true, run: |rt, image, args| xsh_160_case_unit_returns(rt, image, args.at(0).int(), args.at(1).text()).map(|()| V::unit()), boundaries: &[], fallbacks: &[] },
    Native { index: 161, name: "size_result", depth: 1, fallible: true, run: |rt, image, args| xsh_161_size_result(rt, image, args.at(0).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 162, name: "case_str_match_result", depth: 2, fallible: true, run: |rt, image, args| xsh_162_case_str_match_result(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 163, name: "case_bytes_predicates", depth: 1, fallible: false, run: |rt, image, args| xsh_163_case_bytes_predicates(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 164, name: "case_field_list_store", depth: 1, fallible: true, run: |rt, image, args| { let call_site = rt.entry_call_site(); xsh_164_case_field_list_store(rt, image, call_site, args.at(0).int(), args.at(1).text()).map(V::int) }, boundaries: &[], fallbacks: &[] },
    Native { index: 165, name: "case_bytes_patch_handover", depth: 1, fallible: true, run: |rt, image, args| { let call_site = rt.entry_call_site(); xsh_165_case_bytes_patch_handover(rt, image, call_site, args.at(0).int(), args.at(1).text()) }, boundaries: &[], fallbacks: &[] },
    Native { index: 166, name: "case_list_build", depth: 1, fallible: false, run: |rt, image, args| xsh_166_case_list_build(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 167, name: "case_list_build_shared", depth: 1, fallible: false, run: |rt, image, args| xsh_167_case_list_build_shared(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 168, name: "case_list_build_alias", depth: 1, fallible: false, run: |rt, image, args| xsh_168_case_list_build_alias(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 169, name: "path_join_case", depth: 1, fallible: false, run: |rt, image, args| xsh_169_path_join_case(rt, image, args.at(0), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 170, name: "case_path_format", depth: 2, fallible: false, run: |rt, image, args| xsh_170_case_path_format(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 171, name: "error_param_label", depth: 1, fallible: false, run: |rt, image, args| xsh_171_error_param_label(rt, image, args.at(0)), boundaries: &[], fallbacks: &[] },
    Native { index: 172, name: "error_param_message", depth: 1, fallible: false, run: |rt, image, args| xsh_172_error_param_message(rt, image, args.at(0)), boundaries: &[], fallbacks: &[] },
    Native { index: 173, name: "case_error_param", depth: 2, fallible: false, run: |rt, image, args| xsh_173_case_error_param(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 174, name: "case_print", depth: 1, fallible: false, run: |rt, image, args| xsh_174_case_print(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 175, name: "case_abort", depth: 1, fallible: false, run: |rt, image, args| xsh_175_case_abort(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 176, name: "case_defer", depth: 1, fallible: true, run: |rt, image, args| xsh_176_case_defer(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 177, name: "case_defer_loop", depth: 1, fallible: true, run: |rt, image, args| { let call_site = rt.entry_call_site(); xsh_177_case_defer_loop(rt, image, call_site, args.at(0).int(), args.at(1).text()) }, boundaries: &[], fallbacks: &[] },
    Native { index: 178, name: "defer_fallible", depth: 1, fallible: true, run: |rt, image, args| xsh_178_defer_fallible(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 179, name: "case_defer_flow", depth: 2, fallible: true, run: |rt, image, args| xsh_179_case_defer_flow(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 180, name: "case_try", depth: 2, fallible: true, run: |rt, image, args| xsh_180_case_try(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 181, name: "defer_action_fails", depth: 1, fallible: true, run: |rt, image, args| xsh_181_defer_action_fails(rt, image, args.at(0).int(), args.at(1).text()).map(|()| V::unit()), boundaries: &[], fallbacks: &[] },
    Native { index: 182, name: "case_defer_failure", depth: 2, fallible: true, run: |rt, image, args| xsh_182_case_defer_failure(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 183, name: "case_defer_block_failure", depth: 2, fallible: true, run: |rt, image, args| xsh_183_case_defer_block_failure(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 184, name: "case_defer_return", depth: 1, fallible: true, run: |rt, image, args| xsh_184_case_defer_return(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 185, name: "defer_box_copy", depth: 1, fallible: true, run: |rt, image, args| xsh_185_defer_box_copy(rt, image, args.at(0), args.at(1).int()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 186, name: "case_defer_taken", depth: 2, fallible: true, run: |rt, image, args| xsh_186_case_defer_taken(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 187, name: "case_module_unpack", depth: 1, fallible: true, run: |rt, image, args| xsh_187_case_module_unpack(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 188, name: "case_module_crypto", depth: 1, fallible: false, run: |rt, image, args| xsh_188_case_module_crypto(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 189, name: "case_module_hmac", depth: 1, fallible: true, run: |rt, image, args| xsh_189_case_module_hmac(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 190, name: "case_module_json", depth: 1, fallible: true, run: |rt, image, args| xsh_190_case_module_json(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 191, name: "case_module_hash", depth: 1, fallible: false, run: |rt, image, args| xsh_191_case_module_hash(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 192, name: "case_module_net_constants", depth: 1, fallible: false, run: |rt, image, args| xsh_192_case_module_net_constants(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 193, name: "case_module_path", depth: 1, fallible: true, run: |rt, image, args| xsh_193_case_module_path(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 194, name: "case_hybrid_module_time", depth: 1, fallible: true, run: |rt, image, args| xsh_194_case_hybrid_module_time(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 195, name: "case_hybrid_module_path_kind", depth: 1, fallible: true, run: |rt, image, args| xsh_195_case_hybrid_module_path_kind(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 196, name: "case_hybrid_module_io", depth: 1, fallible: true, run: |rt, image, args| xsh_196_case_hybrid_module_io(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 197, name: "case_hybrid_module_process", depth: 1, fallible: true, run: |rt, image, args| xsh_197_case_hybrid_module_process(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 198, name: "recursive_countdown", depth: 2, fallible: false, run: |rt, image, args| xsh_198_recursive_countdown(rt, image, args.at(0).int()).map(V::int), boundaries: &[], fallbacks: FALLBACKS_198 },
    Native { index: 199, name: "default_options", depth: 1, fallible: false, run: |rt, image, args| xsh_199_default_options(rt, image), boundaries: &[], fallbacks: &[] },
    Native { index: 200, name: "defaulted_options", depth: 2, fallible: false, run: |rt, image, args| xsh_200_defaulted_options(rt, image, args.at(0).int(), args.at(1).to_owned()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 201, name: "case_computed_default", depth: 3, fallible: false, run: |rt, image, args| xsh_201_case_computed_default(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 202, name: "defaulted_lines_row", depth: 1, fallible: false, run: |rt, image, args| xsh_202_defaulted_lines_row(rt, image), boundaries: &[], fallbacks: &[] },
    Native { index: 204, name: "case_hybrid_computed_default", depth: 1, fallible: false, run: |rt, image, args| xsh_204_case_hybrid_computed_default(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: BOUNDARIES_204, fallbacks: &[] },
    Native { index: 205, name: "case_recursive_countdown", depth: 2, fallible: false, run: |rt, image, args| xsh_205_case_recursive_countdown(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: FALLBACKS_205 },
    Native { index: 206, name: "recursive_even", depth: 2, fallible: false, run: |rt, image, args| xsh_206_recursive_even(rt, image, args.at(0).int()).map(V::bool), boundaries: &[], fallbacks: FALLBACKS_206 },
    Native { index: 207, name: "recursive_odd", depth: 2, fallible: false, run: |rt, image, args| xsh_207_recursive_odd(rt, image, args.at(0).int()).map(V::bool), boundaries: &[], fallbacks: FALLBACKS_207 },
    Native { index: 208, name: "case_recursive_mutual", depth: 2, fallible: false, run: |rt, image, args| xsh_208_case_recursive_mutual(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: FALLBACKS_208 },
    Native { index: 209, name: "case_recursive_deep", depth: 2, fallible: false, run: |rt, image, args| xsh_209_case_recursive_deep(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: FALLBACKS_209 },
    Native { index: 210, name: "case_pattern_if", depth: 1, fallible: false, run: |rt, image, args| xsh_210_case_pattern_if(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 211, name: "push_item", depth: 1, fallible: false, run: |rt, image, args| xsh_211_push_item(rt, image, args.at(0), args.at(1).int()), boundaries: &[], fallbacks: &[] },
    Native { index: 212, name: "push_word", depth: 1, fallible: false, run: |rt, image, args| xsh_212_push_word(rt, image, args.at(0), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 213, name: "extend_items", depth: 1, fallible: false, run: |rt, image, args| xsh_213_extend_items(rt, image, args.at(0), args.at(1)), boundaries: &[], fallbacks: &[] },
    Native { index: 214, name: "case_list_push", depth: 2, fallible: false, run: |rt, image, args| xsh_214_case_list_push(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 215, name: "case_list_pattern", depth: 1, fallible: false, run: |rt, image, args| xsh_215_case_list_pattern(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 216, name: "increment_map", depth: 1, fallible: false, run: |rt, image, args| xsh_216_increment_map(rt, image, args.at(0)), boundaries: &[], fallbacks: &[] },
    Native { index: 217, name: "case_map_comp", depth: 2, fallible: false, run: |rt, image, args| xsh_217_case_map_comp(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 218, name: "case_record_let", depth: 1, fallible: false, run: |rt, image, args| xsh_218_case_record_let(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 219, name: "float_weighted", depth: 1, fallible: false, run: |rt, image, args| xsh_219_float_weighted(rt, image, args.at(0).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 220, name: "weighted_name", depth: 1, fallible: false, run: |rt, image, args| xsh_220_weighted_name(rt, image, args.at(0)), boundaries: &[], fallbacks: &[] },
    Native { index: 221, name: "case_hybrid_float_record", depth: 2, fallible: false, run: |rt, image, args| xsh_221_case_hybrid_float_record(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 222, name: "float_scaled", depth: 1, fallible: false, run: |rt, image, args| xsh_222_float_scaled(rt, image, args.at(0), args.at(1)), boundaries: &[], fallbacks: &[] },
    Native { index: 223, name: "float_math", depth: 1, fallible: false, run: |rt, image, args| xsh_223_float_math(rt, image, args.at(0)), boundaries: &[], fallbacks: &[] },
    Native { index: 224, name: "float_compare", depth: 1, fallible: false, run: |rt, image, args| xsh_224_float_compare(rt, image, args.at(0), args.at(1)).map(V::bool), boundaries: &[], fallbacks: &[] },
    Native { index: 225, name: "float_pair", depth: 1, fallible: false, run: |rt, image, args| xsh_225_float_pair(rt, image, args.at(0)), boundaries: &[], fallbacks: &[] },
    Native { index: 226, name: "float_row_total", depth: 1, fallible: false, run: |rt, image, args| xsh_226_float_row_total(rt, image, args.at(0)), boundaries: &[], fallbacks: &[] },
    Native { index: 227, name: "float_round", depth: 1, fallible: true, run: |rt, image, args| xsh_227_float_round(rt, image, args.at(0)).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 228, name: "float_pack", depth: 1, fallible: true, run: |rt, image, args| xsh_228_float_pack(rt, image, args.at(0)), boundaries: &[], fallbacks: &[] },
    Native { index: 229, name: "float_unpack", depth: 1, fallible: true, run: |rt, image, args| xsh_229_float_unpack(rt, image, args.at(0)), boundaries: &[], fallbacks: &[] },
    Native { index: 230, name: "case_float", depth: 2, fallible: false, run: |rt, image, args| xsh_230_case_float(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 231, name: "case_float_round", depth: 2, fallible: false, run: |rt, image, args| xsh_231_case_float_round(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 232, name: "case_float_bytes", depth: 2, fallible: false, run: |rt, image, args| xsh_232_case_float_bytes(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 234, name: "case_hybrid_float_boundary", depth: 1, fallible: true, run: |rt, image, args| xsh_234_case_hybrid_float_boundary(rt, image, args.at(0).int(), args.at(1).text()), boundaries: BOUNDARIES_234, fallbacks: &[] },
    Native { index: 244, name: "spread_narrow", depth: 1, fallible: false, run: |rt, image, args| xsh_244_spread_narrow(rt, image, args.at(0)), boundaries: &[], fallbacks: &[] },
    Native { index: 245, name: "spread_widen", depth: 1, fallible: false, run: |rt, image, args| xsh_245_spread_widen(rt, image, args.at(0)), boundaries: &[], fallbacks: &[] },
    Native { index: 246, name: "spread_change", depth: 1, fallible: false, run: |rt, image, args| xsh_246_spread_change(rt, image, args.at(0), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 247, name: "case_spread_width_parameter", depth: 2, fallible: false, run: |rt, image, args| xsh_247_case_spread_width_parameter(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 248, name: "case_spread_hidden_override", depth: 2, fallible: false, run: |rt, image, args| xsh_248_case_spread_hidden_override(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 249, name: "case_spread_width_join", depth: 2, fallible: false, run: |rt, image, args| xsh_249_case_spread_width_join(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 250, name: "spread_fault_base", depth: 1, fallible: false, run: |rt, image, args| xsh_250_spread_fault_base(rt, image, args.at(0).int()), boundaries: &[], fallbacks: &[] },
    Native { index: 251, name: "case_spread_fault_order", depth: 2, fallible: false, run: |rt, image, args| xsh_251_case_spread_fault_order(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 255, name: "case_hybrid_hv_vcpu", depth: 1, fallible: true, run: |rt, image, args| xsh_255_case_hybrid_hv_vcpu(rt, image, args.at(0).int(), args.at(1).int(), args.at(2).int(), args.at(3).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 258, name: "probe_capture_read", depth: 1, fallible: false, run: |rt, image, args| xsh_258_probe_capture_read(rt, image, args.at(0).int()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 259, name: "probe_capture_write", depth: 1, fallible: false, run: |rt, image, args| xsh_259_probe_capture_write(rt, image, args.at(0).int()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 260, name: "probe_capture_step", depth: 1, fallible: false, run: |rt, image, args| xsh_260_probe_capture_step(rt, image, args.at(0).int()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 261, name: "probe_capture_roundtrip", depth: 2, fallible: false, run: |rt, image, args| xsh_261_probe_capture_roundtrip(rt, image, args.at(0).int()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 262, name: "probe_capture_row_read", depth: 1, fallible: false, run: |rt, image, args| xsh_262_probe_capture_row_read(rt, image, args.at(0).int()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 263, name: "probe_capture_row_store", depth: 1, fallible: false, run: |rt, image, args| xsh_263_probe_capture_row_store(rt, image, args.at(0).int()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 264, name: "probe_capture_items_add", depth: 1, fallible: false, run: |rt, image, args| xsh_264_probe_capture_items_add(rt, image, args.at(0).int()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 265, name: "probe_capture_items_sum", depth: 1, fallible: false, run: |rt, image, args| xsh_265_probe_capture_items_sum(rt, image, args.at(0).int()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 268, name: "handle_root_identity", depth: 1, fallible: false, run: |rt, image, args| xsh_268_handle_root_identity(rt, image, args.at(0)), boundaries: &[], fallbacks: &[] },
    Native { index: 272, name: "case_hybrid_handle_boundary", depth: 2, fallible: true, run: |rt, image, args| xsh_272_case_hybrid_handle_boundary(rt, image, args.at(0), args.at(1).int(), args.at(2).text()), boundaries: BOUNDARIES_272, fallbacks: &[] },
    Native { index: 273, name: "case_hybrid_handle_optional", depth: 1, fallible: true, run: |rt, image, args| xsh_273_case_hybrid_handle_optional(rt, image, args.at(0), args.at(1).int(), args.at(2).text()), boundaries: BOUNDARIES_273, fallbacks: &[] },
    Native { index: 275, name: "plain_escape_leaf", depth: 1, fallible: true, run: |rt, image, args| xsh_275_plain_escape_leaf(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 276, name: "plain_escape_mid", depth: 2, fallible: false, run: |rt, image, args| xsh_276_plain_escape_mid(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 277, name: "case_plain_escape", depth: 3, fallible: false, run: |rt, image, args| xsh_277_case_plain_escape(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 278, name: "plain_escape_holder", depth: 3, fallible: true, run: |rt, image, args| xsh_278_plain_escape_holder(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 279, name: "case_plain_escape_result", depth: 4, fallible: true, run: |rt, image, args| xsh_279_case_plain_escape_result(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 280, name: "case_plain_escape_cleanup", depth: 3, fallible: true, run: |rt, image, args| xsh_280_case_plain_escape_cleanup(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 281, name: "case_plain_escape_try", depth: 3, fallible: true, run: |rt, image, args| xsh_281_case_plain_escape_try(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 282, name: "case_plain_escape_caught", depth: 3, fallible: false, run: |rt, image, args| xsh_282_case_plain_escape_caught(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 283, name: "case_plain_escape_try_question", depth: 3, fallible: true, run: |rt, image, args| xsh_283_case_plain_escape_try_question(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 284, name: "case_plain_escape_fallback", depth: 4, fallible: false, run: |rt, image, args| xsh_284_case_plain_escape_fallback(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 285, name: "plain_escape_step", depth: 1, fallible: true, run: |rt, image, args| xsh_285_plain_escape_step(rt, image, args.at(0).int(), args.at(1).text()).map(|()| V::unit()), boundaries: &[], fallbacks: &[] },
    Native { index: 286, name: "case_plain_escape_statement", depth: 2, fallible: false, run: |rt, image, args| xsh_286_case_plain_escape_statement(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 288, name: "operand_record", depth: 1, fallible: false, run: |rt, image, args| xsh_288_operand_record(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 289, name: "operand_text", depth: 1, fallible: false, run: |rt, image, args| xsh_289_operand_text(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 290, name: "operand_list", depth: 1, fallible: false, run: |rt, image, args| xsh_290_operand_list(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 291, name: "case_operand_call", depth: 2, fallible: false, run: |rt, image, args| xsh_291_case_operand_call(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 292, name: "case_operand_method", depth: 2, fallible: false, run: |rt, image, args| xsh_292_case_operand_method(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 293, name: "temporary_list_result", depth: 1, fallible: true, run: |rt, image, args| xsh_293_temporary_list_result(rt, image, args.at(0).int()), boundaries: &[], fallbacks: &[] },
    Native { index: 294, name: "case_index_temporary", depth: 2, fallible: false, run: |rt, image, args| xsh_294_case_index_temporary(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 295, name: "case_index_temporary_fault", depth: 1, fallible: false, run: |rt, image, args| xsh_295_case_index_temporary_fault(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 296, name: "case_index_temporary_result_fault", depth: 2, fallible: false, run: |rt, image, args| xsh_296_case_index_temporary_result_fault(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 297, name: "case_set_ops", depth: 1, fallible: false, run: |rt, image, args| xsh_297_case_set_ops(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 298, name: "case_set_binary", depth: 1, fallible: false, run: |rt, image, args| xsh_298_case_set_binary(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 300, name: "case_hybrid_set", depth: 1, fallible: false, run: |rt, image, args| xsh_300_case_hybrid_set(rt, image, args.at(0).int(), args.at(1).text()), boundaries: BOUNDARIES_300, fallbacks: &[] },
    Native { index: 301, name: "case_alternation_match", depth: 1, fallible: false, run: |rt, image, args| xsh_301_case_alternation_match(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 302, name: "outcome_fetch", depth: 1, fallible: true, run: |rt, image, args| xsh_302_outcome_fetch(rt, image, args.at(0).int()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 303, name: "outcome_relay", depth: 2, fallible: true, run: |rt, image, args| xsh_303_outcome_relay(rt, image, args.at(0).int()).map(V::int), boundaries: &[], fallbacks: &[] },
    Native { index: 304, name: "case_enum_error", depth: 3, fallible: true, run: |rt, image, args| xsh_304_case_enum_error(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[], fallbacks: &[] },
];
