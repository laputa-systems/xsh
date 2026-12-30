use xsh::native_lex::{
    At, Boundary, BoundaryReturn, CallSite, Exit, Flow, Native, R, Requirement, Runtime, RuntimeOp, Shape, V, byte_at, count_chars, error_value, failure, find,
    ord, parse_int, present, raise, raise_value, same, text_in, unwrap,
};

const BOUNDARIES_123: &[Boundary] = &[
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
    shape12: Shape<6>,
    shape13: Shape<3>,
    shape14: Shape<3>,
    shape15: Shape<3>,
    shape16: Shape<2>,
    shape17: Shape<4>,
    shape18: Shape<406>,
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
        let shape12 = rt.shape(["choice", "count", "flags", "items", "label", "note"]);
        let shape13 = rt.shape(["leaf", "name", "scores"]);
        let shape14 = rt.shape(["count", "items", "labels"]);
        let shape15 = rt.shape(["codes", "flags", "rows"]);
        let shape16 = rt.shape(["items", "label"]);
        let shape17 = rt.shape(["count", "empty", "flags", "text"]);
        let shape18 = rt.shape(["AF_INET", "AF_INET6", "AF_NETLINK", "AF_PACKET", "AF_UNIX", "AF_UNSPEC", "ARPHRD_ETHER", "ARPHRD_LOOPBACK", "ARPREQ_SIZE", "ATF_COM", "ATF_PERM", "ATF_PUBL", "CTRL_ATTR_FAMILY_ID", "CTRL_ATTR_FAMILY_NAME", "CTRL_ATTR_HDRSIZE", "CTRL_ATTR_MAXATTR", "CTRL_ATTR_MCAST_GROUPS", "CTRL_ATTR_VERSION", "CTRL_CMD_GETFAMILY", "DRM_IOCTL_DROP_MASTER", "DRM_IOCTL_SET_MASTER", "ETHTOOL_GCOALESCE", "ETHTOOL_GDRVINFO", "ETHTOOL_GLINK", "ETHTOOL_GLINKSETTINGS", "ETHTOOL_GMSGLVL", "ETHTOOL_GPAUSEPARAM", "ETHTOOL_GPERMADDR", "ETHTOOL_GRINGPARAM", "ETHTOOL_GSET", "ETHTOOL_GSSET_INFO", "ETHTOOL_GSTATS", "ETHTOOL_GSTRINGS", "ETHTOOL_GWOL", "ETHTOOL_SSET", "ETH_P_ALL", "ETH_P_ARP", "ETH_P_IP", "EVIOCREVOKE", "GENL_ID_CTRL", "ICMPV6_FILTER", "ICMP_FILTER", "IFA_ADDRESS", "IFA_BROADCAST", "IFA_CACHEINFO", "IFA_FLAGS", "IFA_LABEL", "IFA_LOCAL", "IFF_ALLMULTI", "IFF_BROADCAST", "IFF_DEBUG", "IFF_DORMANT", "IFF_LOOPBACK", "IFF_LOWER_UP", "IFF_MASTER", "IFF_MULTICAST", "IFF_NOARP", "IFF_NOTRAILERS", "IFF_POINTOPOINT", "IFF_PROMISC", "IFF_RUNNING", "IFF_SLAVE", "IFF_UP", "IFNAMSIZ", "IFREQ_SIZE", "INET_DIAG_CONG", "INET_DIAG_INFO", "INET_DIAG_PROTOCOL", "INET_DIAG_SHUTDOWN", "INET_DIAG_SKMEMINFO", "INET_DIAG_TCLASS", "INET_DIAG_TOS", "IPPROTO_ICMP", "IPPROTO_ICMPV6", "IPPROTO_IP", "IPPROTO_IPV6", "IPPROTO_RAW", "IPPROTO_TCP", "IPPROTO_UDP", "IPV6_CHECKSUM", "IPV6_DONTFRAG", "IPV6_HOPLIMIT", "IPV6_JOIN_GROUP", "IPV6_LEAVE_GROUP", "IPV6_MTU", "IPV6_MTU_DISCOVER", "IPV6_MULTICAST_HOPS", "IPV6_MULTICAST_IF", "IPV6_MULTICAST_LOOP", "IPV6_PKTINFO", "IPV6_PMTUDISC_DO", "IPV6_PMTUDISC_DONT", "IPV6_PMTUDISC_PROBE", "IPV6_RECVERR", "IPV6_RECVHOPLIMIT", "IPV6_RECVPKTINFO", "IPV6_RECVTCLASS", "IPV6_TCLASS", "IPV6_UNICAST_HOPS", "IPV6_V6ONLY", "IP_ADD_MEMBERSHIP", "IP_BIND_ADDRESS_NO_PORT", "IP_DROP_MEMBERSHIP", "IP_FREEBIND", "IP_HDRINCL", "IP_MTU", "IP_MTU_DISCOVER", "IP_MULTICAST_IF", "IP_MULTICAST_LOOP", "IP_MULTICAST_TTL", "IP_OPTIONS", "IP_PKTINFO", "IP_PMTUDISC_DO", "IP_PMTUDISC_DONT", "IP_PMTUDISC_PROBE", "IP_PMTUDISC_WANT", "IP_RECVERR", "IP_RECVORIGDSTADDR", "IP_RECVTOS", "IP_RECVTTL", "IP_TOS", "IP_TRANSPARENT", "IP_TTL", "KDGETMODE", "KDGKBMODE", "KDSETMODE", "KDSKBMODE", "KVM_CHECK_EXTENSION", "KVM_CREATE_IRQCHIP", "KVM_CREATE_PIT2", "KVM_CREATE_VCPU", "KVM_CREATE_VM", "KVM_GET_API_VERSION", "KVM_GET_CLOCK", "KVM_GET_CPUID2", "KVM_GET_DEBUGREGS", "KVM_GET_FPU", "KVM_GET_IRQCHIP", "KVM_GET_LAPIC", "KVM_GET_MP_STATE", "KVM_GET_MSRS", "KVM_GET_MSR_INDEX_LIST", "KVM_GET_PIT2", "KVM_GET_REGS", "KVM_GET_SREGS", "KVM_GET_SUPPORTED_CPUID", "KVM_GET_TSC_KHZ", "KVM_GET_VCPU_EVENTS", "KVM_GET_VCPU_MMAP_SIZE", "KVM_GET_XCRS", "KVM_GET_XSAVE", "KVM_IOEVENTFD", "KVM_IRQFD", "KVM_IRQ_LINE", "KVM_KVMCLOCK_CTRL", "KVM_NMI", "KVM_SET_CLOCK", "KVM_SET_CPUID2", "KVM_SET_DEBUGREGS", "KVM_SET_FPU", "KVM_SET_GSI_ROUTING", "KVM_SET_IDENTITY_MAP_ADDR", "KVM_SET_IRQCHIP", "KVM_SET_LAPIC", "KVM_SET_MP_STATE", "KVM_SET_MSRS", "KVM_SET_PIT2", "KVM_SET_REGS", "KVM_SET_SREGS", "KVM_SET_TSC_KHZ", "KVM_SET_TSS_ADDR", "KVM_SET_VCPU_EVENTS", "KVM_SET_XCRS", "KVM_SET_XSAVE", "KVM_SIGNAL_MSI", "MSG_CTRUNC", "MSG_DONTROUTE", "MSG_DONTWAIT", "MSG_EOR", "MSG_ERRQUEUE", "MSG_NOSIGNAL", "MSG_OOB", "MSG_PEEK", "MSG_TRUNC", "MSG_WAITALL", "NETLINK_AUDIT", "NETLINK_CONNECTOR", "NETLINK_FIB_LOOKUP", "NETLINK_FIREWALL", "NETLINK_GENERIC", "NETLINK_KOBJECT_UEVENT", "NETLINK_NETFILTER", "NETLINK_ROUTE", "NETLINK_SELINUX", "NETLINK_SOCK_DIAG", "NETLINK_USERSOCK", "NETLINK_XFRM", "NLMSG_DONE", "NLMSG_ERROR", "NLMSG_NOOP", "NLMSG_OVERRUN", "NLM_F_ACK", "NLM_F_APPEND", "NLM_F_ATOMIC", "NLM_F_CREATE", "NLM_F_DUMP", "NLM_F_DUMP_FILTERED", "NLM_F_DUMP_INTR", "NLM_F_ECHO", "NLM_F_EXCL", "NLM_F_MATCH", "NLM_F_MULTI", "NLM_F_REPLACE", "NLM_F_REQUEST", "NLM_F_ROOT", "PACKET_BROADCAST", "PACKET_HOST", "PACKET_MULTICAST", "PACKET_OTHERHOST", "PACKET_OUTGOING", "RTA_DST", "RTA_GATEWAY", "RTA_OIF", "RTA_PREFSRC", "RTA_PRIORITY", "RTA_TABLE", "RTMGRP_IPV4_IFADDR", "RTMGRP_IPV4_ROUTE", "RTMGRP_IPV6_IFADDR", "RTMGRP_IPV6_ROUTE", "RTMGRP_LINK", "RTM_DELADDR", "RTM_DELLINK", "RTM_DELNEIGH", "RTM_DELROUTE", "RTM_DELRULE", "RTM_GETADDR", "RTM_GETLINK", "RTM_GETNEIGH", "RTM_GETROUTE", "RTM_GETRULE", "RTM_NEWADDR", "RTM_NEWLINK", "RTM_NEWNEIGH", "RTM_NEWROUTE", "RTM_NEWRULE", "RTN_BROADCAST", "RTN_LOCAL", "RTN_UNICAST", "RTPROT_BOOT", "RTPROT_DHCP", "RTPROT_KERNEL", "RTPROT_STATIC", "RTPROT_UNSPEC", "RT_SCOPE_HOST", "RT_SCOPE_LINK", "RT_SCOPE_NOWHERE", "RT_SCOPE_SITE", "RT_SCOPE_UNIVERSE", "RT_TABLE_MAIN", "SCM_CREDENTIALS", "SCM_RIGHTS", "SHUT_RD", "SHUT_RDWR", "SHUT_WR", "SIOCDARP", "SIOCETHTOOL", "SIOCGARP", "SIOCGIFADDR", "SIOCGIFBRDADDR", "SIOCGIFDSTADDR", "SIOCGIFFLAGS", "SIOCGIFHWADDR", "SIOCGIFINDEX", "SIOCGIFMAP", "SIOCGIFMETRIC", "SIOCGIFMTU", "SIOCGIFNAME", "SIOCGIFNETMASK", "SIOCGIFTXQLEN", "SIOCGIWNAME", "SIOCGMIIPHY", "SIOCGMIIREG", "SIOCINQ", "SIOCOUTQ", "SIOCSARP", "SIOCSIFADDR", "SIOCSIFBRDADDR", "SIOCSIFDSTADDR", "SIOCSIFFLAGS", "SIOCSIFHWADDR", "SIOCSIFMETRIC", "SIOCSIFMTU", "SIOCSIFNAME", "SIOCSIFNETMASK", "SIOCSIFTXQLEN", "SNDRV_CTL_IOCTL_CARD_INFO", "SNDRV_CTL_IOCTL_ELEM_ADD", "SNDRV_CTL_IOCTL_ELEM_INFO", "SNDRV_CTL_IOCTL_ELEM_READ", "SNDRV_CTL_IOCTL_ELEM_REMOVE", "SNDRV_CTL_IOCTL_ELEM_WRITE", "SNDRV_CTL_IOCTL_PCM_PREFER_SUBDEVICE", "SNDRV_CTL_IOCTL_SUBSCRIBE_EVENTS", "SNDRV_CTL_IOCTL_TLV_READ", "SNDRV_CTL_IOCTL_TLV_WRITE", "SNDRV_PCM_IOCTL_DELAY", "SNDRV_PCM_IOCTL_DRAIN", "SNDRV_PCM_IOCTL_DROP", "SNDRV_PCM_IOCTL_HW_PARAMS", "SNDRV_PCM_IOCTL_HW_REFINE", "SNDRV_PCM_IOCTL_PREPARE", "SNDRV_PCM_IOCTL_START", "SNDRV_PCM_IOCTL_STATUS", "SNDRV_PCM_IOCTL_SW_PARAMS", "SOCK_CLOEXEC", "SOCK_DESTROY", "SOCK_DGRAM", "SOCK_DIAG_BY_FAMILY", "SOCK_NONBLOCK", "SOCK_RAW", "SOCK_SEQPACKET", "SOCK_STREAM", "SOL_ICMPV6", "SOL_IP", "SOL_IPV6", "SOL_NETLINK", "SOL_PACKET", "SOL_RAW", "SOL_SOCKET", "SOL_TCP", "SOL_UDP", "SO_ACCEPTCONN", "SO_ATTACH_FILTER", "SO_BINDTODEVICE", "SO_BINDTOIFINDEX", "SO_BROADCAST", "SO_BUSY_POLL", "SO_DEBUG", "SO_DETACH_FILTER", "SO_DOMAIN", "SO_DONTROUTE", "SO_EE_ORIGIN_ICMP", "SO_EE_ORIGIN_ICMP6", "SO_EE_ORIGIN_LOCAL", "SO_EE_ORIGIN_NONE", "SO_ERROR", "SO_KEEPALIVE", "SO_LINGER", "SO_MARK", "SO_MEMINFO", "SO_OOBINLINE", "SO_PASSCRED", "SO_PEERCRED", "SO_PRIORITY", "SO_PROTOCOL", "SO_RCVBUF", "SO_RCVBUFFORCE", "SO_RCVLOWAT", "SO_RCVTIMEO", "SO_REUSEADDR", "SO_REUSEPORT", "SO_RXQ_OVFL", "SO_SNDBUF", "SO_SNDBUFFORCE", "SO_SNDLOWAT", "SO_SNDTIMEO", "SO_TIMESTAMP", "SO_TIMESTAMPNS", "SO_TYPE", "TCP_CLOSE", "TCP_CLOSE_WAIT", "TCP_CLOSING", "TCP_CONGESTION", "TCP_CORK", "TCP_DEFER_ACCEPT", "TCP_ESTABLISHED", "TCP_FASTOPEN", "TCP_FIN_WAIT1", "TCP_FIN_WAIT2", "TCP_INFO", "TCP_KEEPCNT", "TCP_KEEPIDLE", "TCP_KEEPINTVL", "TCP_LAST_ACK", "TCP_LINGER2", "TCP_LISTEN", "TCP_MAXSEG", "TCP_NODELAY", "TCP_NOTSENT_LOWAT", "TCP_QUICKACK", "TCP_SYNCNT", "TCP_SYN_RECV", "TCP_SYN_SENT", "TCP_TIME_WAIT", "TCP_USER_TIMEOUT", "TCP_WINDOW_CLAMP", "TUNSETIFF", "TUNSETOFFLOAD", "TUNSETVNETHDRSZ", "VT_ACTIVATE", "VT_GETMODE", "VT_GETSTATE", "VT_RELDISP", "VT_SETMODE", "VT_WAITACTIVE"]);
        let mut constants = Vec::with_capacity(168);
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
        constants.push(shape12.record([rt.prepared(139, 4649)?, V::int(3_i64), V::empty_map(), V::empty_list(), V::str("f"), V::null()]));
        constants.push(V::empty_map());
        constants.push(V::null());
        constants.push(rt.prepared(139, 4658)?);
        constants.push(V::int(1_i64));
        constants.push(rt.prepared(139, 4649)?);
        constants.push(V::str("f"));
        constants.push(rt.prepared(140, 4710)?);
        constants.push(rt.prepared(140, 4721)?);
        constants.push(V::str("z"));
        constants.push(rt.prepared(140, 4729)?);
        constants.push(rt.prepared(142, 4807)?);
        constants.push(rt.prepared(142, 4813)?);
        constants.push(rt.prepared(142, 4818)?);
        constants.push(rt.prepared(142, 4826)?);
        constants.push(rt.prepared(145, 4896)?);
        constants.push(rt.prepared(145, 4910)?);
        constants.push(V::str("!"));
        constants.push(V::list(vec![V::empty_map(), V::empty_map()]));
        constants.push(rt.prepared(149, 5103)?);
        constants.push(rt.prepared(149, 5105)?);
        constants.push(rt.prepared(150, 5134)?);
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
        let mut checks = Vec::with_capacity(3);
        checks.push(rt.requirement(40, 831)?);
        checks.push(rt.requirement(41, 852)?);
        checks.push(rt.requirement(62, 1336)?);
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
while (s5 < s3.borrow().list_count()) { rt.poll_while(call_site, At(0, 970, 1031))?; { let item = V::int(s5); rt.list_push(&mut s4, item); }
s5 = { let value = (1_i64); rt.add(s5, value, At(0, 1018, 1029))? };
 }
if (s0 == (1_i64)) { { let key = rt.add(s5, (1_i64), At(0, 1052, 1062))?; let value = V::int(rt.add((9223372036854775807_i64), s5, At(0, 1066, 1094))?); rt.list_store(&mut s4, key, value, At(0, 1046, 1094))?; }
 }
if (s0 == (2_i64)) { { let key = rt.add((9223372036854775807_i64), s5, At(0, 1117, 1145))?; let value = V::int(rt.list_int_at(s4.borrow(), rt.add(s5, (1_i64), At(0, 1155, 1165))?, At(0, 1149, 1166))?); rt.list_store(&mut s4, key, value, At(0, 1111, 1166))?; }
 }
if (s0 == (3_i64)) { s5 = rt.sub(rt.list_int_at(s4.borrow(), rt.add(s5, (1_i64), At(0, 1198, 1208))?, At(0, 1192, 1209))?, rt.list_int_at(s4.borrow(), rt.add(s5, (2_i64), At(0, 1218, 1228))?, At(0, 1212, 1229))?, At(0, 1192, 1229))?;
 }
let mut s6 = s4.clone();
{ let key = (0_i64); let value = V::int((100_i64)); rt.list_store(&mut s4, key, value, At(0, 1255, 1270))?; }
{ let item = V::int((200_i64)); rt.list_push(&mut s4, item); }
let mut s7 = V::empty_map();
{ let key = (1_i64); let value = V::int((1_i64)); rt.int_map_store(&mut s7, key, value); }
let mut s8 = s7.clone();
{ let key = (1_i64); let value = V::int((2_i64)); rt.int_map_store(&mut s7, key, value); }
{ let key = (2_i64); let value = V::int((3_i64)); rt.int_map_store(&mut s7, key, value); }
let mut s9 = (0_i64);
{ let list = s4.clone(); let mut position = 0; while let Some(value) = list.borrow().get_int(position) { rt.poll(At(0, 1406, 1458))?; position += 1; let mut s10 = value; { let key = (1_i64); let value = V::int(s10); rt.list_store(&mut s4, key, value, At(0, 1426, 1442))?; }
s9 = { let value = s10; rt.add(s9, value, At(0, 1443, 1456))? };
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
let mut s3 = { let result = { let a0 = s0; rt.enter_call(1); let result = xsh_1_checked(rt, image, a0); result.map_err(|exit| rt.left(exit, 1, At(0, 1806, 1816))) }.map(V::int); rt.settle(result)? };
let mut s4 = match { let a0 = len1; rt.enter_call(1); let result = xsh_1_checked(rt, image, a0); result.map_err(|exit| rt.left(exit, 1, At(0, 1831, 1855))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 1831, 1856))) };
if (s0 == (7_i64)) { return unwrap(s3).map(|value| value.borrow().int());
 }
return Ok::<i64, Exit>(s4);
}

fn xsh_3_case_result_items(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(3);
let len1 = (s1.len() as i64);
let mut s3 = V::empty_list();
{ let item = { let result = { let a0 = s0; rt.enter_call(1); let result = xsh_1_checked(rt, image, a0); result.map_err(|exit| rt.left(exit, 1, At(0, 1986, 1996))) }.map(V::int); rt.settle(result)? }; rt.list_push(&mut s3, item); }
{ let item = { let result = { let a0 = len1; rt.enter_call(1); let result = xsh_1_checked(rt, image, a0); result.map_err(|exit| rt.left(exit, 1, At(0, 2010, 2034))) }.map(V::int); rt.settle(result)? }; rt.list_push(&mut s3, item); }
return Ok::<i64, Exit>(rt.add(s3.borrow().list_count(), match unwrap(rt.list_at(s3.borrow(), (0_i64), At(0, 2056, 2064))?.to_owned()).map(|value| value.borrow().int()) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; (40_i64) } }, At(0, 2041, 2071))?);
}

fn xsh_4_case_result_choice(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(4);
let mut s3 = (if (s1 == "") { { { let result = { let a0 = s0; rt.enter_call(1); let result = xsh_1_checked(rt, image, a0); result.map_err(|exit| rt.left(exit, 1, At(0, 2167, 2177))) }.map(V::int); rt.settle(result)? } } } else { { { let result = { let a0 = (3_i64); rt.enter_call(1); let result = xsh_1_checked(rt, image, a0); result.map_err(|exit| rt.left(exit, 1, At(0, 2187, 2197))) }.map(V::int); rt.settle(result)? } } });
return Ok::<i64, Exit>(rt.add(match unwrap(s3).map(|value| value.borrow().int()) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; (100_i64) } }, (1_i64), At(0, 2205, 2224))?);
}

fn xsh_5_case_result_record(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(5);
let len1 = (s1.len() as i64);
return Ok({ let f0 = { let result = { let a0 = s0; rt.enter_call(1); let result = xsh_1_checked(rt, image, a0); result.map_err(|exit| rt.left(exit, 1, At(0, 2292, 2302))) }.map(V::int); rt.settle(result)? }; let f1 = V::int(len1); image.shape1.record([f0, f1]) });
}

fn xsh_6_case_unsigned_let(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(6);
let len1 = (s1.len() as i64);
let mut s3 = { let value = rt.sub(s0, (2_i64), At(0, 2402, 2407))?; rt.unsigned(value, "value", "UInt", At(0, 2385, 2408))? };
return Ok(rt.add(s3, len1, At(0, 2410, 2432))?);
}

fn xsh_7_case_unsigned_assign(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(7);
let len1 = (s1.len() as i64);
let mut s3 = { let value = len1; rt.unsigned(value, "value", "UInt", At(0, 2492, 2525))? };
s3 = { let value = s0; rt.unsigned(value, "assignment", "UInt", At(0, 2527, 2536))? };
s3 = { let value = { let value = (1_i64); rt.sub(s3, value, At(0, 2538, 2548))? }; rt.unsigned(value, "assignment", "UInt", At(0, 2538, 2548))? };
return Ok(s3);
}

fn xsh_8_case_parts(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(8);
return Ok(rt.add((rt.split(s1, "")).borrow().list_count(), rt.mul((rt.split(s1, ",")).borrow().list_count(), s0, At(0, 2627, 2652))?, At(0, 2604, 2652))?);
}

fn xsh_9_case_call_order(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(9);
let len1 = (s1.len() as i64);
return Ok::<i64, Exit>({ let left = match { let a0 = s0; rt.enter_call(1); let result = xsh_1_checked(rt, image, a0); result.map_err(|exit| rt.left(exit, 1, At(0, 2804, 2814))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 2804, 2815))) }; let right = match { let a0 = rt.sub(len1, (1_i64), At(0, 2826, 2845))?; rt.enter_call(1); let result = xsh_1_checked(rt, image, a0); result.map_err(|exit| rt.left(exit, 1, At(0, 2818, 2846))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 2818, 2847))) }; rt.add(left, right, At(0, 2804, 2847))? });
}

fn xsh_10_case_written_list(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(10);
let len1 = (s1.len() as i64);
let mut s3 = V::list(vec![V::int(s0), V::int((2_i64))]);
{ let list = s3.clone(); let mut position = 0; while let Some(value) = list.borrow().get_int(position) { rt.poll(At(0, 3002, 3085))?; position += 1; let mut s4 = value; { let item = V::int(rt.add(s4, len1, At(0, 3039, 3062))?); rt.list_push(&mut s3, item); }
{ let key = (0_i64); let value = V::int((9_i64)); rt.list_store(&mut s3, key, value, At(0, 3068, 3082))?; }
 } }
return Ok(s3);
}

fn xsh_11_case_kept_items(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(11);
let mut s3 = V::list(vec![rt.split(s1, ","), V::list(vec![V::str(s1)])]);
return Ok({ let mut items = Vec::new(); { let list = s3.borrow(); let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(0, 3201, 3216))?; position += 1; let mut s4 = value; { let list = s4; let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(0, 3217, 3232))?; position += 1; let mut s5 = value; if ((s5.text().len() as i64) != s0) { let item = s5.to_owned(); items.push(item); } } } } } V::list(items) });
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
return Ok(match find(s1, "b") { None => { s0 }, Some(value) => { let s3 = value; { rt.mul({ let s4 = s3; s4 }, (2_i64), At(0, 3492, 3505))? } } });
}

fn xsh_14_case_edges(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(14);
let mut s3 = (if s1.starts_with("a") { { (1_i64) } } else { { (0_i64) } });
let mut s4 = (if s1.ends_with("b") { { (2_i64) } } else { { (0_i64) } });
return Ok(rt.add(rt.add(s3, s4, At(0, 3763, 3775))?, s0, At(0, 3763, 3779))?);
}

fn xsh_15_propagated(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(15);
return Ok::<i64, Exit>({ let left = match { let a0 = s0; rt.enter_call(1); let result = xsh_1_checked(rt, image, a0); result.map_err(|exit| rt.left(exit, 1, At(0, 3919, 3929))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3919, 3930))) }; let right = (1_i64); rt.add(left, right, At(0, 3919, 3934))? });
}

fn xsh_16_returned(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(16);
return { let a0 = rt.sub(s0, (1_i64), At(0, 3989, 3994))?; rt.enter_call(15); let result = xsh_15_propagated(rt, image, a0); result.map_err(|exit| rt.left(exit, 15, At(0, 3978, 3995))) };
}

fn xsh_17_held(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(17);
let mut s2 = { let result = { let a0 = s0; rt.enter_call(15); let result = xsh_15_propagated(rt, image, a0); result.map_err(|exit| rt.left(exit, 15, At(0, 4049, 4062))) }.map(V::int); rt.settle(result)? };
return unwrap(s2).map(|value| value.borrow().int());
}

fn xsh_18_stated(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<(), Exit> {
let _profile_frame = rt.profile_frame(18);
if (match { let a0 = s0; rt.enter_call(16); let result = xsh_16_returned(rt, image, a0); result.map_err(|exit| rt.left(exit, 16, At(0, 4128, 4139))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4128, 4140))) } < (0_i64)) { return Err::<(), Exit>(failure("negative"));
 }
return Ok(());
}

fn xsh_19_case_path_returned(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(19);
let len1 = (s1.len() as i64);
return Ok::<i64, Exit>({ let left = match { let a0 = s0; rt.enter_call(16); let result = xsh_16_returned(rt, image, a0); result.map_err(|exit| rt.left(exit, 16, At(0, 4213, 4224))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4213, 4225))) }; let right = match { let a0 = len1; rt.enter_call(16); let result = xsh_16_returned(rt, image, a0); result.map_err(|exit| rt.left(exit, 16, At(0, 4228, 4253))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4228, 4254))) }; rt.add(left, right, At(0, 4213, 4254))? });
}

fn xsh_20_case_path_kept(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(20);
let len1 = (s1.len() as i64);
return Ok::<i64, Exit>({ let left = match { let a0 = s0; rt.enter_call(17); let result = xsh_17_held(rt, image, a0); result.map_err(|exit| rt.left(exit, 17, At(0, 4320, 4327))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4320, 4328))) }; let right = match { let a0 = len1; rt.enter_call(17); let result = xsh_17_held(rt, image, a0); result.map_err(|exit| rt.left(exit, 17, At(0, 4331, 4352))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4331, 4353))) }; rt.add(left, right, At(0, 4320, 4353))? });
}

fn xsh_21_case_path_stated(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(21);
let len1 = (s1.len() as i64);
match { let a0 = s0; rt.enter_call(18); let result = xsh_18_stated(rt, image, a0); result.map_err(|exit| rt.left(exit, 18, At(0, 4426, 4435))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4426, 4436))) };
match { let a0 = len1; rt.enter_call(18); let result = xsh_18_stated(rt, image, a0); result.map_err(|exit| rt.left(exit, 18, At(0, 4438, 4461))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4438, 4462))) };
return Ok::<i64, Exit>(s0);
}

fn xsh_22_case_path_handled(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(22);
let len1 = (s1.len() as i64);
return Ok::<i64, Exit>({ let left = match { let a0 = s0; rt.enter_call(16); let result = xsh_16_returned(rt, image, a0); result.map_err(|exit| rt.left(exit, 16, At(0, 4621, 4632))) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; match { let a0 = s0; rt.enter_call(1); let result = xsh_1_checked(rt, image, a0); result.map_err(|exit| rt.left(exit, 1, At(0, 4636, 4646))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4636, 4647))) } } }; let right = len1; rt.add(left, right, At(0, 4620, 4666))? });
}

fn xsh_23_case_path_unpropagated(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(23);
if (s1 == "") { return { let a0 = s0; rt.enter_call(1); let result = xsh_1_checked(rt, image, a0); result.map_err(|exit| rt.left(exit, 1, At(0, 4744, 4754))) };
 }
return { let a0 = s0; rt.enter_call(16); let result = xsh_16_returned(rt, image, a0); result.map_err(|exit| rt.left(exit, 16, At(0, 4773, 4784))) };
}

fn xsh_24_case_spin(rt: &mut Runtime<'_>, image: &Image, call_site: CallSite, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(24);
let mut s3 = (0_i64);
while ((s1 == "spin") || ((s3 < s0) && (s3 < (3_i64)))) { rt.poll_while(call_site, At(0, 4848, 4945))?; s3 = (if (s3 < (1000_i64)) { { rt.add(s3, (1_i64), At(0, 4922, 4930))? } } else { { (0_i64) } });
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
{ let value = { let value = s1; let old = image.shape2.field(s4.borrow(), 4, At(0, 5371, 5388))?.int(); V::int(rt.add(old, value, At(0, 5371, 5388))?) }; image.shape2.store(&mut s4, 4, value, At(0, 5371, 5388))?; }
{ let value = { let value = V::str(s2); V::concat(&[image.shape2.field(s4.borrow(), 0, At(0, 5390, 5407))?.text(), value.text()]) }; image.shape2.store(&mut s4, 0, value, At(0, 5390, 5407))?; }
{ let item = V::int(s1); image.shape2.push(&mut s4, 2, item, At(0, 5409, 5427))?; }
{ let value = V::str(s2); image.shape2.store(&mut s4, 1, value, At(0, 5429, 5445))?; }
return Ok(s4);
}

fn xsh_27_size_name(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(27);
return Ok({ let subject = s0.to_owned(); if subject.borrow().is("Empty") { { image.constants[7].clone() } } else if subject.borrow().is("Short") { { image.constants[8].clone() } } else if subject.borrow().is("Long") { { image.constants[9].clone() } } else { unreachable!("a match that names every variant") } });
}

fn xsh_28_case_variants(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(28);
let mut s3 = { let a0 = s1; let a1 = (3_i64); let a2 = image.constants[5].borrow(); rt.enter_call(25); let result = xsh_25_size_of(rt, image, a0, a1, a2); result }?;
let mut s6 = { let a0 = s1; let a1 = (3_i64); let a2 = image.constants[10].borrow(); rt.enter_call(25); let result = xsh_25_size_of(rt, image, a0, a1, a2); result }?;
let mut s7 = (if same(s3.borrow(), s6.borrow()) { { image.constants[11].clone() } } else { { image.constants[12].clone() } });
let mut s8 = (if (s0 > (1_i64)) { { image.constants[13].clone() } } else { { image.constants[14].clone() } });
if (!same(s3.borrow(), s8.borrow()) && !s3.borrow().is("Short")) { return Ok(V::concat(&[({ let a0 = s3.borrow(); rt.enter_call(27); let result = xsh_27_size_name(rt, image, a0); result }?).borrow().text(), "!", s7.text()]));
 }
return Ok(V::concat(&[({ let a0 = s3.borrow(); rt.enter_call(27); let result = xsh_27_size_name(rt, image, a0); result }?).borrow().text(), s7.text(), ({ let a0 = { let a0 = s1; let a1 = s0; let a2 = image.constants[5].borrow(); rt.enter_call(25); let result = xsh_25_size_of(rt, image, a0, a1, a2); result }?; rt.enter_call(27); let result = xsh_27_size_name(rt, image, a0.borrow()); result }?).borrow().text()]));
}

fn xsh_29_case_record_stores(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(29);
let mut s3 = { let f0 = image.constants[15].clone(); let f1 = V::int((1_i64)); let f2 = V::str(s1); let f3 = V::empty_list(); let f4 = V::null(); image.shape2.record([f2, f4, f3, f0, f1]) };
let mut s4 = s3.clone();
{ let value = { let a0 = s1; let a1 = (3_i64); let a2 = image.constants[5].borrow(); rt.enter_call(25); let result = xsh_25_size_of(rt, image, a0, a1, a2); result }?; image.shape2.store(&mut s4, 3, value, At(0, 6143, 6171))?; }
{ let value = { let value = s0; let old = image.shape2.field(s4.borrow(), 4, At(0, 6173, 6191))?.int(); V::int(rt.add(old, value, At(0, 6173, 6191))?) }; image.shape2.store(&mut s4, 4, value, At(0, 6173, 6191))?; }
{ let value = { let value = (1_i64); let old = image.shape2.field(s4.borrow(), 4, At(0, 6193, 6211))?.int(); V::int(rt.sub(old, value, At(0, 6193, 6211))?) }; image.shape2.store(&mut s4, 4, value, At(0, 6193, 6211))?; }
let mut s5 = { let a0 = s4.clone(); let a1 = s0; let a2 = "moved"; rt.enter_call(26); let result = xsh_26_moved(rt, image, a0, a1, a2); result }?;
{ let value = image.shape2.field(s5.borrow(), 2, At(0, 6258, 6268))?.to_owned(); image.shape2.store(&mut s4, 2, value, At(0, 6244, 6269))?; }
{ let item = V::int(s0); image.shape2.push(&mut s4, 2, item, At(0, 6271, 6290))?; }
return Ok(V::list(vec![s3, s4, s5.clone(), { let a0 = s5.clone(); let a1 = (1_i64); let a2 = "again"; rt.enter_call(26); let result = xsh_26_moved(rt, image, a0, a1, a2); result }?]));
}

fn xsh_30_wound(rt: &mut Runtime<'_>, image: &Image, p0: V, s1: i64) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(30);
let s0 = p0.borrow();
let k0 = image.shape2.field(s0, 4, At(0, 6450, 6461))?.int();
let k1 = image.shape2.field(s0, 0, At(0, 6463, 6473))?.to_owned();
let k2 = image.shape2.field(s0, 2, At(0, 6504, 6514))?.to_owned();
let mut s3 = p0;
{ let value = V::int(s1); image.shape2.store(&mut s3, 4, value, At(0, 6417, 6433))?; }
{ let value = { let mut text = String::new(); let part = V::int(k0); rt.show(&mut text, &part, At(0, 6450, 6461))?; text.push_str(k1.text()); let part = V::int(image.shape2.field(s3.borrow(), 4, At(0, 6475, 6485))?.int()); rt.show(&mut text, &part, At(0, 6475, 6485))?; V::string(text) }; image.shape2.store(&mut s3, 0, value, At(0, 6435, 6488))?; }
{ let item = V::int(k2.borrow().list_int_count()); image.shape2.push(&mut s3, 2, item, At(0, 6490, 6522))?; }
if ((k2.borrow().list_int_count() == 0) || k1.text().is_empty()) { { let value = V::null(); image.shape2.store(&mut s3, 1, value, At(0, 6576, 6592))?; }
 }
return Ok(s3);
}

fn xsh_31_case_record_handed(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(31);
let mut s3 = { let f0 = image.constants[16].clone(); let f1 = V::int(s0); let f2 = V::str(s1); let f3 = V::list(vec![V::int(s0)]); let f4 = V::null(); image.shape2.record([f2, f4, f3, f0, f1]) };
let mut s4 = s3.clone();
s3 = { let a0 = s3; let a1 = (2_i64); rt.enter_call(30); let result = xsh_30_wound(rt, image, a0, a1); result }?;
s3 = { let a0 = s3.clone(); let a1 = image.shape2.field(s3.borrow(), 4, At(0, 6861, 6872))?.int(); rt.enter_call(30); let result = xsh_30_wound(rt, image, a0, a1); result }?;
let mut s5 = s3.clone();
for mut s6 in [(1_i64), (2_i64)] { rt.poll(At(0, 6897, 6959))?; s3 = { let a0 = { let a0 = s3; let a1 = s6; let a2 = "moved"; rt.enter_call(26); let result = xsh_26_moved(rt, image, a0, a1, a2); result }?; let a1 = s6; rt.enter_call(30); let result = xsh_30_wound(rt, image, a0, a1); result }?;
 }
return Ok(V::list(vec![s4.clone(), s5, s3, { let a0 = s4.clone(); let a1 = (9_i64); rt.enter_call(30); let result = xsh_30_wound(rt, image, a0, a1); result }?]));
}

fn xsh_32_case_bytes(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(32);
let mut s5 = V::list(vec![match byte_at(s1, s0) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 7089, 7091))?), Some(value) => { let s3 = value; V::int(s3) } }, match byte_at(s1, rt.sub((0_i64), (1_i64), At(0, 7106, 7108))?) { None => V::int(rt.sub((0_i64), (2_i64), At(0, 7113, 7115))?), Some(value) => { let s4 = value; V::int(s4) } }]);
if (match byte_at(s1, s0) { Some(value) => value, None => (-1_i64) } == (98_i64)) { { let item = V::int((1_i64)); rt.list_push(&mut s5, item); }
 }
if (match byte_at(s1, rt.add(s0, (1_i64), At(0, 7179, 7184))?) { Some(value) => value, None => (-1_i64) } != (44_i64)) { { let item = V::int((2_i64)); rt.list_push(&mut s5, item); }
 }
if ((match byte_at(s1, (0_i64)) { Some(value) => value, None => (-1_i64) } >= (97_i64)) && (match byte_at(s1, (0_i64)) { Some(value) => value, None => (-1_i64) } <= (98_i64))) { { let item = V::int((3_i64)); rt.list_push(&mut s5, item); }
 }
let mut s7 = rt.byte_slice(s1, (0_i64), (1_i64), At(0, 7282, 7303))?;
{ let value = V::list(vec![match ord(s7.text()) { None => V::int((0_i64)), Some(value) => { let s8 = value; V::int(s8) } }, match ord(s1) { None => V::int((0_i64)), Some(value) => { let s9 = value; V::int(s9) } }]); rt.list_extend(&mut s5, &value); }
return Ok(s5);
}

fn xsh_33_case_byte_overflow(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(33);
return Ok(match byte_at(s1, rt.add(s0, (9223372036854775807_i64), At(0, 7428, 7451))?) { None => s0, Some(value) => { let s3 = value; s3 } });
}

fn xsh_34_case_division(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(34);
let len1 = (s1.len() as i64);
let mut s3 = rt.sub(rt.sub((0_i64), (9223372036854775807_i64), At(0, 7520, 7540))?, (1_i64), At(0, 7520, 7544))?;
if (s1 == "") { return Ok(rt.div(s3, rt.sub(s0, (1_i64), At(0, 7561, 7566))?, At(0, 7554, 7567))?);
 }
if (s1 == "ab") { return Ok(rt.rem(s3, s0, At(0, 7593, 7600))?);
 }
return Ok(rt.sub(rt.div(rt.add(rt.mul(s0, (7_i64), At(0, 7622, 7627))?, (3_i64), At(0, 7622, 7631))?, (2_i64), At(0, 7621, 7636))?, rt.rem(s0, rt.sub(len1, (8_i64), At(0, 7644, 7663))?, At(0, 7639, 7664))?, At(0, 7621, 7664))?);
}

fn xsh_35_case_regex(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<bool, Exit> {
let _profile_frame = rt.profile_frame(35);
let mut s3 = { let text = V::str(s1); rt.matches(image.constants[17].borrow(), text.text(), At(0, 7725, 7752))? };
return Ok((s3 || ((s0 > (1_i64)) && { let text = V::concat(&[s1, (rt.byte_slice("é", (0_i64), (0_i64), At(0, 7796, 7817))?).borrow().text()]); rt.matches(image.constants[18].borrow(), text.text(), At(0, 7773, 7818))? })));
}

fn xsh_36_case_numbers(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(36);
let mut s3 = match parse_int(({ let mut text = String::new(); let part = V::int(s0); rt.show(&mut text, &part, At(0, 7892, 7893))?; V::string(text) }).borrow().text()) { Some(value) => value, None => { return Ok(rt.sub((0_i64), (5_i64), At(0, 7922, 7924))?);
 unreachable!("a guard body that ends") } };
let mut s4 = match parse_int(s1) { Some(value) => value, None => { return Ok(s3);
 unreachable!("a guard body that ends") } };
return Ok(rt.add(s3, s4, At(0, 7988, 8001))?);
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
match present({ let a0 = s0; let a1 = s1; rt.enter_call(37); let result = xsh_37_lookup(rt, image, a0, a1); result }?) { Some(value) => { let mut s4 = value; s3 = V::concat(&[s4.text(), "."]);
 }, None => { if (s0 == (0_i64)) { s3 = { let value = image.constants[20].clone(); V::concat(&[s3.text(), value.text()]) };
 } else { s3 = { let value = V::str(s1); V::concat(&[s3.text(), value.text()]) };
 }
 } }
return Ok(s3);
}

fn xsh_39_case_from_end(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(39);
let mut s3 = rt.split(s1, ",");
let mut s4 = rt.from_end(s3.borrow(), 1, At(0, 8457, 8466))?.to_owned();
if (s0 < (2_i64)) { return Ok(s4);
 }
return Ok(V::concat(&[s4.text(), rt.from_end(s3.borrow(), 3, At(0, 8501, 8510))?.text()]));
}

fn xsh_40_case_decode(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(40);
let mut s3 = match { let text = V::concat(&["\"", s1, (if (s0 == (2_i64)) { "" } else { "\"" })]); rt.decode(text.text(), At(0, 8579, 8638)) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; { return Ok(image.constants[21].clone());
 unreachable!("a guard body that ends") } } };
let mut s4 = match { let value = s3.clone(); rt.require(value, &image.checks[0], At(0, 8688, 8706)) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; { return Ok(image.constants[22].clone());
 unreachable!("a guard body that ends") } } };
return Ok(s4);
}

fn xsh_41_case_decode_error(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(41);
let mut s3 = match { let text = (if (s0 > (2_i64)) { { V::str(s1) } } else { { { let mut text = String::new(); text.push_str("["); let part = V::int(s0); rt.show(&mut text, &part, At(0, 8863, 8864))?; text.push_str("]"); V::string(text) } } }); rt.decode(text.text(), At(0, 8822, 8870)) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 8822, 8871))) };
return Ok::<V, Exit>(match { let value = s3; rt.require(value, &image.checks[1], At(0, 8877, 8892)) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 8877, 8893))) });
}

fn xsh_42_case_ranges(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(42);
let mut s4 = { let mut items: Vec<i64> = Vec::new(); { let start = (1_i64); let end = rt.add(s0, (1_i64), At(0, 8989, 8994))?; let range = rt.range(start, end, At(0, 8980, 8995))?; for value in range { rt.poll(At(0, 8968, 8995))?; let mut s3 = value; let item = V::int(s3); items.push(item.borrow().int()); } } rt.int_list(items) };
{ let start = s0; let end = rt.sub(s0, (3_i64), At(0, 9020, 9025))?; let range = rt.range(start, end, At(0, 9011, 9026))?; for value in range { rt.poll(At(0, 8999, 9050))?; let mut s5 = value; { let item = V::int(rt.mul(s5, (10_i64), At(0, 9038, 9047))?); rt.list_push(&mut s4, item); }
 } }
{ let start = s0; let end = s0; let range = rt.range(start, end, At(0, 9066, 9077))?; for value in range { rt.poll(At(0, 9053, 9097))?; let mut s6 = value; { let item = V::int(s6); rt.list_push(&mut s4, item); }
 } }
{ let start = (0_i64); let end = count_chars(s1); let range = rt.range(start, end, At(0, 9112, 9140))?; for value in range { rt.poll(At(0, 9100, 9223))?; let mut s7 = value; if (s7 == (1_i64)) { continue;
 }
if (s7 > (3_i64)) { break;
 }
{ let item = V::int(rt.add(s7, (100_i64), At(0, 9208, 9218))?); rt.list_push(&mut s4, item); }
 } }
return Ok(s4);
}

fn xsh_43_case_range_ends(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(43);
let len1 = (s1.len() as i64);
let mut s3 = (0_i64);
{ let start = rt.sub((9223372036854775807_i64), s0, At(0, 9319, 9342))?; let end = (9223372036854775807_i64); let range = rt.range(start, end, At(0, 9313, 9364))?; for value in range { rt.poll(At(0, 9301, 9404))?; let mut s4 = value; s3 = { let value = rt.sub(s4, (9223372036854775800_i64), At(0, 9376, 9402))?; rt.add(s3, value, At(0, 9367, 9402))? };
 } }
{ let start = rt.add(s3, len1, At(0, 9425, 9448))?; let end = rt.sub(s3, (90_i64), At(0, 9450, 9460))?; let range = rt.range(start, end, At(0, 9419, 9461))?; for value in range { rt.poll(At(0, 9407, 9501))?; let mut s5 = value; if (s5 < s3) { break;
 }
s3 = { let value = (1_i64); rt.add(s3, value, At(0, 9489, 9499))? };
 } }
{ let start = rt.sub((0_i64), (9223372036854775807_i64), At(0, 9522, 9542))?; let end = (if (s0 > (3_i64)) { { (9223372036854775807_i64) } } else { { rt.sub((0_i64), (9223372036854775807_i64), At(0, 9584, 9607))? } }); let range = rt.range(start, end, At(0, 9516, 9610))?; for value in range { rt.poll(At(0, 9504, 9628))?; let mut s6 = value; s3 = { let value = s6; rt.add(s3, value, At(0, 9613, 9626))? };
 } }
return Ok(s3);
}

fn xsh_44_case_map_index(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(44);
let mut s3 = V::empty_map();
let mut s4 = V::empty_map();
{ let list = rt.split(s1, ","); let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(0, 9762, 9847))?; position += 1; let mut s5 = value; { let key = (s5.text().len() as i64); let value = V::int(s0); rt.int_map_store(&mut s3, key, value); }
{ let key = s0; let value = V::list(vec![s5.to_owned(), V::str(s1)]); rt.int_map_store(&mut s4, key, value); }
 } }
let mut s6 = rt.int_at(s4.borrow(), s0, At(0, 9860, 9869))?.to_owned();
return Ok(rt.add(rt.add(rt.add(rt.int_at(s3.borrow(), (1_i64), At(0, 9872, 9881))?.int(), s6.borrow().list_count(), At(0, 9872, 9893))?, count_chars(rt.list_at(rt.int_at(s4.borrow(), s0, At(0, 9896, 9905))?, (1_i64), At(0, 9896, 9908))?.text()), At(0, 9872, 9922))?, (if (s0 > (3_i64)) { { rt.int_at(s3.borrow(), s0, At(0, 9937, 9946))?.int() } } else { { (0_i64) } }), At(0, 9872, 9960))?);
}

fn xsh_45_case_join(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(45);
let mut s3 = rt.split(s1, ",");
let mut s5 = { let mut items = Vec::new(); { let list = s3.borrow(); let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(0, 10056, 10073))?; position += 1; let mut s4 = value; if ((s4.text().len() as i64) > (40_i64)) { let item = s4.to_owned(); items.push(item); } } } V::list(items) };
return Ok(V::concat(&[(rt.join(s3.borrow(), image.constants[23].borrow(), At(0, 10101, 10116))?).borrow().text(), (rt.join(s3.borrow(), image.constants[24].borrow(), At(0, 10119, 10133))?).borrow().text(), (rt.join(s5.borrow(), (V::str(s1)).borrow(), At(0, 10136, 10151))?).borrow().text(), (rt.join((V::list(vec![{ let mut text = String::new(); let part = V::int(s0); rt.show(&mut text, &part, At(0, 10158, 10159))?; V::string(text) }, V::str(s1)])).borrow(), (V::str(s1)).borrow(), At(0, 10154, 10179))?).borrow().text()]));
}

fn xsh_46_case_constant_records(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(46);
let mut s3 = { let f0 = image.constants[24].clone(); let f1 = V::empty_list(); let f2 = V::null(); image.shape3.record([f1, f2, f0]) };
let mut s4 = image.constants[25].clone();
{ let value = V::int(s0); image.shape3.store(&mut s4, 1, value, At(0, 10300, 10313))?; }
{ let item = V::int(s0); image.shape3.push(&mut s4, 0, item, At(0, 10315, 10329))?; }
let mut s5 = V::list(vec![image.constants[26].clone(), s4.clone(), s3.clone()]);
if text_in("a", s1) { { let item = image.constants[27].clone(); rt.list_push(&mut s5, item); }
 }
return Ok(s5);
}

fn xsh_49_case_record_field_order(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(49);
let len1 = (s1.len() as i64);
return Ok({ let f0 = V::int(rt.add(s0, (1_i64), At(0, 11281, 11286))?); let f1 = V::int(rt.add(rt.add(s0, len1, At(0, 11294, 11313))?, (2_i64), At(0, 11294, 11317))?); image.shape4.record([f1, f0]) });
}

fn xsh_50_record_list_item(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(50);
if (s0 < (0_i64)) { return Err::<V, Exit>(failure("negative item"));
 }
return Ok::<V, Exit>({ let f0 = V::str(s1); let f1 = V::bool((s0 == (0_i64))); let f2 = V::int(rt.add(s0, (1_i64), At(0, 11530, 11535))?); let f3 = V::int(rt.add(s0, (2_i64), At(0, 11543, 11548))?); image.shape5.record([f1, f3, f2, f0]) });
}

fn xsh_51_case_record_direct_list(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(51);
return Ok::<V, Exit>({ let mut items = Vec::new(); { let list = V::list(vec![V::int(s0), V::int((0_i64))]); let mut position = 0; while let Some(value) = list.borrow().get_int(position) { rt.poll(At(0, 11667, 11682))?; position += 1; let mut s3 = value; let item = match { let a0 = s3; let a1 = s1; rt.enter_call(50); let result = xsh_50_record_list_item(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 50, At(0, 11640, 11665))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 11640, 11666))) }; items.push(item); } } V::list(items) });
}

fn xsh_52_record_mixed_item(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(52);
if (s0 < (0_i64)) { return Err::<V, Exit>(failure("negative item"));
 }
return Ok::<V, Exit>({ let f0 = V::str(s1); let f1 = V::bool((s0 == (0_i64))); let f2 = V::int(rt.add(s0, (1_i64), At(0, 11829, 11834))?); let f3 = V::int(rt.add(s0, (2_i64), At(0, 11842, 11847))?); image.shape5.record([f1, f3, f2, f0]) });
}

fn xsh_53_case_record_mixed_consumer(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(53);
let mut s3 = match { let a0 = s0; let a1 = s1; rt.enter_call(52); let result = xsh_52_record_mixed_item(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 52, At(0, 12012, 12038))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 12012, 12039))) };
let mut s5 = { let mut items = Vec::new(); { let list = V::list(vec![V::int((0_i64)), V::int(s0)]); let mut position = 0; while let Some(value) = list.borrow().get_int(position) { rt.poll(At(0, 12082, 12097))?; position += 1; let mut s4 = value; let item = match { let a0 = s4; let a1 = s1; rt.enter_call(52); let result = xsh_52_record_mixed_item(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 52, At(0, 12054, 12080))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 12054, 12081))) }; items.push(item); } } V::list(items) };
return Ok::<V, Exit>({ let f0 = V::int(image.shape5.field(s3.borrow(), 1, At(0, 12112, 12122))?.int()); let f1 = s5; image.shape6.record([f0, f1]) });
}

fn xsh_54_record_narrow(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(54);
return Ok(s0.to_owned());
}

fn xsh_55_case_record_width(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(55);
let mut s3 = { let f0 = V::int(s0); let f1 = V::str(s1); image.shape7.record([f1, f0]) };
return Ok({ let a0 = s3.borrow(); rt.enter_call(54); let result = xsh_54_record_narrow(rt, image, a0); result }?);
}

fn xsh_56_long_list_item(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: i64, s2: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(56);
if (s0 == rt.sub(s1, (1_i64), At(0, 12644, 12650))?) { return Err::<V, Exit>({ let s4 = image.constants[28].clone(); { let s5 = s1; raise("Case", "Case", "Failed", vec![("message", s4), ("code", V::int(s5))]) } });
 }
return Ok::<V, Exit>({ let f0 = V::str(s2); let f1 = V::bool((s1 == (0_i64))); let f2 = V::int(s1); let f3 = V::int(rt.add(s1, (1_i64), At(0, 12701, 12707))?); image.shape5.record([f1, f3, f2, f0]) });
}

fn xsh_57_case_long_list(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(57);
return Ok::<V, Exit>({ let mut items = Vec::with_capacity(5); let item = match { let a0 = s0; let a1 = (0_i64); let a2 = s1; rt.enter_call(56); let result = xsh_56_long_list_item(rt, image, a0, a1, a2); result.map_err(|exit| rt.left(exit, 56, At(0, 12790, 12816))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 12790, 12817))) }; items.push(item); let item = match { let a0 = s0; let a1 = (1_i64); let a2 = s1; rt.enter_call(56); let result = xsh_56_long_list_item(rt, image, a0, a1, a2); result.map_err(|exit| rt.left(exit, 56, At(0, 12819, 12845))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 12819, 12846))) }; items.push(item); let item = match { let a0 = s0; let a1 = (2_i64); let a2 = s1; rt.enter_call(56); let result = xsh_56_long_list_item(rt, image, a0, a1, a2); result.map_err(|exit| rt.left(exit, 56, At(0, 12848, 12874))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 12848, 12875))) }; items.push(item); let item = match { let a0 = s0; let a1 = (3_i64); let a2 = s1; rt.enter_call(56); let result = xsh_56_long_list_item(rt, image, a0, a1, a2); result.map_err(|exit| rt.left(exit, 56, At(0, 12883, 12909))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 12883, 12910))) }; items.push(item); let item = match { let a0 = s0; let a1 = (4_i64); let a2 = s1; rt.enter_call(56); let result = xsh_56_long_list_item(rt, image, a0, a1, a2); result.map_err(|exit| rt.left(exit, 56, At(0, 12912, 12938))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 12912, 12939))) }; items.push(item); V::list(items) });
}

fn xsh_58_case_long_nested(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(58);
let len1 = (s1.len() as i64);
return Ok({ let mut items = Vec::with_capacity(5); let item = { let mut items = Vec::with_capacity(5); let item = V::int(s0); items.push(item); let item = V::int((0_i64)); items.push(item); let item = V::int((1_i64)); items.push(item); let item = V::int((2_i64)); items.push(item); let item = V::int((3_i64)); items.push(item); V::list(items) }; items.push(item); let item = { let mut items = Vec::with_capacity(5); let item = V::int((1_i64)); items.push(item); let item = V::int(s0); items.push(item); let item = V::int((2_i64)); items.push(item); let item = V::int((3_i64)); items.push(item); let item = V::int((4_i64)); items.push(item); V::list(items) }; items.push(item); let item = { let mut items = Vec::with_capacity(5); let item = V::int((2_i64)); items.push(item); let item = V::int((3_i64)); items.push(item); let item = V::int(s0); items.push(item); let item = V::int((4_i64)); items.push(item); let item = V::int((5_i64)); items.push(item); V::list(items) }; items.push(item); let item = { let mut items = Vec::with_capacity(5); let item = V::int((3_i64)); items.push(item); let item = V::int((4_i64)); items.push(item); let item = V::int((5_i64)); items.push(item); let item = V::int(s0); items.push(item); let item = V::int((6_i64)); items.push(item); V::list(items) }; items.push(item); let item = { let mut items: Vec<i64> = Vec::new(); { let start = (0_i64); let end = rt.rem(len1, (6_i64), At(0, 13237, 13256))?; let range = rt.range(start, end, At(0, 13228, 13257))?; for value in range { rt.poll(At(0, 13219, 13257))?; let mut s3 = value; let item = V::int(s3); items.push(item.borrow().int()); } } rt.int_list(items) }; items.push(item); V::list(items) });
}

fn xsh_59_case_long_record_snapshots(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(59);
let mut s3 = { let f0 = image.constants[29].clone(); let f1 = V::int(s0); let f2 = V::str(s1); let f3 = V::list(vec![V::int(s0)]); let f4 = V::null(); image.shape2.record([f2, f4, f3, f0, f1]) };
let mut s4 = s3.clone();
s3 = { let a0 = s3; let a1 = (2_i64); rt.enter_call(30); let result = xsh_30_wound(rt, image, a0, a1); result }?;
let mut s5 = s3.clone();
s3 = { let a0 = s3; let a1 = (3_i64); rt.enter_call(30); let result = xsh_30_wound(rt, image, a0, a1); result }?;
return Ok({ let mut items = Vec::with_capacity(6); let item = s4.clone(); items.push(item); let item = s5.clone(); items.push(item); let item = s3.clone(); items.push(item); let item = { let a0 = s4.clone(); let a1 = (9_i64); rt.enter_call(30); let result = xsh_30_wound(rt, image, a0, a1); result }?; items.push(item); let item = { let a0 = s5.clone(); let a1 = (10_i64); rt.enter_call(30); let result = xsh_30_wound(rt, image, a0, a1); result }?; items.push(item); let item = { let a0 = s3.clone(); let a1 = (11_i64); rt.enter_call(30); let result = xsh_30_wound(rt, image, a0, a1); result }?; items.push(item); V::list(items) });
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
return Ok({ let mut text = String::new(); let part = V::int(s0); rt.show(&mut text, &part, At(0, 13865, 13866))?; text.push_str(s1); V::string(text) });
}

fn xsh_62_case_long_checks_defaults(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(62);
let mut s3 = match { let text = (if (s0 > (2_i64)) { { V::str(s1) } } else { { image.constants[33].clone() } }); rt.decode(text.text(), At(0, 14104, 14154)) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 14104, 14155))) };
let mut s4 = match { let value = s3.clone(); rt.require(value, &image.checks[2], At(0, 14172, 14190)) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 14172, 14191))) };
return Ok::<V, Exit>({ let mut items = Vec::with_capacity(6); let item = { let a0 = (2_i64); let a1 = "default"; rt.enter_call(61); let result = xsh_61_long_word(rt, image, a0, a1); result }?; items.push(item); let item = { let a0 = s0; let a1 = "default"; rt.enter_call(61); let result = xsh_61_long_word(rt, image, a0, a1); result }?; items.push(item); let item = { let a0 = s0; let a1 = s1; rt.enter_call(61); let result = xsh_61_long_word(rt, image, a0, a1); result }?; items.push(item); let item = match image.constants[34].borrow().text_entry("a") { Some(value) => value.to_owned(), None => image.constants[24].clone() }; items.push(item); let item = s4; items.push(item); let item = V::str(s1); items.push(item); V::list(items) });
}

fn xsh_63_case_word_ops(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(63);
let len1 = (s1.len() as i64);
let mut s3 = rt.sub(rt.mul(s0, (9_i64), At(0, 14353, 14358))?, (4_i64), At(0, 14353, 14362))?;
let mut s4 = rt.add(len1, (7_i64), At(0, 14376, 14395))?;
let mut s5 = rt.word_sar((((s3 & s4) | rt.add(s0, (1_i64), At(0, 14438, 14443))?) ^ rt.word_shr(s3, (1_i64), At(0, 14454, 14470))?), (2_i64), At(0, 14410, 14483))?;
return Ok(rt.add(rt.word_shr(rt.word_shl(s5, (3_i64), At(0, 14486, 14503))?, (1_i64), At(0, 14486, 14515))?, (rt.word_sar(rt.sub(s0, (3_i64), At(0, 14519, 14524))?, (4_i64), At(0, 14518, 14537))? & rt.sub((0_i64), (1_i64), At(0, 14547, 14549))?), At(0, 14486, 14550))?);
}

fn xsh_64_case_word_shift_count(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(64);
let mut s3 = (if (s1 == "") { { s0 } } else { { (2_i64) } });
return Ok((rt.word_shl(rt.mul(s0, (3_i64), At(0, 14657, 14662))?, s3, At(0, 14656, 14679))? ^ rt.word_shr(rt.add(s0, (1_i64), At(0, 14690, 14695))?, s3, At(0, 14689, 14712))?));
}

fn xsh_65_case_bytes_reads(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(65);
let len1 = (s1.len() as i64);
let mut s3 = len1;
let mut s7 = V::list(vec![V::int(image.constants[35].borrow().bytes_count()), match rt.byte_at(image.constants[35].borrow(), s0) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 14864, 14866))?), Some(value) => { let s4 = value; V::int(s4) } }, match rt.byte_at(image.constants[35].borrow(), rt.sub((0_i64), (1_i64), At(0, 14889, 14891))?) { None => V::int(rt.sub((0_i64), (2_i64), At(0, 14896, 14898))?), Some(value) => { let s5 = value; V::int(s5) } }, match rt.byte_at(image.constants[35].borrow(), (40_i64)) { None => V::int(rt.sub((0_i64), (3_i64), At(0, 14928, 14930))?), Some(value) => { let s6 = value; V::int(s6) } }]);
{ let value = V::list(vec![match rt.bytes_read_le(image.constants[35].borrow(), (4_i64), s0) { None => V::int(rt.sub((0_i64), (4_i64), At(0, 14981, 14983))?), Some(value) => { let s8 = value; V::int(s8) } }, match rt.bytes_read_be(image.constants[35].borrow(), (4_i64), s0) { None => V::int(rt.sub((0_i64), (5_i64), At(0, 15022, 15024))?), Some(value) => { let s9 = value; V::int(s9) } }]); rt.list_extend(&mut s7, &value); }
{ let value = V::list(vec![match rt.bytes_read_le(image.constants[35].borrow(), (8_i64), (1_i64)) { None => V::int(rt.sub((0_i64), (6_i64), At(0, 15075, 15077))?), Some(value) => { let s10 = value; V::int(s10) } }, match rt.bytes_read_be(image.constants[35].borrow(), (8_i64), (1_i64)) { None => V::int(rt.sub((0_i64), (7_i64), At(0, 15116, 15118))?), Some(value) => { let s11 = value; V::int(s11) } }]); rt.list_extend(&mut s7, &value); }
{ let value = V::list(vec![match rt.bytes_read_le(image.constants[35].borrow(), (2_i64), (2_i64)) { None => V::int(rt.sub((0_i64), (8_i64), At(0, 15169, 15171))?), Some(value) => { let s12 = value; V::int(s12) } }, match rt.bytes_read_le(image.constants[35].borrow(), (3_i64), (2_i64)) { None => V::int(rt.sub((0_i64), (9_i64), At(0, 15210, 15212))?), Some(value) => { let s13 = value; V::int(s13) } }, match rt.bytes_read_le(image.constants[35].borrow(), (1_i64), (40_i64)) { None => V::int(rt.sub((0_i64), (10_i64), At(0, 15252, 15255))?), Some(value) => { let s14 = value; V::int(s14) } }]); rt.list_extend(&mut s7, &value); }
{ let value = V::list(vec![match rt.bytes_read_le(image.constants[35].borrow(), (4_i64), rt.add(s0, s3, At(0, 15300, 15308))?) { None => V::int(rt.sub((0_i64), (11_i64), At(0, 15313, 15316))?), Some(value) => { let s15 = value; V::int(s15) } }, match rt.bytes_read_be(image.constants[35].borrow(), (2_i64), s3) { None => V::int(rt.sub((0_i64), (12_i64), At(0, 15358, 15361))?), Some(value) => { let s16 = value; V::int(s16) } }]); rt.list_extend(&mut s7, &value); }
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
{ let bytes = image.constants[35].borrow(); for byte in bytes.bytes() { rt.poll(At(0, 15729, 15827))?; let mut s6 = *byte as i64; if (s5 < s3) { s4 = { let value = rt.mul(s6, rt.add(s5, (1_i64), At(0, 15796, 15805))?, At(0, 15788, 15806))?; rt.add(s4, value, At(0, 15779, 15806))? };
 }
s5 = { let value = (1_i64); rt.add(s5, value, At(0, 15813, 15824))? };
 } }
return Ok(rt.add(s4, s5, At(0, 15830, 15843))?);
}

fn xsh_67_case_bytes_slice(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(67);
let len1 = (s1.len() as i64);
let mut s3 = rt.byte_slice_to_end(s1, (if (s1 == "") { { (0_i64) } } else { { (1_i64) } }), At(0, 15916, 15963))?;
let mut s4 = rt.byte_slice_to_end(s1, len1, At(0, 15977, 16009))?;
let mut s5 = (if (s0 < (0_i64)) { { (0_i64) } } else { { s0 } });
let mut s6 = rt.bytes_slice(image.constants[35].borrow(), s5, Some((4_i64)), At(0, 16070, 16104))?;
let mut s7 = rt.bytes_slice(image.constants[35].borrow(), s5, Option::<i64>::None, At(0, 16122, 16153))?;
let mut s8 = (if (s0 < (0_i64)) { { (1_i64) } } else { { s0 } });
let mut s9 = rt.bytes_slice(image.constants[35].borrow(), s8, Some((2_i64)), At(0, 16208, 16236))?;
let mut s10 = rt.bytes_slice(s6.borrow(), (1_i64), Some((2_i64)), At(0, 16251, 16268))?;
return Ok({ let mut items = Vec::with_capacity(8); let item = V::int((s3.text().len() as i64)); items.push(item); let item = V::int((s4.text().len() as i64)); items.push(item); let item = V::int(s6.borrow().bytes_count()); items.push(item); let item = V::int(s7.borrow().bytes_count()); items.push(item); let item = V::int(s9.borrow().bytes_count()); items.push(item); let item = V::int(s10.borrow().bytes_count()); items.push(item); let item = match rt.byte_at(s6.borrow(), (0_i64)) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 16381, 16383))?), Some(value) => { let s11 = value; V::int(s11) } }; items.push(item); let item = match rt.byte_at(s10.borrow(), (0_i64)) { None => V::int(rt.sub((0_i64), (2_i64), At(0, 16405, 16407))?), Some(value) => { let s12 = value; V::int(s12) } }; items.push(item); V::list(items) });
}

fn xsh_68_case_bytes_pack(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(68);
let mut s3 = (if (s1 == "") { { image.constants[36].clone() } } else { { image.constants[37].clone() } });
let mut s4 = match rt.bytes_pack_le(s0, (8_i64), At(0, 16544, 16563)) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 16544, 16564))) };
let mut s5 = match rt.bytes_pack_be(s0, (4_i64), At(0, 16577, 16596)) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 16577, 16597))) };
let mut s6 = match { let endian = s3.clone(); rt.bytes_pack_signed(s0, (8_i64), endian.text(), At(0, 16613, 16643)) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 16613, 16644))) };
let mut s7 = match { let endian = image.constants[37].clone(); rt.bytes_pack_signed(s0, (4_i64), endian.text(), At(0, 16664, 16694)) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 16664, 16695))) };
return Ok::<V, Exit>({ let mut items = Vec::with_capacity(10); let item = V::int(s4.borrow().bytes_count()); items.push(item); let item = V::int(s5.borrow().bytes_count()); items.push(item); let item = V::int(s6.borrow().bytes_count()); items.push(item); let item = V::int(s7.borrow().bytes_count()); items.push(item); let item = match rt.byte_at(s4.borrow(), (0_i64)) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 16776, 16778))?), Some(value) => { let s8 = value; V::int(s8) } }; items.push(item); let item = match rt.byte_at(s5.borrow(), (0_i64)) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 16798, 16800))?), Some(value) => { let s9 = value; V::int(s9) } }; items.push(item); let item = match rt.byte_at(s4.borrow(), (7_i64)) { None => V::int(rt.sub((0_i64), (2_i64), At(0, 16827, 16829))?), Some(value) => { let s10 = value; V::int(s10) } }; items.push(item); let item = match rt.byte_at(s6.borrow(), (7_i64)) { None => V::int(rt.sub((0_i64), (3_i64), At(0, 16852, 16854))?), Some(value) => { let s11 = value; V::int(s11) } }; items.push(item); let item = match rt.byte_at(s7.borrow(), (3_i64)) { None => V::int(rt.sub((0_i64), (4_i64), At(0, 16881, 16883))?), Some(value) => { let s12 = value; V::int(s12) } }; items.push(item); let item = match rt.bytes_read_le(s4.borrow(), (8_i64), (0_i64)) { None => V::int(rt.sub((0_i64), (5_i64), At(0, 16914, 16916))?), Some(value) => { let s13 = value; V::int(s13) } }; items.push(item); V::list(items) });
}

fn xsh_69_case_bytes_pack_errors(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(69);
let mut s3 = match rt.bytes_pack_le(s0, (3_i64), At(0, 17000, 17019)) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[38].clone() } };
let mut s4 = match rt.bytes_pack_be(s0, (4_i64), At(0, 17046, 17065)) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[39].clone() } };
let mut s5 = (if (s1 == "") { { image.constants[40].clone() } } else { { V::str(s1) } });
let mut s6 = match { let endian = s5.clone(); rt.bytes_pack_signed(s0, (4_i64), endian.text(), At(0, 17151, 17181)) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[41].clone() } };
return Ok({ let mut items = Vec::with_capacity(6); let item = V::int(s3.borrow().bytes_count()); items.push(item); let item = V::int(s4.borrow().bytes_count()); items.push(item); let item = match rt.byte_at(s4.borrow(), (0_i64)) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 17245, 17247))?), Some(value) => { let s7 = value; V::int(s7) } }; items.push(item); let item = match rt.byte_at(s4.borrow(), (7_i64)) { None => V::int(rt.sub((0_i64), (2_i64), At(0, 17270, 17272))?), Some(value) => { let s8 = value; V::int(s8) } }; items.push(item); let item = V::int(s6.borrow().bytes_count()); items.push(item); let item = match rt.byte_at(s6.borrow(), (0_i64)) { None => V::int(rt.sub((0_i64), (3_i64), At(0, 17309, 17311))?), Some(value) => { let s9 = value; V::int(s9) } }; items.push(item); V::list(items) });
}

fn xsh_70_error_make(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(70);
return Ok(error_value("Case", "Case", "Failed", vec![("message", V::str(s1)), ("code", V::int(s0))]));
}

fn xsh_71_case_error_raised(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(71);
return Err::<i64, Exit>({ let error = { let a0 = rt.add(s0, (1_i64), At(0, 17474, 17479))?; let a1 = s1; rt.enter_call(70); let result = xsh_70_error_make(rt, image, a0, a1); result }?; raise_value(error) });
}

fn xsh_72_case_error_branch(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(72);
if (s0 < (0_i64)) { return Err::<i64, Exit>({ let s3 = V::str(s1); { let s4 = s0; raise("Case", "Case", "Failed", vec![("message", s3), ("code", V::int(s4))]) } });
 } else { return Ok::<i64, Exit>(rt.mul(s0, (2_i64), At(0, 17616, 17621))?);
 }
unreachable!("a body without a value")
}

fn xsh_73_case_error_fallback(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(73);
let mut s3 = match { let a0 = s0; let a1 = s1; rt.enter_call(71); let result = xsh_71_case_error_raised(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 71, At(0, 17695, 17721))) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; rt.sub((0_i64), (7_i64), At(0, 17725, 17727))? } };
let mut s4 = match { let a0 = s0; let a1 = s1; rt.enter_call(72); let result = xsh_72_case_error_branch(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 72, At(0, 17743, 17769))) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; rt.sub((0_i64), (9_i64), At(0, 17773, 17775))? } };
return Ok(rt.add(s3, s4, At(0, 17778, 17792))?);
}

fn xsh_74_case_discard_comp(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(74);
let len1 = (s1.len() as i64);
let mut s3 = { let mut items: Vec<i64> = Vec::new(); { let start = (0_i64); let end = (6_i64); let range = rt.range(start, end, At(0, 17885, 17893))?; for _ in range { rt.poll(At(0, 17876, 17893))?; let item = V::int(s0); items.push(item.borrow().int()); } } rt.int_list(items) };
let mut s4 = { let mut items: Vec<i64> = Vec::new(); { let bytes = image.constants[35].borrow(); for _ in bytes.bytes() { rt.poll(At(0, 17930, 17951))?; let item = V::int(len1); items.push(item.borrow().int()); } } rt.int_list(items) };
let mut s6 = { let mut items: Vec<i64> = Vec::new(); { let start = (0_i64); let end = (10_i64); let range = rt.range(start, end, At(0, 17990, 17999))?; for value in range { rt.poll(At(0, 17977, 17999))?; let mut s5 = value; if (rt.rem(s5, (2_i64), At(0, 18003, 18012))? == (1_i64)) { let item = V::int(s5); items.push(item.borrow().int()); } } } rt.int_list(items) };
let mut s8 = { let mut items: Vec<i64> = Vec::new(); { let list = image.constants[42].borrow(); let mut position = 0; while let Some(value) = list.get_int(position) { rt.poll(At(0, 18040, 18062))?; position += 1; let mut s7 = value; let item = V::int(s7); items.push(item.borrow().int()); } } rt.int_list(items) };
return Ok(V::list(vec![s3, s4, s6, s8]));
}

fn xsh_75_case_bytes_module(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(75);
let mut s3 = V::bytes(s1.as_bytes());
let mut s4 = rt.bytes_concat((V::list(vec![s3.clone(), image.constants[43].clone(), V::bytes("xy".as_bytes())])).borrow(), At(0, 18225, 18279))?;
let mut s5 = match rt.bytes_zero(rt.add(s0, (2_i64), At(0, 18305, 18310))?, At(0, 18294, 18311)) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 18294, 18312))) };
let mut s6 = match rt.bytes_from_ints((V::list(vec![V::int((65_i64)), V::int((66_i64)), V::int(s0), V::int((255_i64))])).borrow(), At(0, 18326, 18359)) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 18326, 18360))) };
let mut s8 = match rt.bytes_with(s4.borrow(), (1_i64), image.constants[44].borrow(), At(0, 18377, 18411)) { None => image.constants[38].clone(), Some(value) => { let s7 = value; s7.clone() } };
let mut s10 = match rt.bytes_with(s4.borrow(), (100_i64), image.constants[44].borrow(), At(0, 18438, 18474)) { None => image.constants[45].clone(), Some(value) => { let s9 = value; s9.clone() } };
return Ok::<V, Exit>({ let mut items = Vec::with_capacity(10); let item = V::int(s3.borrow().bytes_count()); items.push(item); let item = V::int(s4.borrow().bytes_count()); items.push(item); let item = V::int(s5.borrow().bytes_count()); items.push(item); let item = V::int(s6.borrow().bytes_count()); items.push(item); let item = V::int(s8.borrow().bytes_count()); items.push(item); let item = V::int(s10.borrow().bytes_count()); items.push(item); let item = match rt.byte_at(s8.borrow(), (0_i64)) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 18605, 18607))?), Some(value) => { let s11 = value; V::int(s11) } }; items.push(item); let item = match rt.byte_at(s8.borrow(), (1_i64)) { None => V::int(rt.sub((0_i64), (2_i64), At(0, 18631, 18633))?), Some(value) => { let s12 = value; V::int(s12) } }; items.push(item); let item = match rt.byte_at(s8.borrow(), (2_i64)) { None => V::int(rt.sub((0_i64), (3_i64), At(0, 18657, 18659))?), Some(value) => { let s13 = value; V::int(s13) } }; items.push(item); let item = match rt.byte_at(s6.borrow(), (2_i64)) { None => V::int(rt.sub((0_i64), (4_i64), At(0, 18680, 18682))?), Some(value) => { let s14 = value; V::int(s14) } }; items.push(item); V::list(items) });
}

fn xsh_76_case_bytes_module_errors(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(76);
let len1 = (s1.len() as i64);
let mut s3 = match rt.bytes_zero(rt.sub(s0, len1, At(0, 18785, 18804))?, At(0, 18774, 18805)) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[46].clone() } };
let mut s4 = match rt.bytes_from_ints((V::list(vec![V::int(s0), V::int((256_i64))])).borrow(), At(0, 18830, 18855)) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[47].clone() } };
let mut s5 = match rt.bytes_from_ints((V::list(vec![V::int(s0), V::int(rt.sub((0_i64), (1_i64), At(0, 18905, 18907))?)])).borrow(), At(0, 18885, 18909)) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[48].clone() } };
let mut s6 = rt.bytes_concat(image.constants[49].borrow(), At(0, 18939, 18955))?;
return Ok(V::list(vec![V::int(s3.borrow().bytes_count()), V::int(s4.borrow().bytes_count()), V::int(s5.borrow().bytes_count()), V::int(s6.borrow().bytes_count())]));
}

fn xsh_77_frame_size_sum(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(77);
return Ok({ let subject = s0.to_owned(); if subject.borrow().is("Idle") { { (0_i64) } } else if subject.borrow().is("Payload") && subject.borrow().tag_arity() == 1 { let field2 = subject.borrow().tag_field(0, At(0, 0, 0))?; let mut s2 = field2.int(); { s2 } } else if subject.borrow().is("Note") && subject.borrow().tag_arity() == 2 { let field3 = subject.borrow().tag_field(0, At(0, 0, 0))?; let mut s3 = field3.int(); let field4 = subject.borrow().tag_field(1, At(0, 0, 0))?; let mut s4 = field4.to_owned(); { rt.add(s3, (s4.text().len() as i64), At(0, 19321, 19342))? } } else { unreachable!("a match that names every variant") } });
}

fn xsh_78_frame_rank(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(78);
return Ok({ let subject = s0.to_owned(); if subject.borrow().is("Idle") { { (0_i64) } } else if subject.borrow().is("Payload") && subject.borrow().tag_arity() == 1 && same(subject.borrow().tag_field(0, At(0, 0, 0))?, (V::int((1_i64))).borrow()) { { (11_i64) } } else if subject.borrow().is("Payload") && subject.borrow().tag_arity() == 1 { let field2 = subject.borrow().tag_field(0, At(0, 0, 0))?; let mut s2 = field2.int(); { s2 } } else if subject.borrow().is("Note") && subject.borrow().tag_arity() == 2 && same(subject.borrow().tag_field(0, At(0, 0, 0))?, (V::int((2_i64))).borrow()) && same(subject.borrow().tag_field(1, At(0, 0, 0))?, image.constants[50].borrow()) { { (20_i64) } } else if subject.borrow().is("Note") && subject.borrow().tag_arity() == 2 { let field3 = subject.borrow().tag_field(0, At(0, 0, 0))?; let mut s3 = field3.int(); { s3 } } else { unreachable!("a match that names every variant") } });
}

fn xsh_79_case_variant_patterns(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(79);
let mut s3 = image.constants[51].clone();
let mut s4 = { let f0 = V::int(rt.add(s0, (1_i64), At(0, 19630, 19635))?); rt.tag("Frame", "Payload", vec![f0]) };
let mut s5 = { let f0 = V::int(s0); let f1 = V::str(s1); rt.tag("Frame", "Note", vec![f0, f1]) };
let mut s6 = { let f0 = V::int((1_i64)); rt.tag("Frame", "Payload", vec![f0]) };
let mut s7 = { let f0 = V::int((2_i64)); let f1 = image.constants[50].clone(); rt.tag("Frame", "Note", vec![f0, f1]) };
return Ok({ let mut items = Vec::with_capacity(8); let item = V::int({ let a0 = s3.borrow(); rt.enter_call(77); let result = xsh_77_frame_size_sum(rt, image, a0); result }?); items.push(item); let item = V::int({ let a0 = s4.borrow(); rt.enter_call(77); let result = xsh_77_frame_size_sum(rt, image, a0); result }?); items.push(item); let item = V::int({ let a0 = s5.borrow(); rt.enter_call(77); let result = xsh_77_frame_size_sum(rt, image, a0); result }?); items.push(item); let item = V::int({ let a0 = s3.borrow(); rt.enter_call(78); let result = xsh_78_frame_rank(rt, image, a0); result }?); items.push(item); let item = V::int({ let a0 = s4.borrow(); rt.enter_call(78); let result = xsh_78_frame_rank(rt, image, a0); result }?); items.push(item); let item = V::int({ let a0 = s6.borrow(); rt.enter_call(78); let result = xsh_78_frame_rank(rt, image, a0); result }?); items.push(item); let item = V::int({ let a0 = s5.borrow(); rt.enter_call(78); let result = xsh_78_frame_rank(rt, image, a0); result }?); items.push(item); let item = V::int({ let a0 = s7.borrow(); rt.enter_call(78); let result = xsh_78_frame_rank(rt, image, a0); result }?); items.push(item); V::list(items) });
}

fn xsh_80_case_variant_fields(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(80);
let mut s3 = { let f0 = V::int(rt.add(s0, (1_i64), At(0, 19962, 19967))?); rt.tag("Frame", "Payload", vec![f0]) };
let mut s4 = { let f0 = V::int(rt.add(s0, (1_i64), At(0, 19990, 19995))?); rt.tag("Frame", "Payload", vec![f0]) };
let mut s5 = { let f0 = V::int(s0); rt.tag("Frame", "Payload", vec![f0]) };
let mut s6 = { let f0 = V::int(s0); let f1 = V::str(s1); rt.tag("Frame", "Note", vec![f0, f1]) };
let mut s7 = image.constants[52].clone();
return Ok({ let mut items = Vec::with_capacity(6); let item = V::bool(same(s3.borrow(), s4.borrow())); items.push(item); let item = V::bool(same(s3.borrow(), s5.borrow())); items.push(item); let item = V::bool(same(s3.borrow(), s7.borrow())); items.push(item); let item = V::bool(same(s7.borrow(), image.constants[53].borrow())); items.push(item); let item = V::bool(same(s6.borrow(), ({ let f0 = V::int(s0); let f1 = V::str(s1); rt.tag("Frame", "Note", vec![f0, f1]) }).borrow())); items.push(item); let item = V::bool(same(s6.borrow(), ({ let f0 = V::int(s0); let f1 = V::concat(&[s1, "!"]); rt.tag("Frame", "Note", vec![f0, f1]) }).borrow())); items.push(item); V::list(items) });
}

fn xsh_81_variant_helper(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(81);
return Ok(rt.add(rt.mul(s0, (2_i64), At(0, 20235, 20240))?, (1_i64), At(0, 20235, 20244))?);
}

fn xsh_82_case_variant_call(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(82);
let mut s3 = { let f0 = V::int({ let a0 = s0; rt.enter_call(81); let result = xsh_81_variant_helper(rt, image, a0); result }?); let f1 = V::str(s1); rt.tag("Frame", "Note", vec![f0, f1]) };
let mut s4 = { let f0 = V::int({ let a0 = rt.add(s0, (1_i64), At(0, 20474, 20479))?; rt.enter_call(81); let result = xsh_81_variant_helper(rt, image, a0); result }?); rt.tag("Frame", "Payload", vec![f0]) };
let mut s5 = image.constants[54].clone();
return Ok(V::list(vec![(if same(s3.borrow(), ({ let f0 = V::int(rt.add(rt.mul(s0, (2_i64), At(0, 20527, 20532))?, (1_i64), At(0, 20527, 20536))?); let f1 = V::str(s1); rt.tag("Frame", "Note", vec![f0, f1]) }).borrow()) { { V::int((1_i64)) } } else { { V::int((0_i64)) } }), (if same(s4.borrow(), ({ let f0 = V::int(rt.add(rt.mul(s0, (2_i64), At(0, 20584, 20589))?, (3_i64), At(0, 20584, 20593))?); rt.tag("Frame", "Payload", vec![f0]) }).borrow()) { { V::int((1_i64)) } } else { { V::int((0_i64)) } }), (if same(s5.borrow(), image.constants[55].borrow()) { { V::int((1_i64)) } } else { { V::int((0_i64)) } })]));
}

fn xsh_83_case_record_spread(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(83);
let mut s3 = { let f0 = image.constants[56].clone(); let f1 = V::int((1_i64)); let f2 = V::str(s1); let f3 = V::empty_list(); let f4 = V::null(); image.shape2.record([f2, f4, f3, f0, f1]) };
let mut s4 = { let base = s3.clone(); let f0 = V::int(s0); let f1 = V::list(vec![V::int(s0)]); image.shape2.record([image.shape2.field(base.borrow(), 0, At(0, 0, 0))?.to_owned(), image.shape2.field(base.borrow(), 1, At(0, 0, 0))?.to_owned(), f1, image.shape2.field(base.borrow(), 3, At(0, 0, 0))?.to_owned(), f0]) };
let mut s5 = { let base = s4.clone(); let f0 = V::concat(&[s1, "!"]); image.shape2.record([f0, image.shape2.field(base.borrow(), 1, At(0, 0, 0))?.to_owned(), image.shape2.field(base.borrow(), 2, At(0, 0, 0))?.to_owned(), image.shape2.field(base.borrow(), 3, At(0, 0, 0))?.to_owned(), image.shape2.field(base.borrow(), 4, At(0, 0, 0))?.to_owned()]) };
let mut s6 = { let base = s3.clone(); let f0 = V::int((7_i64)); let f1 = V::int(rt.add(s0, (2_i64), At(0, 20887, 20892))?); image.shape2.record([image.shape2.field(base.borrow(), 0, At(0, 0, 0))?.to_owned(), image.shape2.field(base.borrow(), 1, At(0, 0, 0))?.to_owned(), image.shape2.field(base.borrow(), 2, At(0, 0, 0))?.to_owned(), image.shape2.field(base.borrow(), 3, At(0, 0, 0))?.to_owned(), f1]) };
return Ok(V::list(vec![s3, s4, s5, s6]));
}

fn xsh_84_case_const_spread(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(84);
let mut s3 = { let base = image.constants[57].clone(); let f0 = V::str(s1); image.shape3.record([image.shape3.field(base.borrow(), 0, At(0, 0, 0))?.to_owned(), image.shape3.field(base.borrow(), 1, At(0, 0, 0))?.to_owned(), f0]) };
let mut s4 = { let base = s3.clone(); let f0 = V::int(s0); image.shape3.record([image.shape3.field(base.borrow(), 0, At(0, 0, 0))?.to_owned(), f0, image.shape3.field(base.borrow(), 2, At(0, 0, 0))?.to_owned()]) };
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
{ let item = match { let a0 = s3.borrow(); let a1 = { let a0 = s0; rt.enter_call(85); let result = xsh_85_pick_index(rt, image, a0); result }?; rt.list_get(a0, a1) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 21534, 21559))) }; rt.list_push(&mut s5, item); }
{ let item = match { let a1_value = { let a0 = s0; let a1 = s1; rt.enter_call(86); let result = xsh_86_pick_key(rt, image, a0, a1); result }?; let a1 = a1_value.text(); image.constants[63].borrow().text_entry(a1) } { Some(value) => value.to_owned(), None => V::int(rt.sub((0_i64), (1_i64), At(0, 21610, 21612))?) }; rt.list_push(&mut s5, item); }
{ let item = { let subject = { let result = { let a0 = image.constants[64].borrow(); let a1_value = { let a0 = s0; let a1 = s1; rt.enter_call(86); let result = xsh_86_pick_key(rt, image, a0, a1); result }?; let a1 = a1_value.text(); rt.text_map_get(a0, a1) }; rt.settle(result)? }; match subject.borrow().result_ok(false) { Some(value) => { let mut s6 = value; { V::int((s6.text().len() as i64)) } }, None => { { V::int(rt.sub((0_i64), (2_i64), At(0, 21700, 21702))?) } } } }; rt.list_push(&mut s5, item); }
{ let item = match { let a0 = s4.borrow(); let a1_value = { let a0 = s0; rt.enter_call(87); let result = xsh_87_pick_bytes(rt, image, a0); result }?; let a1 = a1_value.borrow(); let a2 = { let a0 = s0; rt.enter_call(85); let result = xsh_85_pick_index(rt, image, a0); result }?; rt.bytes_find(a0, a1, a2) } { None => V::int(rt.sub((0_i64), (3_i64), At(0, 21766, 21768))?), Some(value) => { let s10 = value; V::int(s10) } }; rt.list_push(&mut s5, item); }
{ let item = (if { let a0 = s4.borrow(); let a1_value = { let a0 = s0; rt.enter_call(87); let result = xsh_87_pick_bytes(rt, image, a0); result }?; let a1 = a1_value.borrow(); rt.bytes_starts_with(a0, a1) } { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); rt.list_push(&mut s5, item); }
{ let item = (if { let a0 = s4.borrow(); let a1_value = { let a0 = s0; rt.enter_call(87); let result = xsh_87_pick_bytes(rt, image, a0); result }?; let a1 = a1_value.borrow(); rt.bytes_ends_with(a0, a1) } { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); rt.list_push(&mut s5, item); }
{ let item = V::int((({ let a0 = s4.borrow(); rt.bytes_hex(a0) }).borrow().text().len() as i64)); rt.list_push(&mut s5, item); }
{ let item = V::int((({ let a0 = s1; let a1_value = { let a0 = s0; let a1 = s1; rt.enter_call(86); let result = xsh_86_pick_key(rt, image, a0, a1); result }?; let a1 = a1_value.text(); let a2 = "XY"; rt.text_replace(a0, a1, a2) }).borrow().text().len() as i64)); rt.list_push(&mut s5, item); }
{ let item = match { let a0 = s1; let a1_value = { let a0 = s0; let a1 = s1; rt.enter_call(86); let result = xsh_86_pick_key(rt, image, a0, a1); result }?; let a1 = a1_value.text(); let a2 = { let a0 = s0; rt.enter_call(85); let result = xsh_85_pick_index(rt, image, a0); result }?; rt.text_find(a0, a1, a2) } { None => V::int(rt.sub((0_i64), (4_i64), At(0, 22057, 22059))?), Some(value) => { let s17 = value; V::int(s17) } }; rt.list_push(&mut s5, item); }
return Ok::<V, Exit>(s5);
}

fn xsh_89_case_list_slice(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(89);
let mut s3 = (if (s0 < (0_i64)) { { image.constants[65].clone() } } else { { image.constants[66].clone() } });
let mut s4 = rt.slice_value(s3.borrow(), Some((1_i64)), Option::<i64>::None, At(0, 22306, 22316))?;
let mut s5 = rt.slice_value(s3.borrow(), Option::<i64>::None, Some((2_i64)), At(0, 22332, 22342))?;
let mut s6 = rt.slice_value(s3.borrow(), Some((1_i64)), Some((3_i64)), At(0, 22355, 22366))?;
let mut s7 = rt.slice_value(s3.borrow(), Some(rt.sub((0_i64), (2_i64), At(0, 22385, 22387))?), Option::<i64>::None, At(0, 22379, 22390))?;
let mut s8 = rt.slice_value((V::str(s1)).borrow(), Some((1_i64)), Option::<i64>::None, At(0, 22404, 22413))?;
let mut s9 = rt.slice_value(image.constants[66].borrow(), Some(s0), Some(rt.add(s0, (2_i64), At(0, 22444, 22449))?), At(0, 22428, 22450))?;
return Ok({ let mut items = Vec::with_capacity(10); let item = V::int(s4.borrow().list_int_count()); items.push(item); let item = V::int(s5.borrow().list_int_count()); items.push(item); let item = V::int(s6.borrow().list_int_count()); items.push(item); let item = V::int(s7.borrow().list_int_count()); items.push(item); let item = V::int((s8.text().len() as i64)); items.push(item); let item = V::int(s9.borrow().list_int_count()); items.push(item); let item = V::int(rt.list_int_at(s4.borrow(), (0_i64), At(0, 22536, 22547))?); items.push(item); let item = V::int(rt.list_int_at(s6.borrow(), (0_i64), At(0, 22549, 22555))?); items.push(item); let item = V::int(rt.list_int_at(s7.borrow(), (0_i64), At(0, 22557, 22563))?); items.push(item); let item = V::int(rt.list_int_at(s9.borrow(), (0_i64), At(0, 22565, 22573))?); items.push(item); V::list(items) });
}

fn xsh_90_case_bytes_loop_slice(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(90);
let len1 = (s1.len() as i64);
let mut s3 = image.constants[62].clone();
let mut s4 = (0_i64);
{ let bytes_value = rt.slice_value(s3.borrow(), Some(s0), Option::<i64>::None, At(0, 22782, 22791))?; let bytes = bytes_value.borrow(); for byte in bytes.bytes() { rt.poll(At(0, 22770, 22827))?; let mut s5 = *byte as i64; s4 = rt.add(rt.mul(s4, (31_i64), At(0, 22806, 22816))?, s5, At(0, 22806, 22823))?;
 } }
let mut s6 = (0_i64);
{ let bytes_value = rt.slice_value(s3.borrow(), Some((1_i64)), Some((3_i64)), At(0, 22855, 22865))?; let bytes = bytes_value.borrow(); for byte in bytes.bytes() { rt.poll(At(0, 22846, 22886))?; let mut s7 = *byte as i64; s6 = { let value = (1_i64); rt.add(s6, value, At(0, 22872, 22883))? };
 } }
let mut s8 = (if (s0 > (2_i64)) { { rt.slice_value(s3.borrow(), Some((2_i64)), Some((4_i64)), At(0, 22913, 22923))? } } else { { s3.clone() } });
let mut s9 = (0_i64);
{ let bytes = s8.borrow(); for byte in bytes.bytes() { rt.poll(At(0, 22965, 23032))?; let mut s10 = *byte as i64; s9 = { let value = rt.add(s10, len1, At(0, 23006, 23028))?; rt.add(s9, value, At(0, 22990, 23029))? };
 } }
let mut s11 = (0_i64);
{ let bytes_value = match rt.bytes_with(s3.borrow(), (1_i64), image.constants[67].borrow(), At(0, 23065, 23097)) { None => image.constants[68].clone(), Some(value) => { let s12 = value; s12.clone() } }; let bytes = bytes_value.borrow(); for byte in bytes.bytes() { rt.poll(At(0, 23053, 23143))?; let mut s13 = *byte as i64; s11 = rt.add(rt.mul(s11, (3_i64), At(0, 23121, 23132))?, s13, At(0, 23121, 23139))?;
 } }
return Ok(V::list(vec![V::int(s4), V::int(s6), V::int(s9), V::int(s11)]));
}

fn xsh_91_case_str_map(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(91);
let mut s3 = V::empty_map();
{ let key = s1; let value = V::bool(true); rt.text_map_store(&mut s3, key, value); }
{ let key = "fixed"; let value = V::bool((s0 > (1_i64))); rt.text_map_store(&mut s3, key, value); }
let mut s4 = (if rt.member((V::str(s1)).borrow(), s3.borrow(), At(0, 23387, 23401))? { { (1_i64) } } else { { (0_i64) } });
let mut s5 = (if rt.member(image.constants[69].borrow(), s3.borrow(), At(0, 23437, 23456))? { { (1_i64) } } else { { (0_i64) } });
let mut s6 = (if rt.member(image.constants[70].borrow(), s3.borrow(), At(0, 23491, 23508))? { { (1_i64) } } else { { (0_i64) } });
let mut s7 = V::empty_map();
{ let key = s1; let value = V::int(s0); rt.text_map_store(&mut s7, key, value); }
{ let key = "other"; let value = V::int(rt.add(s0, (1_i64), At(0, 23593, 23598))?); rt.text_map_store(&mut s7, key, value); }
let mut s8 = match s3.borrow().text_entry(s1) { Some(value) => value.bool(), None => false };
let mut s9 = match s7.borrow().text_entry(s1) { Some(value) => value.int(), None => rt.sub((0_i64), (1_i64), At(0, 23671, 23673))? };
let mut s10 = match s7.borrow().text_entry("other") { Some(value) => value.int(), None => rt.sub((0_i64), (1_i64), At(0, 23711, 23713))? };
let mut s11 = V::empty_map();
return Ok({ let mut items = Vec::with_capacity(10); let item = V::int(s4); items.push(item); let item = V::int(s5); items.push(item); let item = V::int(s6); items.push(item); let item = (if s8 { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); let item = V::int(s9); items.push(item); let item = V::int(s10); items.push(item); let item = V::int(s3.borrow().count()); items.push(item); let item = V::int(s7.borrow().count()); items.push(item); let item = (if (s3.borrow().count() == 0) { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); let item = (if (s11.borrow().count() == 0) { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); V::list(items) });
}

fn xsh_92_case_compound_stores(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(92);
let len1 = (s1.len() as i64);
let mut s3 = image.constants[71].clone();
{ let key = rt.rem(s0, (4_i64), At(0, 24108, 24113))?; let rhs = (5_i64); let old = rt.list_at(s3.borrow(), key, At(0, 24101, 24120))?.int(); let value = rt.add(old, rhs, At(0, 24101, 24120))?; rt.list_store(&mut s3, key, V::int(value), At(0, 24101, 24120))?; }
{ let key = (0_i64); let rhs = (1_i64); let old = rt.list_at(s3.borrow(), key, At(0, 24122, 24137))?.int(); let value = rt.sub(old, rhs, At(0, 24122, 24137))?; rt.list_store(&mut s3, key, V::int(value), At(0, 24122, 24137))?; }
{ let key = rt.rem(len1, (4_i64), At(0, 24146, 24165))?; let rhs = rt.mul(s0, (2_i64), At(0, 24170, 24175))?; let old = rt.list_at(s3.borrow(), key, At(0, 24139, 24176))?.int(); let value = rt.add(old, rhs, At(0, 24139, 24176))?; rt.list_store(&mut s3, key, V::int(value), At(0, 24139, 24176))?; }
let mut s4 = image.constants[72].clone();
{ let key = rt.rem(s0, (2_i64), At(0, 24227, 24232))?; let item = V::int(rt.add(s0, (7_i64), At(0, 24238, 24243))?); rt.list_row_push(&mut s4, key, item, At(0, 24220, 24245))?; }
{ let key = (0_i64); let rhs = image.constants[73].clone(); rt.list_row_extend(&mut s4, key, &rhs, At(0, 24247, 24267))?; }
{ let key = (1_i64); let item = V::int(len1); rt.list_row_push(&mut s4, key, item, At(0, 24269, 24300))?; }
return Ok({ let mut items = Vec::with_capacity(9); let item = V::int(rt.list_int_at(s3.borrow(), (0_i64), At(0, 24303, 24312))?); items.push(item); let item = V::int(rt.list_int_at(s3.borrow(), (1_i64), At(0, 24314, 24323))?); items.push(item); let item = V::int(rt.list_int_at(s3.borrow(), (2_i64), At(0, 24325, 24334))?); items.push(item); let item = V::int(rt.list_int_at(s3.borrow(), (3_i64), At(0, 24336, 24345))?); items.push(item); let item = V::int(rt.list_at(s4.borrow(), (0_i64), At(0, 24347, 24356))?.list_int_count()); items.push(item); let item = V::int(rt.list_at(s4.borrow(), (1_i64), At(0, 24364, 24373))?.list_int_count()); items.push(item); let item = V::int(rt.list_int_at(rt.list_at(s4.borrow(), rt.rem(s0, (2_i64), At(0, 24388, 24393))?, At(0, 24381, 24394))?, (0_i64), At(0, 24381, 24397))?); items.push(item); let item = V::int(rt.add(rt.list_int_at(rt.list_at(s4.borrow(), (0_i64), At(0, 24399, 24408))?, (0_i64), At(0, 24399, 24411))?, rt.list_int_at(rt.list_at(s4.borrow(), (0_i64), At(0, 24414, 24423))?, (1_i64), At(0, 24414, 24426))?, At(0, 24399, 24426))?); items.push(item); let item = V::int(rt.list_int_at(rt.list_at(s4.borrow(), (1_i64), At(0, 24428, 24437))?, rt.sub(rt.list_at(s4.borrow(), (1_i64), At(0, 24438, 24447))?.list_int_count(), (1_i64), At(0, 24438, 24457))?, At(0, 24428, 24458))?); items.push(item); V::list(items) });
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
let mut s13 = match present(rt.parse_int_decimal_result(s1, At(0, 25040, 25064))) { Some(value) => value.borrow().int(), None => rt.sub((0_i64), (1_i64), At(0, 25068, 25070))? };
let mut s14 = match present(rt.parse_int_decimal_result("42", At(0, 25086, 25110))) { Some(value) => value.borrow().int(), None => rt.sub((0_i64), (1_i64), At(0, 25114, 25116))? };
let mut s16 = { let subject = { let a0 = "ab"; let a1 = s0; rt.text_repeat(a0, a1) }; match subject.borrow().result_ok(false) { Some(value) => { let mut s15 = value; { (s15.text().len() as i64) } }, None => { { rt.sub((0_i64), (1_i64), At(0, 25187, 25189))? } } } };
let mut s17 = match { let a0 = " "; let a1 = s0; present(rt.text_repeat(a0, a1)) } { Some(value) => value, None => image.constants[24].clone() };
let mut s18 = match { let a0 = image.constants[77].borrow(); let a1 = s0; present(rt.bytes_repeat(a0, a1)) } { Some(value) => value, None => image.constants[68].clone() };
let mut s19 = (match { let a0 = image.constants[77].borrow(); let a1 = s0; rt.bytes_repeat_exit(a0, a1) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 25277, 25294))) }).borrow().bytes_count();
return Ok::<V, Exit>({ let mut items = Vec::with_capacity(20); let item = V::int((s3.text().len() as i64)); items.push(item); let item = V::int((s4.text().len() as i64)); items.push(item); let item = V::int((s5.text().len() as i64)); items.push(item); let item = V::int((s6.text().len() as i64)); items.push(item); let item = V::int(s7.borrow().list_count()); items.push(item); let item = V::int(s8.borrow().list_count()); items.push(item); let item = V::int(s9.borrow().list_count()); items.push(item); let item = V::int((rt.list_at(s9.borrow(), (0_i64), At(0, 25432, 25439))?.text().len() as i64)); items.push(item); let item = (if image.shape8.field(s11.borrow(), 1, At(0, 25455, 25469))?.bool() { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); let item = V::int(image.shape8.field(s11.borrow(), 0, At(0, 25488, 25501))?.int()); items.push(item); let item = V::int(image.shape8.field(s11.borrow(), 3, At(0, 25503, 25516))?.int()); items.push(item); let item = V::int(image.shape8.field(s11.borrow(), 2, At(0, 25518, 25531))?.int()); items.push(item); let item = V::int(image.shape8.field(s11.borrow(), 4, At(0, 25533, 25547))?.int()); items.push(item); let item = (if image.shape8.field(s12.borrow(), 1, At(0, 25552, 25562))?.bool() { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); let item = V::int(s13); items.push(item); let item = V::int(s14); items.push(item); let item = V::int(s16); items.push(item); let item = V::int((s17.text().len() as i64)); items.push(item); let item = V::int(s18.borrow().bytes_count()); items.push(item); let item = V::int(s19); items.push(item); V::list(items) });
}

fn xsh_94_pick_rel(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>, s1: i64) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(94);
{ let list = s0; let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(0, 25736, 25791))?; position += 1; let mut s3 = value; if (image.shape9.field(s3, 0, At(0, 25773, 25784))?.int() >= s1) { return Ok(s3.to_owned());
 }
 } }
return Ok(V::null());
}

fn xsh_95_case_utf8_nullmatch(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(95);
let mut s3 = V::bytes(s1.as_bytes());
let mut s5 = { let subject = { let a0 = s3.borrow(); rt.bytes_utf8(a0) }; match subject.borrow().result_ok(false) { Some(value) => { let mut s4 = value; { (s4.text().len() as i64) } }, None => { { rt.sub((0_i64), (1_i64), At(0, 26083, 26085))? } } } };
let mut s6 = count_chars((match { let a0 = s3.borrow(); rt.bytes_utf8_result(a0) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 26105, 26115))) }).borrow().text());
let mut s7 = match rt.bytes_from_ints((V::list(vec![V::int((255_i64)), V::int((254_i64)), V::int(rt.rem(s0, (128_i64), At(0, 26170, 26177))?)])).borrow(), At(0, 26143, 26179)) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 26143, 26180))) };
let mut s9 = { let subject = { let a0 = s7.borrow(); rt.bytes_utf8(a0) }; match subject.borrow().result_ok(false) { Some(value) => { let mut s8 = value; { (s8.text().len() as i64) } }, None => { { rt.sub((0_i64), (2_i64), At(0, 26248, 26250))? } } } };
let mut s10 = match { let a0 = s7.borrow(); rt.bytes_utf8_result(a0) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[1].clone() } };
let mut s11 = (({ let a0 = s7.borrow(); rt.bytes_decode_lossy(a0) }).borrow().text().len() as i64);
let mut s12 = image.constants[78].clone();
let mut s13 = { let a0 = s12.borrow(); let a1 = s0; rt.enter_call(94); let result = xsh_94_pick_rel(rt, image, a0, a1); result }?;
let mut s15 = (if s13.borrow().is_null() { { rt.sub((0_i64), (3_i64), At(0, 26472, 26474))? } } else { { { let base = { let s14 = s13.clone(); s14.clone() }; let element = image.shape9.field(base.borrow(), 1, At(0, 26484, 26525))?.int(); element } } });
let mut s16 = { let a0 = image.constants[79].borrow(); let a1 = (1_i64); rt.enter_call(94); let result = xsh_94_pick_rel(rt, image, a0, a1); result }?;
let mut s18 = (if s16.borrow().is_null() { { rt.sub((0_i64), (4_i64), At(0, 26611, 26613))? } } else { { { let base = { let s17 = s16.clone(); s17.clone() }; let element = image.shape9.field(base.borrow(), 1, At(0, 26623, 26662))?.int(); element } } });
return Ok::<V, Exit>({ let mut items = Vec::with_capacity(7); let item = V::int(s5); items.push(item); let item = V::int(s6); items.push(item); let item = V::int(s9); items.push(item); let item = V::int((s10.text().len() as i64)); items.push(item); let item = V::int(s11); items.push(item); let item = V::int(s15); items.push(item); let item = V::int(s18); items.push(item); V::list(items) });
}

fn xsh_96_case_pipelines(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(96);
let len1 = (s1.len() as i64);
let mut s3 = V::list(vec![{ let f0 = image.constants[80].clone(); let f1 = V::int((2_i64)); image.shape10.record([f1, f0]) }, { let f0 = image.constants[81].clone(); let f1 = V::int((1_i64)); image.shape10.record([f1, f0]) }, { let f0 = image.constants[82].clone(); let f1 = V::int(s0); image.shape10.record([f1, f0]) }]);
let mut s5 = { let mut pipeline = s3.clone(); pipeline = { let input = pipeline; let mut pairs: Vec<(V, V)> = Vec::new(); let mut position = 0_i64; let count = input.borrow().list_count(); while position < count { rt.poll(At(0, 26998, 27017))?; let value = input.borrow().get(position).expect("index in list"); let mut s4 = value.to_owned(); let key = V::int(image.shape10.field(s4.borrow(), 0, At(0, 27014, 27017))?.int()); pairs.push((key, value.to_owned())); position += 1; } rt.sort_pairs(&mut pairs, false, At(0, 26998, 27017))? }; pipeline };
let mut s7 = { let mut pipeline = s5.clone(); pipeline = { let input = pipeline; let mut pairs: Vec<(V, V)> = Vec::new(); let mut position = 0_i64; let count = input.borrow().list_count(); while position < count { rt.poll(At(0, 27032, 27056))?; let value = input.borrow().get(position).expect("index in list"); let mut s6 = value.to_owned(); let key = image.shape10.field(s6.borrow(), 1, At(0, 27051, 27056))?.to_owned(); pairs.push((key, value.to_owned())); position += 1; } rt.sort_pairs(&mut pairs, false, At(0, 27032, 27056))? }; pipeline };
let mut s8 = { let mut pipeline = image.constants[83].clone(); pipeline = { let input = pipeline; let mut pairs: Vec<(V, V)> = Vec::new(); let mut position = 0_i64; let count = input.borrow().list_count(); while position < count { rt.poll(At(0, 27071, 27090))?; let value = input.borrow().get(position).expect("index in list").to_owned(); pairs.push((value.to_owned(), value)); position += 1; } rt.sort_pairs(&mut pairs, false, At(0, 27071, 27090))? }; pipeline };
let mut s10 = { let mut pipeline = s3.clone(); pipeline = { let input = pipeline; let mut out = Vec::new(); let mut position = 0_i64; let count = input.borrow().list_count(); while position < count { rt.poll(At(0, 27104, 27126))?; let value = input.borrow().get(position).expect("index in list"); let mut s9 = value.to_owned(); if (image.shape10.field(s9.borrow(), 0, At(0, 27118, 27121))?.int() >= (2_i64)) { out.push(value.to_owned()); } position += 1; } V::list(out) }; pipeline };
let mut s12 = { let mut pipeline = image.constants[84].clone(); pipeline = { let input = pipeline; let mut pairs: Vec<(V, V)> = Vec::new(); let mut position = 0_i64; let count = input.borrow().list_count(); while position < count { rt.poll(At(0, 27143, 27190))?; let value = input.borrow().get(position).expect("index in list"); let mut s11 = value.int(); let key = V::int(image.shape10.field(rt.list_at(s3.borrow(), s11, At(0, 27174, 27185))?, 0, At(0, 27174, 27188))?.int()); pairs.push((key, value.to_owned())); position += 1; } rt.sort_pairs(&mut pairs, false, At(0, 27143, 27190))? }; pipeline };
let mut s14 = { let mut pipeline = image.constants[85].clone(); pipeline = { let input = pipeline; let mut out = Vec::new(); let mut position = 0_i64; let count = input.borrow().list_count(); while position < count { rt.poll(At(0, 27207, 27244))?; let value = input.borrow().get(position).expect("index in list"); let mut s13 = value.int(); if (s13 > (1_i64)) { out.push(value.to_owned()); } position += 1; } V::list(out) }; pipeline = { let input = pipeline; let mut pairs: Vec<(V, V)> = Vec::new(); let mut position = 0_i64; let count = input.borrow().list_count(); while position < count { rt.poll(At(0, 27207, 27244))?; let value = input.borrow().get(position).expect("index in list").to_owned(); pairs.push((value.to_owned(), value)); position += 1; } rt.sort_pairs(&mut pairs, false, At(0, 27207, 27244))? }; pipeline };
return Ok({ let mut items = Vec::with_capacity(14); let item = V::int(image.shape10.field(rt.list_at(s5.borrow(), (0_i64), At(0, 27248, 27258))?, 0, At(0, 27248, 27261))?.int()); items.push(item); let item = V::int(image.shape10.field(rt.list_at(s5.borrow(), (2_i64), At(0, 27263, 27273))?, 0, At(0, 27263, 27276))?.int()); items.push(item); let item = V::int(image.shape10.field(rt.list_at(s7.borrow(), (0_i64), At(0, 27278, 27286))?, 0, At(0, 27278, 27289))?.int()); items.push(item); let item = V::int(image.shape10.field(rt.list_at(s7.borrow(), (2_i64), At(0, 27291, 27299))?, 0, At(0, 27291, 27302))?.int()); items.push(item); let item = V::int(rt.list_int_at(s8.borrow(), (0_i64), At(0, 27304, 27312))?); items.push(item); let item = V::int(rt.list_int_at(s8.borrow(), (2_i64), At(0, 27314, 27322))?); items.push(item); let item = V::int(s10.borrow().list_count()); items.push(item); let item = V::int((image.shape10.field(rt.list_at(s10.borrow(), (0_i64), At(0, 27336, 27343))?, 1, At(0, 27336, 27348))?.text().len() as i64)); items.push(item); let item = V::int(rt.list_int_at(s12.borrow(), (0_i64), At(0, 27361, 27371))?); items.push(item); let item = V::int(rt.list_int_at(s12.borrow(), (1_i64), At(0, 27373, 27383))?); items.push(item); let item = V::int(rt.list_int_at(s12.borrow(), (2_i64), At(0, 27385, 27395))?); items.push(item); let item = V::int(rt.list_int_at(s14.borrow(), (0_i64), At(0, 27397, 27407))?); items.push(item); let item = V::int(s14.borrow().list_int_count()); items.push(item); let item = V::int(len1); items.push(item); V::list(items) });
}

fn xsh_97_problem_of(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(97);
if (s0 < (0_i64)) { return Err::<i64, Exit>(raise("Problem", "Problem", "Small", vec![("value", V::int(rt.sub((0_i64), s0, At(0, 27614, 27616))?)), ("message", image.constants[86].clone())]));
 } else if (s0 > (10_i64)) { return Err::<i64, Exit>(raise("Problem", "Problem", "Big", vec![("value", V::int(s0)), ("message", image.constants[37].clone())]));
 } else if (s0 == (5_i64)) { return Err::<i64, Exit>(raise("Problem", "Problem", "Plain", vec![("message", image.constants[87].clone())]));
 } else { return Ok::<i64, Exit>(rt.mul(s0, (2_i64), At(0, 27746, 27751))?);
 }
unreachable!("a body without a value")
}

fn xsh_98_problem_size(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(98);
return Ok({ let subject = s0.to_owned(); if subject.borrow().error_is("Problem", "Small") && subject.borrow().error_field("value").is_some() && subject.borrow().error_field("message").is_some() { let field2 = subject.borrow().error_field("value").expect("a checked error field"); let mut s2 = field2.borrow().int(); let field3 = subject.borrow().error_field("message").expect("a checked error field"); let mut s3 = field3; { rt.add(s2, (s3.text().len() as i64), At(0, 27877, 27901))? } } else if subject.borrow().error_is("Problem", "Big") && subject.borrow().error_field("value").is_some() && subject.borrow().error_field("message").is_some() { let field4 = subject.borrow().error_field("value").expect("a checked error field"); let mut s4 = field4.borrow().int(); let field5 = subject.borrow().error_field("message").expect("a checked error field"); let mut s5 = field5; { rt.add(rt.mul(s4, (10_i64), At(0, 27956, 27966))?, (s5.text().len() as i64), At(0, 27956, 27985))? } } else { { rt.sub((0_i64), (1_i64), At(0, 27998, 28000))? } } });
}

fn xsh_99_problem_result_size(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(99);
return Ok({ let subject = s0.to_owned(); if let Some(value) = subject.borrow().result_ok(false) { let mut s2 = value.borrow().int(); { s2 } } else if let Some(value) = subject.borrow().result_err(false) && value.borrow().error_is("Problem", "Small") && value.borrow().error_field("value").is_some() { let field3 = value.borrow().error_field("value").expect("a checked error field"); let mut s3 = field3.borrow().int(); { rt.mul(s3, (3_i64), At(0, 28150, 28159))? } } else if let Some(value) = subject.borrow().result_err(false) && value.borrow().error_is("Problem", "Big") && value.borrow().error_field("value").is_some() { let field4 = value.borrow().error_field("value").expect("a checked error field"); let mut s4 = field4.borrow().int(); { rt.mul(s4, (2_i64), At(0, 28196, 28205))? } } else if subject.borrow().result_err(false).is_some() { { rt.sub((0_i64), (7_i64), At(0, 28220, 28222))? } } else { unreachable!("a match that names every variant") } });
}

fn xsh_100_problem_text(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(100);
let mut s3 = { let base = s0.to_owned(); let element = rt.error_value_field(base.borrow(), "message", At(0, 28303, 28318))?.to_owned(); element };
let mut s4 = { let mut text = String::new(); text.push_str(({ let base = s0.to_owned(); let element = rt.error_value_field(base.borrow(), "message", At(0, 28336, 28351))?.to_owned(); element }).borrow().text()); text.push_str(s1); V::string(text) };
return Ok(rt.add((s3.text().len() as i64), (s4.text().len() as i64), At(0, 28363, 28400))?);
}

fn xsh_101_case_error_patterns(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(101);
let mut s5 = { let s3 = rt.add(s0, (1_i64), At(0, 28630, 28635))?; { let s4 = V::str(s1); error_value("Problem", "Problem", "Small", vec![("value", V::int(s3)), ("message", s4.clone())]) } };
let mut s8 = { let s6 = s0; { let s7 = image.constants[80].clone(); error_value("Problem", "Problem", "Big", vec![("value", V::int(s6)), ("message", s7.clone())]) } };
let mut s9 = error_value("Problem", "Problem", "Plain", vec![("message", image.constants[88].clone())]);
let mut s10 = { let result = Err::<V, Exit>(raise("Problem", "Problem", "Small", vec![("value", V::int(rt.add(s0, (2_i64), At(0, 28791, 28796))?)), ("message", image.constants[89].clone())])); rt.settle(result)? };
return Ok({ let mut items = Vec::with_capacity(10); let item = V::int({ let a0 = s5.borrow(); rt.enter_call(98); let result = xsh_98_problem_size(rt, image, a0); result }?); items.push(item); let item = V::int({ let a0 = s8.borrow(); rt.enter_call(98); let result = xsh_98_problem_size(rt, image, a0); result }?); items.push(item); let item = V::int({ let a0 = s9.borrow(); rt.enter_call(98); let result = xsh_98_problem_size(rt, image, a0); result }?); items.push(item); let item = V::int({ let a0 = { let result = { let a0 = s0; rt.enter_call(97); let result = xsh_97_problem_of(rt, image, a0); result.map_err(|exit| rt.left(exit, 97, At(0, 28897, 28910))) }.map(V::int); rt.settle(result)? }; rt.enter_call(99); let result = xsh_99_problem_result_size(rt, image, a0.borrow()); result }?); items.push(item); let item = V::int({ let a0 = { let result = { let a0 = rt.add(s0, (100_i64), At(0, 28944, 28951))?; rt.enter_call(97); let result = xsh_97_problem_of(rt, image, a0); result.map_err(|exit| rt.left(exit, 97, At(0, 28933, 28952))) }.map(V::int); rt.settle(result)? }; rt.enter_call(99); let result = xsh_99_problem_result_size(rt, image, a0.borrow()); result }?); items.push(item); let item = V::int({ let a0 = { let result = { let a0 = (5_i64); rt.enter_call(97); let result = xsh_97_problem_of(rt, image, a0); result.map_err(|exit| rt.left(exit, 97, At(0, 28975, 28988))) }.map(V::int); rt.settle(result)? }; rt.enter_call(99); let result = xsh_99_problem_result_size(rt, image, a0.borrow()); result }?); items.push(item); let item = V::int({ let a0 = { let result = Ok::<V, Exit>(V::int(s0)); rt.settle(result)? }; rt.enter_call(99); let result = xsh_99_problem_result_size(rt, image, a0.borrow()); result }?); items.push(item); let item = V::int({ let a0 = s10.borrow(); rt.enter_call(99); let result = xsh_99_problem_result_size(rt, image, a0); result }?); items.push(item); let item = V::int({ let a0 = s5.borrow(); let a1 = "!"; rt.enter_call(100); let result = xsh_100_problem_text(rt, image, a0, a1); result }?); items.push(item); let item = V::int({ let a0 = s8.borrow(); let a1 = ""; rt.enter_call(100); let result = xsh_100_problem_text(rt, image, a0, a1); result }?); items.push(item); V::list(items) });
}

fn xsh_102_case_path_stores(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(102);
let mut s3 = V::list(vec![{ let f0 = V::int((1_i64)); let f1 = V::str(s1); let f2 = V::empty_list(); image.shape11.record([f2, f1, f0]) }, { let f0 = V::int((2_i64)); let f1 = image.constants[80].clone(); let f2 = image.constants[90].clone(); image.shape11.record([f2, f1, f0]) }]);
{ let key = (1_i64); let value = V::int(rt.add(s0, (10_i64), At(0, 29394, 29400))?); image.shape11.element_store(&mut s3, key, 2, value, At(0, 29377, 29401))?; }
{ let key = (0_i64); let rhs = (1_i64); let mut record = rt.list_at(s3.borrow(), key, At(0, 29403, 29423))?.to_owned(); let old = image.shape11.field(record.borrow(), 2, At(0, 29403, 29423))?.int(); let value = rt.add(old, rhs, At(0, 29403, 29423))?; image.shape11.store(&mut record, 2, V::int(value), At(0, 29403, 29423))?; rt.list_store(&mut s3, key, record, At(0, 29403, 29423))?; }
{ let key = (0_i64); let value = { let mut text = String::new(); text.push_str(s1); text.push_str("!"); V::string(text) }; image.shape11.element_store(&mut s3, key, 1, value, At(0, 29425, 29452))?; }
{ let key = rt.rem(s0, (2_i64), At(0, 29460, 29465))?; let item = V::int(s0); image.shape11.element_push(&mut s3, key, 0, item, At(0, 29454, 29480))?; }
{ let key = (1_i64); let rhs = image.constants[91].clone(); image.shape11.element_extend(&mut s3, key, 0, &rhs, At(0, 29482, 29507))?; }
let mut s4 = image.constants[92].clone();
{ let outer = (0_i64); let inner = (1_i64); let value = V::bool(true); rt.list_row_store(&mut s4, outer, inner, value, At(0, 29554, 29572))?; }
{ let outer = (1_i64); let inner = (1_i64); let value = V::bool(false); rt.list_row_store(&mut s4, outer, inner, value, At(0, 29574, 29593))?; }
return Ok({ let mut items = Vec::with_capacity(8); let item = V::int(image.shape11.field(rt.list_at(s3.borrow(), (0_i64), At(0, 29596, 29604))?, 2, At(0, 29596, 29610))?.int()); items.push(item); let item = V::int(image.shape11.field(rt.list_at(s3.borrow(), (1_i64), At(0, 29612, 29620))?, 2, At(0, 29612, 29626))?.int()); items.push(item); let item = V::int((image.shape11.field(rt.list_at(s3.borrow(), (0_i64), At(0, 29628, 29636))?, 1, At(0, 29628, 29641))?.text().len() as i64)); items.push(item); let item = V::int((image.shape11.field(rt.list_at(s3.borrow(), (1_i64), At(0, 29654, 29662))?, 1, At(0, 29654, 29667))?.text().len() as i64)); items.push(item); let item = V::int(image.shape11.field(rt.list_at(s3.borrow(), (0_i64), At(0, 29680, 29688))?, 0, At(0, 29680, 29694))?.list_int_count()); items.push(item); let item = V::int(image.shape11.field(rt.list_at(s3.borrow(), (1_i64), At(0, 29702, 29710))?, 0, At(0, 29702, 29716))?.list_int_count()); items.push(item); let item = (if rt.list_at(rt.list_at(s4.borrow(), (0_i64), At(0, 29727, 29734))?, (1_i64), At(0, 29727, 29737))?.bool() { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); let item = (if rt.list_at(rt.list_at(s4.borrow(), (1_i64), At(0, 29759, 29766))?, (1_i64), At(0, 29759, 29769))?.bool() { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); V::list(items) });
}

fn xsh_103_tag_name(rt: &mut Runtime<'_>, image: &Image, s0: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(103);
return Ok({ let subject = V::str(s0); match subject.borrow().text() { "b" => { image.constants[93].clone() }, "c" => { image.constants[94].clone() }, "x" => { image.constants[95].clone() }, _ => { image.constants[24].clone() } } });
}

fn xsh_104_code_of(rt: &mut Runtime<'_>, image: &Image, s0: &str, s1: i64) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(104);
return Ok({ let subject = V::str(s0); match subject.borrow().text() { "big" => { rt.mul(s1, (10_i64), At(0, 30084, 30090))? }, "five" => { rt.sub((0_i64), (5_i64), At(0, 30105, 30107))? }, "small" => { s1 }, _ => { rt.sub((0_i64), (1_i64), At(0, 30120, 30122))? } } });
}

fn xsh_105_case_str_match(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(105);
let mut s3 = { let a0 = rt.slice_value((V::str(s1)).borrow(), Some((0_i64)), Some((1_i64)), At(0, 30206, 30216))?; rt.enter_call(103); let result = xsh_103_tag_name(rt, image, a0.text()); result }?;
let mut s4 = { let subject = V::str(s1); match subject.borrow().text() { "ab" => { (1_i64) }, "xyz" => { (2_i64) }, _ => { (3_i64) } } };
let mut s5 = (0_i64);
{ let list = rt.split(s1, ","); let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(0, 30298, 30435))?; position += 1; let mut s6 = value; { let subject = s6.to_owned(); match subject.borrow().text() { "a" => { s5 = { let value = s0; rt.add(s5, value, At(0, 30360, 30371))? };
 }, "b" => { s5 = { let value = rt.mul(s0, (2_i64), At(0, 30393, 30398))?; rt.add(s5, value, At(0, 30384, 30399))? };
 }, _ => { s5 = { let value = (100_i64); rt.add(s5, value, At(0, 30413, 30426))? };
 } } }
 } }
return Ok({ let mut items = Vec::with_capacity(7); let item = V::int((s3.text().len() as i64)); items.push(item); let item = V::int(s4); items.push(item); let item = V::int(s5); items.push(item); let item = V::int({ let a0 = "big"; let a1 = s0; rt.enter_call(104); let result = xsh_104_code_of(rt, image, a0, a1); result }?); items.push(item); let item = V::int({ let a0 = "five"; let a1 = s0; rt.enter_call(104); let result = xsh_104_code_of(rt, image, a0, a1); result }?); items.push(item); let item = V::int({ let a0 = s1; let a1 = s0; rt.enter_call(104); let result = xsh_104_code_of(rt, image, a0, a1); result }?); items.push(item); let item = V::int((({ let a0 = rt.slice_value((V::str(s1)).borrow(), Some((0_i64)), Some((1_i64)), At(0, 30536, 30546))?; rt.enter_call(103); let result = xsh_103_tag_name(rt, image, a0.text()); result }?).borrow().text().len() as i64)); items.push(item); V::list(items) });
}

fn xsh_106_find_limit(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: i64) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(106);
let mut s3 = (0_i64);
let mut s4 = (0_i64);
loop { rt.poll(At(0, 30710, 30826))?; s4 = { let value = (1_i64); rt.add(s4, value, At(0, 30721, 30731))? };
if (rt.rem(s4, (3_i64), At(0, 30749, 30757))? == (0_i64)) { continue;
 }
s3 = { let value = s4; rt.add(s3, value, At(0, 30767, 30781))? };
if ((s3 > s0) || (s4 >= s1)) { break;
 }
 }
return Ok(rt.add(s3, s4, At(0, 30829, 30841))?);
}

fn xsh_107_count_bytes(rt: &mut Runtime<'_>, image: &Image, s0: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(107);
let mut s2 = (0_i64);
let mut s3 = (0_i64);
loop { rt.poll(At(0, 30916, 31042))?; let mut s4 = V::optional(byte_at(s0, s3));
if s4.borrow().is_null() { break;
 }
s3 = { let value = (1_i64); rt.add(s3, value, At(0, 30986, 30997))? };
if ((s4.clone()).borrow().int() == (32_i64)) { continue;
 }
s2 = { let value = (1_i64); rt.add(s2, value, At(0, 31028, 31039))? };
 }
return Ok(rt.add(rt.mul(s2, (100_i64), At(0, 31045, 31056))?, s3, At(0, 31045, 31064))?);
}

fn xsh_108_early(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(108);
let mut s2 = (0_i64);
let mut s3 = (0_i64);
loop { rt.poll(At(0, 31138, 31302))?; s2 = { let value = rt.add(s0, (1_i64), At(0, 31158, 31163))?; rt.add(s2, value, At(0, 31149, 31164))? };
s3 = { let value = (1_i64); rt.add(s3, value, At(0, 31168, 31179))? };
if (s2 > (7_i64)) { return Ok::<i64, Exit>(rt.add(s2, s3, At(0, 31193, 31206))?);
 }
if (s3 > (100_i64)) { return Err::<i64, Exit>({ let s4 = image.constants[96].clone(); { let s5 = s3; raise("Case", "Case", "Failed", vec![("message", s4), ("code", V::int(s5))]) } });
 }
 }
unreachable!("a body without a value")
}

fn xsh_109_case_loops(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(109);
return Ok(V::list(vec![V::int({ let a0 = s0; let a1 = (10_i64); rt.enter_call(106); let result = xsh_106_find_limit(rt, image, a0, a1); result }?), V::int({ let a0 = s1; rt.enter_call(107); let result = xsh_107_count_bytes(rt, image, a0); result }?), match { let a0 = s0; rt.enter_call(108); let result = xsh_108_early(rt, image, a0); result.map_err(|exit| rt.left(exit, 108, At(0, 31397, 31405))) }.map(V::int) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; V::int(rt.sub((0_i64), (1_i64), At(0, 31409, 31411))?) } }]));
}

fn xsh_110_case_list_concat(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(110);
let mut s3 = V::list(vec![V::int(s0), V::int(rt.add(s0, (1_i64), At(0, 31570, 31575))?)]);
let mut s4 = { let mut items: Vec<i64> = Vec::new(); { let start = (0_i64); let end = (3_i64); let range = rt.range(start, end, At(0, 31604, 31612))?; for _ in range { rt.poll(At(0, 31595, 31612))?; let item = V::int(rt.sub((0_i64), s0, At(0, 31592, 31594))?); items.push(item.borrow().int()); } } rt.int_list(items) };
let mut s5 = rt.list_concat(s3.clone(), s4.borrow());
let mut s6 = V::list(vec![V::int(rt.mul(s0, (2_i64), At(0, 31657, 31662))?)]);
let mut s7 = rt.list_concat(s6.clone(), s5.borrow());
let mut s8 = image.constants[97].clone();
{ let list = V::list(vec![V::str(s1), image.constants[80].clone()]); let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(0, 31716, 31791))?; position += 1; let mut s9 = value; let mut s10 = V::list(vec![{ let a0 = s9.text(); rt.text_upper(a0) }]);
s8 = rt.list_concat(s10.clone(), s8.borrow());
 } }
let mut s11 = (if (s0 > (1_i64)) { { s5.clone() } } else { { V::null() } });
let mut s12 = image.constants[98].clone();
let mut s14 = match present(s11.clone()) { None => { let mut items: Vec<i64> = Vec::new(); { let start = (0_i64); let end = (2_i64); let range = rt.range(start, end, At(0, 31911, 31919))?; for _ in range { rt.poll(At(0, 31902, 31919))?; let item = V::int(rt.sub((0_i64), (1_i64), At(0, 31899, 31901))?); items.push(item.borrow().int()); } } rt.int_list(items) }, Some(value) => { let s13 = value; s13.clone() } };
let mut s15 = rt.list_concat(s14.clone(), s12.borrow());
return Ok({ let mut items = Vec::with_capacity(8); let item = V::int(s5.borrow().list_int_count()); items.push(item); let item = V::int(rt.list_int_at(s7.borrow(), (0_i64), At(0, 31965, 31974))?); items.push(item); let item = V::int(rt.list_int_at(s7.borrow(), (1_i64), At(0, 31976, 31985))?); items.push(item); let item = V::int((rt.list_at(s8.borrow(), (0_i64), At(0, 31987, 31995))?.text().len() as i64)); items.push(item); let item = V::int((rt.list_at(s8.borrow(), (2_i64), At(0, 32008, 32016))?.text().len() as i64)); items.push(item); let item = V::int(s15.borrow().list_int_count()); items.push(item); let item = V::int(rt.list_int_at(s15.borrow(), (0_i64), At(0, 32043, 32052))?); items.push(item); let item = V::int(rt.from_end(s15.borrow(), 1, At(0, 32054, 32064))?.int()); items.push(item); V::list(items) });
}

fn xsh_111_case_const_tags(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(111);
let len1 = (s1.len() as i64);
let mut s3 = (if (s0 > (0_i64)) { { image.constants[99].clone() } } else { { rt.list_at(image.constants[100].borrow(), rt.rem(len1, (2_i64), At(0, 32189, 32208))?, At(0, 32177, 32209))?.to_owned() } });
let mut s4 = (if same(s3.borrow(), image.constants[101].borrow()) { { image.constants[11].clone() } } else { { image.constants[102].clone() } });
return Ok(V::list(vec![{ let a0 = image.constants[103].borrow(); rt.enter_call(27); let result = xsh_27_size_name(rt, image, a0); result }?, { let a0 = s3.borrow(); rt.enter_call(27); let result = xsh_27_size_name(rt, image, a0); result }?, s4]));
}

fn xsh_112_byte_shift(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: i64) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(112);
return Ok((rt.word_shr(s0, rt.mul(s1, (8_i64), At(0, 32398, 32407))?, At(0, 32383, 32408))? & (255_i64)));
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
let mut s4 = match { let a0 = { let mut items: Vec<i64> = Vec::new(); { let start = (0_i64); let end = (4_i64); let range = rt.range(start, end, At(0, 32717, 32725))?; for value in range { rt.poll(At(0, 32704, 32725))?; let mut s3 = value; let item = V::int({ let a0 = s0; let a1 = s3; rt.enter_call(112); let result = xsh_112_byte_shift(rt, image, a0, a1); result }?); items.push(item.borrow().int()); } } rt.int_list(items) }; rt.bytes_from_ints(a0.borrow(), At(0, 32666, 32727)) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[68].clone() } };
let mut s6 = { let a0 = { let mut items = Vec::new(); { let start = (0_i64); let end = (2_i64); let range = rt.range(start, end, At(0, 32813, 32821))?; for value in range { rt.poll(At(0, 32800, 32821))?; let mut s5 = value; let item = match rt.bytes_pack_le(rt.add(s0, s5, At(0, 32778, 32787))?, (2_i64), At(0, 32764, 32791)) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[104].clone() } }; items.push(item); } } V::list(items) }; rt.bytes_concat(a0.borrow(), At(0, 32750, 32823))? };
let mut s7 = match { let a0 = { let left = { let a0 = s0; rt.enter_call(113); let result = xsh_113_byte_width(rt, image, a0); result }?; let right = (1_i64); rt.add(left, right, At(0, 32850, 32867))? }; rt.bytes_zero(a0, At(0, 32839, 32868)) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 32839, 32869))) };
let mut s9 = match { let a0 = s6.clone(); let a1 = { let left = { let a0 = s0; rt.enter_call(113); let result = xsh_113_byte_width(rt, image, a0); result }?; let right = (1_i64); rt.sub(left, right, At(0, 32911, 32928))? }; let a2 = match rt.bytes_pack_le((1_i64), (1_i64), At(0, 32930, 32949)) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[68].clone() } }; rt.bytes_with(a0.borrow(), a1, a2.borrow(), At(0, 32886, 32957)) } { None => image.constants[68].clone(), Some(value) => { let s8 = value; s8.clone() } };
let mut s11 = match { let a0 = s6.clone(); let a1 = { let a0 = s0; rt.enter_call(113); let result = xsh_113_byte_width(rt, image, a0); result }?; let a2 = { let a0 = s0; rt.enter_call(113); let result = xsh_113_byte_width(rt, image, a0); result }?; rt.bytes_read_le(a0.borrow(), a1, a2) } { None => rt.sub((0_i64), (1_i64), At(0, 33033, 33035))?, Some(value) => { let s10 = value; s10 } };
let mut s12 = (if (s1 == "") { { image.constants[36].clone() } } else { { image.constants[37].clone() } });
let mut s13 = match { let a0 = s0; let a1 = { let a0 = s0; rt.enter_call(113); let result = xsh_113_byte_width(rt, image, a0); result }?; let a2 = s12.clone(); rt.bytes_pack_signed(a0, a1, a2.text(), At(0, 33107, 33149)) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[68].clone() } };
return Ok::<V, Exit>({ let mut items = Vec::with_capacity(8); let item = V::int(s4.borrow().bytes_count()); items.push(item); let item = V::int(s6.borrow().bytes_count()); items.push(item); let item = V::int(s7.borrow().bytes_count()); items.push(item); let item = V::int(s9.borrow().bytes_count()); items.push(item); let item = V::int(s11); items.push(item); let item = V::int(s13.borrow().bytes_count()); items.push(item); let item = match rt.byte_at(s4.borrow(), (0_i64)) { None => V::int(rt.sub((0_i64), (2_i64), At(0, 33261, 33263))?), Some(value) => { let s14 = value; V::int(s14) } }; items.push(item); let item = match rt.byte_at(s9.borrow(), (1_i64)) { None => V::int(rt.sub((0_i64), (3_i64), At(0, 33287, 33289))?), Some(value) => { let s15 = value; V::int(s15) } }; items.push(item); V::list(items) });
}

fn xsh_115_case_result_patterns(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(115);
let mut s4 = { let subject = rt.parse_int_result(s1, At(0, 33499, 33515)); match subject.borrow().result_ok(false) { Some(value) => { let mut s3 = value.borrow().int(); { s3 } }, None => { { rt.sub((0_i64), (1_i64), At(0, 33533, 33535))? } } } };
let mut s6 = { let subject = { let result = { let endian = image.constants[36].clone(); rt.bytes_pack_signed(s0, (2_i64), endian.text(), At(0, 33571, 33604)) }; rt.settle(result)? }; match subject.borrow().result_ok(false) { Some(value) => { let mut s5 = value; { s5.borrow().bytes_count() } }, None => { { rt.sub((0_i64), (7_i64), At(0, 33627, 33629))? } } } };
let mut s7 = rt.sub((0_i64), (8_i64), At(0, 33648, 33650))?;
{ let subject = { let result = rt.bytes_from_ints((V::list(vec![V::int(s0), V::int((300_i64))])).borrow(), At(0, 33671, 33696)); rt.settle(result)? }; match subject.borrow().result_ok(false) { Some(value) => { let mut s8 = value; s7 = s8.borrow().bytes_count();
 }, None => {  } } }
let mut s10 = { let subject = { let result = rt.bytes_from_ints((V::list(vec![V::int(rt.add(s0, (1_i64), At(0, 33778, 33783))?), V::int((2_i64))])).borrow(), At(0, 33761, 33788)); rt.settle(result)? }; match subject.borrow().result_ok(false) { Some(value) => { let mut s9 = value; { s9.borrow().bytes_count() } }, None => { { rt.sub((0_i64), (9_i64), At(0, 33811, 33813))? } } } };
let mut s13 = match present(match rt.bytes_with(image.constants[105].borrow(), (1_i64), image.constants[67].borrow(), At(0, 33830, 33865)) { None => V::null(), Some(value) => { let s11 = value; V::optional(rt.byte_at(s11.borrow(), (1_i64))) } }) { None => rt.sub((0_i64), (10_i64), At(0, 33881, 33884))?, Some(value) => { let s12 = value.borrow().int(); s12 } };
return Ok::<V, Exit>({ let mut items = Vec::with_capacity(5); let item = V::int(s4); items.push(item); let item = V::int(s6); items.push(item); let item = V::int(s7); items.push(item); let item = V::int(s10); items.push(item); let item = V::int(s13); items.push(item); V::list(items) });
}

fn xsh_116_case_result_propagate(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(116);
let len1 = (s1.len() as i64);
return { let subject = { let result = rt.bytes_from_ints((V::list(vec![V::int(s0), V::int((200_i64))])).borrow(), At(0, 34020, 34045)); rt.settle(result)? }; if let Some(value) = subject.borrow().result_ok(false) { let mut s3 = value; { Ok::<V, Exit>(V::list(vec![V::int(s3.borrow().bytes_count()), V::int(len1)])) } } else if let Some(value) = subject.borrow().result_err(false) { let mut s4 = value; { Err::<V, Exit>({ let error = s4; raise_value(error) }) } } else { unreachable!("a match that names every variant") } };
}

fn xsh_117_case_result_statements(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(117);
let mut s5 = { let subject = { let result = { let endian = image.constants[36].clone(); rt.bytes_pack_signed(s0, (2_i64), endian.text(), At(0, 34232, 34265)) }; rt.settle(result)? }; match subject.borrow().result_ok(false) { Some(value) => { let mut s3 = value; { V::list(vec![V::int(s3.borrow().bytes_count()), match rt.byte_at(s3.borrow(), (0_i64)) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 34300, 34302))?), Some(value) => { let s4 = value; V::int(s4) } }]) } }, None => { { V::list(vec![V::int(rt.sub((0_i64), (1_i64), At(0, 34314, 34316))?)]) } } } };
{ let subject = rt.parse_int_result(s1, At(0, 34341, 34357)); match subject.borrow().result_ok(false) { Some(value) => { let mut s6 = value.borrow().int(); { let item = V::int(rt.mul(s6, (2_i64), At(0, 34372, 34381))?); rt.list_push(&mut s5, item); }
 }, None => { { let item = V::int(rt.sub((0_i64), (2_i64), At(0, 34406, 34408))?); rt.list_push(&mut s5, item); }
 } } }
{ let subject = V::int(s0); if same(subject.borrow(), (V::int((0_i64))).borrow()) { { let item = V::int((100_i64)); rt.list_push(&mut s5, item); }
 } else if same(subject.borrow(), (V::int((1_i64))).borrow()) { { let item = V::int((200_i64)); rt.list_push(&mut s5, item); }
 } else { { let item = V::int(rt.add((300_i64), s0, At(0, 34490, 34497))?); rt.list_push(&mut s5, item); }
 } }
return Ok(s5);
}

fn xsh_118_case_for_enumerate(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(118);
let mut s4 = { let mut items = Vec::new(); { let start = (0_i64); let end = (4_i64); let range = rt.range(start, end, At(0, 34657, 34665))?; for value in range { rt.poll(At(0, 34644, 34665))?; let mut s3 = value; let item = { let f0 = V::str(s1); let f1 = V::int(rt.add(s0, s3, At(0, 34633, 34642))?); image.shape10.record([f1, f0]) }; items.push(item); } } V::list(items) };
let mut s5 = V::list(vec![V::int(s0)]);
{ let list = s4.borrow(); let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(0, 34685, 34763))?; let mut s6 = position; position += 1; let mut s7 = value.to_owned(); { let item = V::int(rt.add(rt.mul(s6, image.shape10.field(s7.borrow(), 0, At(0, 34730, 34736))?.int(), At(0, 34722, 34736))?, (image.shape10.field(s7.borrow(), 1, At(0, 34739, 34747))?.text().len() as i64), At(0, 34722, 34758))?); rt.list_push(&mut s5, item); }
 } }
{ let list = image.constants[106].borrow(); let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(0, 34766, 34840))?; let mut s8 = position; position += 1; let mut s9 = value.to_owned(); { let item = V::int(rt.add(s8, (s9.text().len() as i64), At(0, 34812, 34835))?); rt.list_push(&mut s5, item); }
 } }
return Ok(s5);
}

fn xsh_119_case_for_enumerate_break(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(119);
let len1 = (s1.len() as i64);
let mut s3 = len1;
{ let list = V::list(vec![V::int(s0), V::int(rt.add(s0, (1_i64), At(0, 34964, 34969))?), V::int(rt.add(s0, (2_i64), At(0, 34971, 34976))?), V::int(rt.add(s0, (3_i64), At(0, 34978, 34983))?)]); let mut position = 0; while let Some(value) = list.borrow().get_int(position) { rt.poll(At(0, 34940, 35046))?; let mut s4 = position; position += 1; let mut s5 = value; if (s4 == (2_i64)) { continue;
 }
s3 = { let value = rt.mul(s4, s5, At(0, 35029, 35042))?; rt.add(s3, value, At(0, 35020, 35043))? };
 } }
{ let list = image.constants[107].borrow(); let mut position = 0; while let Some(value) = list.get_int(position) { rt.poll(At(0, 35049, 35140))?; let mut s6 = position; position += 1; let mut s7 = value; if (s6 == (1_i64)) { break;
 }
s3 = { let value = rt.add(s6, s7, At(0, 35123, 35136))?; rt.add(s3, value, At(0, 35114, 35137))? };
 } }
return Ok(s3);
}

fn xsh_120_case_for_map(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(120);
let len1 = (s1.len() as i64);
let mut s3 = V::list(vec![V::int(s0), V::int(len1)]);
{ let entries = rt.map_entries(image.constants[108].borrow()); for (key, value) in entries { rt.poll(At(0, 35239, 35323))?; let mut s4 = key; let mut s5 = value.borrow().int(); { let item = V::int(rt.add(rt.add(rt.mul((s4.text().len() as i64), (100_i64), At(0, 35286, 35306))?, s5, At(0, 35286, 35314))?, s0, At(0, 35286, 35318))?); rt.list_push(&mut s3, item); }
 } }
{ let entries = rt.map_entries(image.constants[109].borrow()); for (key, value) in entries { rt.poll(At(0, 35326, 35409))?; let mut s6 = key; let mut s7 = value.borrow().int(); { let item = V::int(rt.add(rt.mul(s7, (1000_i64), At(0, 35375, 35387))?, (s6.text().len() as i64), At(0, 35375, 35404))?); rt.list_push(&mut s3, item); }
 } }
{ let entries = rt.map_entries(image.constants[110].borrow()); for (key, value) in entries { rt.poll(At(0, 35412, 35481))?; let mut s8 = key;  { let item = V::int((s8.text().len() as i64)); rt.list_push(&mut s3, item); }
 } }
{ let entries = rt.map_entries(image.constants[111].borrow()); for (key, value) in entries { rt.poll(At(0, 35484, 35546))?;  let mut s9 = value.borrow().int(); { let item = V::int(s9); rt.list_push(&mut s3, item); }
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
{ let item = match { let a0 = s5.borrow(); let a1 = image.constants[59].borrow(); rt.bytes_find(a0, a1, 0_i64) } { None => V::int(rt.sub((0_i64), (1_i64), At(0, 35962, 35964))?), Some(value) => { let s6 = value; V::int(s6) } }; rt.list_push(&mut s4, item); }
{ let item = match { let a0 = s5.borrow(); let a1 = image.constants[59].borrow(); let a2 = (3_i64); rt.bytes_find(a0, a1, a2) } { None => V::int(rt.sub((0_i64), (1_i64), At(0, 36006, 36008))?), Some(value) => { let s10 = value; V::int(s10) } }; rt.list_push(&mut s4, item); }
{ let item = match { let a0 = s5.borrow(); let a1 = image.constants[113].borrow(); rt.bytes_find(a0, a1, 0_i64) } { None => V::int(rt.sub((0_i64), (1_i64), At(0, 36040, 36042))?), Some(value) => { let s11 = value; V::int(s11) } }; rt.list_push(&mut s4, item); }
{ let item = match { let a0 = s5.borrow(); let a1_value = V::bytes(s1.as_bytes()); let a1 = a1_value.borrow(); let a2 = s0; rt.bytes_find(a0, a1, a2) } { None => V::int(rt.sub((0_i64), (2_i64), At(0, 36100, 36102))?), Some(value) => { let s15 = value; V::int(s15) } }; rt.list_push(&mut s4, item); }
{ let item = { let subject = { let result = { let a0 = s3.borrow(); let a1 = s0; rt.list_get(a0, a1) }; rt.settle(result)? }; match subject.borrow().result_ok(false) { Some(value) => { let mut s16 = value.borrow().int(); { V::int(s16) } }, None => { { V::int(rt.sub((0_i64), (1_i64), At(0, 36163, 36165))?) } } } }; rt.list_push(&mut s4, item); }
{ let item = { let subject = { let result = { let a0 = s3.borrow(); let a1 = (2_i64); rt.list_get(a0, a1) }; rt.settle(result)? }; match subject.borrow().result_ok(false) { Some(value) => { let mut s17 = value.borrow().int(); { V::int(s17) } }, None => { { V::int(rt.sub((0_i64), (1_i64), At(0, 36228, 36230))?) } } } }; rt.list_push(&mut s4, item); }
{ let subject = { let result = { let a0 = s3.borrow(); let a1 = rt.add(s0, (1_i64), At(0, 36265, 36270))?; rt.list_get(a0, a1) }; rt.settle(result)? }; match subject.borrow().result_ok(false) { Some(value) => { let mut s18 = value.borrow().int(); { let item = V::int(s18); rt.list_push(&mut s4, item); }
 }, None => {  } } }
let mut s19 = match { let a0 = s3.borrow(); let a1 = (1_i64); rt.list_get(a0, a1) }.map(|value| value.borrow().int()) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 36306, 36319))) };
{ let item = V::int(s19); rt.list_push(&mut s4, item); }
let mut s20 = V::empty_map();
{ let key = (1_i64); let value = V::int((7_i64)); rt.int_map_store(&mut s20, key, value); }
{ let key = (2_i64); let value = V::int(s0); rt.int_map_store(&mut s20, key, value); }
{ let item = match image.constants[114].borrow().text_entry("a") { Some(value) => value.to_owned(), None => V::int(rt.sub((0_i64), (3_i64), At(0, 36438, 36440))?) }; rt.list_push(&mut s4, item); }
{ let item = { let subject = { let result = { let a0 = image.constants[115].borrow(); let a1 = "zz"; rt.text_map_get(a0, a1) }; rt.settle(result)? }; match subject.borrow().result_ok(false) { Some(value) => { let mut s21 = value.borrow().int(); { V::int(s21) } }, None => { { V::int(rt.sub((0_i64), (4_i64), At(0, 36511, 36513))?) } } } }; rt.list_push(&mut s4, item); }
{ let item = match { let a0 = s20.borrow(); let a1 = (2_i64); rt.int_map_get(a0, a1) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 36527, 36541))) }; rt.list_push(&mut s4, item); }
{ let item = { let subject = { let result = { let a0 = s20.borrow(); let a1 = (9_i64); rt.int_map_get(a0, a1) }; rt.settle(result)? }; match subject.borrow().result_ok(false) { Some(value) => { let mut s22 = value.borrow().int(); { V::int(s22) } }, None => { { V::int(rt.sub((0_i64), (5_i64), At(0, 36603, 36605))?) } } } }; rt.list_push(&mut s4, item); }
{ let item = V::int(((match { let a0 = image.constants[116].borrow(); let a1 = "ab"; rt.text_map_get(a0, a1) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 36619, 36634))) }).borrow().text().len() as i64)); rt.list_push(&mut s4, item); }
{ let item = match { let a0 = s1; let a1 = "a"; let a2 = s0; rt.text_find(a0, a1, a2) } { None => V::int(rt.sub((0_i64), (6_i64), At(0, 36686, 36688))?), Some(value) => { let s26 = value; V::int(s26) } }; rt.list_push(&mut s4, item); }
{ let item = match { let a0 = s1; let a1 = "a"; let a2 = (2_i64); rt.text_find(a0, a1, a2) } { None => V::int(rt.sub((0_i64), (6_i64), At(0, 36728, 36730))?), Some(value) => { let s30 = value; V::int(s30) } }; rt.list_push(&mut s4, item); }
{ let item = V::int((({ let a0 = s5.borrow(); rt.bytes_hex(a0) }).borrow().text().len() as i64)); rt.list_push(&mut s4, item); }
{ let item = V::int((({ let a0 = s1; let a1 = "a"; let a2 = "xy"; rt.text_replace(a0, a1, a2) }).borrow().text().len() as i64)); rt.list_push(&mut s4, item); }
return Ok::<V, Exit>(s4);
}

fn xsh_123_case_hybrid_recursive(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(123);
let len1 = (s1.len() as i64);
return Ok({ let left = { let a0 = V::int((if (s0 > (20_i64)) { { (20_i64) } } else { { s0 } })); rt.enter_call(122); let result = rt.call_interpreted(BOUNDARIES_123[0], vec![a0], At(0, 37110, 37155)); result.map(|value| value.borrow().int()) }?; let right = len1; rt.add(left, right, At(0, 37110, 37173))? });
}

fn xsh_125_case_hybrid_construct(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(125);
return Ok({ let left = { let left = { let a0 = V::str(s1); rt.enter_call(124); let result = rt.call_interpreted(BOUNDARIES_125[0], vec![a0], At(0, 37364, 37388)); result.map(|value| value.borrow().int()) }?; let right = (10_i64); rt.mul(left, right, At(0, 37364, 37393))? }; let right = s0; rt.add(left, right, At(0, 37364, 37397))? });
}

fn xsh_126_hybrid_forward(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(126);
return Ok({ let left = { let a0 = V::str(s1); rt.enter_call(124); let result = rt.call_interpreted(BOUNDARIES_126[0], vec![a0], At(0, 37451, 37475)); result.map(|value| value.borrow().int()) }?; let right = s0; rt.add(left, right, At(0, 37451, 37479))? });
}

fn xsh_127_case_hybrid_transitive(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(127);
return Ok({ let left = { let a0 = s0; let a1 = s1; rt.enter_call(126); let result = xsh_126_hybrid_forward(rt, image, a0, a1); result }?; let right = (2_i64); rt.mul(left, right, At(0, 37541, 37568))? });
}

fn xsh_129_case_hybrid_result(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(129);
{ let subject = { let result = { let a0 = V::int(s0); let a1 = V::str(s1); rt.enter_call(128); let result = rt.call_interpreted(BOUNDARIES_129[0], vec![a0, a1], At(0, 37856, 37878)); result.map(|value| value.borrow().int()) }.map(V::int); rt.settle(result)? }; match subject.borrow().result_ok(false) { Some(value) => { let mut s3 = value.borrow().int(); return Ok::<i64, Exit>(rt.mul(s3, (2_i64), At(0, 37884, 37893))?);
 }, None => { return Err::<i64, Exit>({ let s4 = image.constants[117].clone(); { let s5 = s0; raise("Case", "Case", "Failed", vec![("message", s4), ("code", V::int(s5))]) } });
 } } }
unreachable!("a body without a value")
}

fn xsh_130_case_hybrid_propagate(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(130);
return Ok::<i64, Exit>({ let left = match { let a0 = V::int(s0); let a1 = V::str(s1); rt.enter_call(128); let result = rt.call_interpreted(BOUNDARIES_130[0], vec![a0, a1], At(0, 38020, 38042)); result.map(|value| value.borrow().int()) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 38020, 38043))) }; let right = (1_i64); rt.add(left, right, At(0, 38020, 38047))? });
}

fn xsh_132_case_hybrid_nested(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(132);
return { let a0 = V::int(s0); let a1 = V::str(s1); rt.enter_call(131); let result = rt.call_interpreted(BOUNDARIES_132[0], vec![a0, a1], At(0, 38251, 38281)); result.map(|value| value.borrow().int()) };
}

fn xsh_134_case_hybrid_handled(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(134);
let mut s3 = { let a0 = V::int(s0); let a1 = V::str(s1); rt.enter_call(133); let result = rt.call_interpreted(BOUNDARIES_134[0], vec![a0, a1], At(0, 38568, 38591)); result.map(|value| value.borrow().int()) }?;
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
return Ok::<i64, Exit>({ let left = match { let a0 = V::int(s0); let a1 = V::str(s1); rt.enter_call(136); let result = rt.call_interpreted(BOUNDARIES_137[0], vec![a0, a1], At(0, 39172, 39196)); result.map(|value| value.borrow().int()) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 39172, 39197))) }; let right = (1_i64); rt.add(left, right, At(0, 39172, 39201))? });
}

fn xsh_138_case_let_discard(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(138);
let len1 = (s1.len() as i64);
let _ = ();
let _ = (if (s0 > (0_i64)) { { (1_i64) } } else { { (2_i64) } });
let _ = match rt.bytes_zero((if (s0 < (0_i64)) { { (0_i64) } } else { { (2_i64) } }), At(0, 39402, 39439)) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 39402, 39440))) };
let _ = { let result = { let a0 = s0; rt.enter_call(1); let result = xsh_1_checked(rt, image, a0); result.map_err(|exit| rt.left(exit, 1, At(0, 39451, 39461))) }.map(V::int); rt.settle(result)? };
let mut s3 = len1;
if (s0 > (3_i64)) { let _ = { let s4 = V::str(s1); { let s5 = s0; error_value("Case", "Case", "Failed", vec![("message", s4.clone()), ("code", V::int(s5))]) } };
s3 = { let value = (5_i64); rt.add(s3, value, At(0, 39550, 39560))? };
 }
let _ = rt.split(s1, ",");
if (s0 == (1_i64)) { let _ = match { let a0 = s0; rt.enter_call(1); let result = xsh_1_checked(rt, image, a0); result.map_err(|exit| rt.left(exit, 1, At(0, 39611, 39621))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 39611, 39622))) };
s3 = { let value = (200_i64); rt.add(s3, value, At(0, 39624, 39636))? };
 }
return Ok::<i64, Exit>(rt.add(s3, s0, At(0, 39644, 39653))?);
}

fn xsh_139_default_total(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>, s1: R<'_>, s2: R<'_>, s3: R<'_>, s4: R<'_>, s5: i64) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(139);
let l1 = s1.int_list();
let len1 = l1.len();


return Ok({ let left = { let left = { let left = { let left = { let left = { let left = rt.add(rt.add(rt.add(image.shape12.field(s0, 1, At(0, 40003, 40016))?.int(), (image.shape12.field(s0, 4, At(0, 40019, 40032))?.text().len() as i64), At(0, 40003, 40043))?, image.shape12.field(s0, 3, At(0, 40046, 40059))?.list_int_count(), At(0, 40003, 40065))?, image.shape12.field(s0, 2, At(0, 40068, 40081))?.count(), At(0, 40003, 40087))?; let right = (({ let a0 = image.shape12.field(s0, 0, At(0, 40100, 40114))?; rt.enter_call(27); let result = xsh_27_size_name(rt, image, a0); result }?).borrow().text().len() as i64); rt.add(left, right, At(0, 40003, 40126))? }; let right = len1; rt.add(left, right, At(0, 40003, 40140))? }; let right = s2.count(); rt.add(left, right, At(0, 40003, 40154))? }; let right = ((match present(s3.to_owned()) { None => image.constants[24].clone(), Some(value) => { let s7 = value; s7 } }).borrow().text().len() as i64); rt.add(left, right, At(0, 40003, 40180))? }; let right = (({ let a0 = s4; rt.enter_call(27); let result = xsh_27_size_name(rt, image, a0); result }?).borrow().text().len() as i64); rt.add(left, right, At(0, 40003, 40211))? }; let right = s5; rt.add(left, right, At(0, 40003, 40218))? });
}

fn xsh_140_case_defaults(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(140);
let mut s3 = { let a0 = { let f0 = image.constants[125].clone(); let f1 = V::int((3_i64)); let f2 = V::empty_map(); let f3 = V::empty_list(); let f4 = image.constants[126].clone(); let f5 = V::null(); image.shape12.record([f0, f1, f2, f3, f4, f5]) }; let a1 = image.constants[49].borrow(); let a2 = V::empty_map(); let a3 = V::null(); let a4 = image.constants[123].borrow(); let a5 = (1_i64); rt.enter_call(139); let result = xsh_139_default_total(rt, image, a0.borrow(), a1, a2.borrow(), a3.borrow(), a4, a5); result }?;
let mut s4 = V::empty_map();
{ let key = s1; let value = V::int(s0); rt.text_map_store(&mut s4, key, value); }
let mut s5 = { let a0 = { let f0 = V::int(s0); let f1 = V::str(s1); let f2 = V::list(vec![V::int(s0)]); let f3 = s4.clone(); let f4 = image.constants[127].clone(); let f5 = V::null(); image.shape12.record([f4, f0, f3, f2, f1, f5]) }; let a1 = V::list(vec![V::int(s0), V::int(rt.add(s0, (1_i64), At(0, 40510, 40515))?)]); let a2 = s4.borrow(); let a3 = V::null(); let a4 = image.constants[128].borrow(); let a5 = s0; rt.enter_call(139); let result = xsh_139_default_total(rt, image, a0.borrow(), a1.borrow(), a2, a3.borrow(), a4, a5); result }?;
let mut s7 = { let a0 = { let f0 = image.constants[125].clone(); let f1 = V::int((3_i64)); let f2 = V::empty_map(); let f3 = V::empty_list(); let f4 = image.constants[126].clone(); let f5 = V::null(); image.shape12.record([f0, f1, f2, f3, f4, f5]) }; let a1 = image.constants[49].borrow(); let a2 = V::empty_map(); let a3 = V::str(s1); let a4 = image.constants[123].borrow(); let a5 = (1_i64); rt.enter_call(139); let result = xsh_139_default_total(rt, image, a0.borrow(), a1, a2.borrow(), a3.borrow(), a4, a5); result }?;
let mut s10 = { let a0 = { let f0 = image.constants[129].clone(); let f1 = image.constants[130].clone(); let f2 = V::int((3_i64)); let f3 = V::empty_map(); let f4 = V::empty_list(); let f5 = V::null(); image.shape12.record([f1, f2, f3, f4, f0, f5]) }; let a1 = image.constants[49].borrow(); let a2 = V::empty_map(); let a3 = V::null(); let a4 = image.constants[123].borrow(); let a5 = s0; rt.enter_call(139); let result = xsh_139_default_total(rt, image, a0.borrow(), a1, a2.borrow(), a3.borrow(), a4, a5); result }?;
return Ok(V::list(vec![V::int(s3), V::int(s5), V::int(s7), V::int(s10)]));
}

fn xsh_141_case_str_map_index(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(141);
let len1 = (s1.len() as i64);
let mut s3 = V::empty_map();
{ let key = "a"; let value = V::int(s0); rt.text_map_store(&mut s3, key, value); }
{ let key = s1; let value = V::int(len1); rt.text_map_store(&mut s3, key, value); }
{ let key = "b"; let value = V::int(rt.add(s0, (1_i64), At(0, 40971, 40976))?); rt.text_map_store(&mut s3, key, value); }
let mut s4 = V::empty_map();
{ let key = s1; let value = { let f0 = V::str(s1); let f1 = V::int(s0); image.shape10.record([f1, f0]) }; rt.text_map_store(&mut s4, key, value); }
let mut s5 = rt.text_at(s4.borrow(), s1, At(0, 41053, 41063))?.to_owned();
if ((s0 == (2_i64)) && (s1 == "")) { return Ok(V::list(vec![V::int(rt.text_at(s3.borrow(), "missing", At(0, 41074, 41091))?.int()), V::int(image.shape10.field(s5.borrow(), 0, At(0, 41093, 41099))?.int())]));
 }
return Ok({ let mut items = Vec::with_capacity(6); let item = V::int(rt.text_at(s3.borrow(), "a", At(0, 41131, 41142))?.int()); items.push(item); let item = V::int(rt.text_at(s3.borrow(), s1, At(0, 41144, 41156))?.int()); items.push(item); let item = V::int(rt.text_at(s3.borrow(), "b", At(0, 41158, 41169))?.int()); items.push(item); let item = V::int(image.shape10.field(s5.borrow(), 0, At(0, 41171, 41177))?.int()); items.push(item); let item = V::int((image.shape10.field(s5.borrow(), 1, At(0, 41179, 41187))?.text().len() as i64)); items.push(item); let item = V::int(image.shape10.field(rt.text_at(s4.borrow(), s1, At(0, 41200, 41210))?, 0, At(0, 41200, 41213))?.int()); items.push(item); V::list(items) });
}

fn xsh_142_case_partial_targets(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(142);
let len1 = (s1.len() as i64);
let mut s3 = V::list(vec![V::int(s0), V::int(len1)]);
{ let entries = rt.map_entries(image.constants[131].borrow()); for (key, value) in entries { rt.poll(At(0, 41379, 41439))?; let mut s4 = key;  { let item = V::int((s4.text().len() as i64)); rt.list_push(&mut s3, item); }
 } }
{ let entries = rt.map_entries(image.constants[132].borrow()); for (key, value) in entries { rt.poll(At(0, 41442, 41499))?;  let mut s5 = value.borrow().int(); { let item = V::int(s5); rt.list_push(&mut s3, item); }
 } }
{ let entries = rt.map_entries(image.constants[133].borrow()); for (key, value) in entries { rt.poll(At(0, 41502, 41569))?; let mut s6 = key;  { let item = V::int(rt.mul((s6.text().len() as i64), (10_i64), At(0, 41546, 41566))?); rt.list_push(&mut s3, item); }
 } }
{ let entries = rt.map_entries(image.constants[134].borrow()); for (key, value) in entries { rt.poll(At(0, 41572, 41633))?;  let mut s7 = value.borrow().int(); { let item = V::int(rt.mul(s7, (100_i64), At(0, 41618, 41630))?); rt.list_push(&mut s3, item); }
 } }
return Ok(s3);
}

fn xsh_143_call_name(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(143);
if (s0 < (0_i64)) { return Ok(image.constants[58].clone());
 } else if (s1 == "") { return Ok(image.constants[50].clone());
 } else { return Ok(rt.byte_slice(s1, (0_i64), (1_i64), At(0, 41740, 41761))?);
 }
unreachable!("a body without a value")
}

fn xsh_144_call_num(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(144);
return Ok((s0 & (3_i64)));
}

fn xsh_145_case_membership_calls(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(145);
let mut s3 = rt.split(s1, ",");
let mut s4 = V::list(vec![V::int({ let a0 = s0; rt.enter_call(144); let result = xsh_144_call_num(rt, image, a0); result }?), V::int({ let a0 = rt.add(s0, (1_i64), At(0, 42019, 42024))?; rt.enter_call(144); let result = xsh_144_call_num(rt, image, a0); result }?)]);
return Ok({ let mut items = Vec::with_capacity(5); let item = (if { let a0_value = { let a0 = s0; let a1 = s1; rt.enter_call(143); let result = xsh_143_call_name(rt, image, a0, a1); result }?; let a0 = a0_value.borrow(); let a1 = s3.borrow(); rt.member(a0, a1, At(0, 42033, 42060))? } { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); let item = (if !{ let a0_value = { let a0 = rt.add(s0, (1_i64), At(0, 42092, 42097))?; let a1 = s1; rt.enter_call(143); let result = xsh_143_call_name(rt, image, a0, a1); result }?; let a0 = a0_value.borrow(); let a1 = s3.borrow(); rt.member(a0, a1, At(0, 42082, 42117))? } { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); let item = (if { let a0_value = { let a0 = s0; let a1 = s1; rt.enter_call(143); let result = xsh_143_call_name(rt, image, a0, a1); result }?; let a0 = a0_value.borrow(); let a1 = image.constants[135].borrow(); rt.member(a0, a1, At(0, 42139, 42173))? } { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); let item = (if !{ let a0_value = { let a0 = rt.add(s0, (1_i64), At(0, 42205, 42210))?; let a1 = s1; rt.enter_call(143); let result = xsh_143_call_name(rt, image, a0, a1); result }?; let a0 = a0_value.borrow(); let a1 = image.constants[136].borrow(); rt.member(a0, a1, At(0, 42195, 42237))? } { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); let item = (if { let a0_value = V::int({ let a0 = rt.add(s0, (2_i64), At(0, 42268, 42273))?; rt.enter_call(144); let result = xsh_144_call_num(rt, image, a0); result }?); let a0 = a0_value.borrow(); let a1 = s4.borrow(); rt.member(a0, a1, At(0, 42259, 42285))? } { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); V::list(items) });
}

fn xsh_146_case_nested_stores(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(146);
let mut s3 = { let f0 = { let f0 = V::int(s0); let f1 = V::list(vec![V::int(s0)]); let f2 = V::empty_map(); image.shape14.record([f0, f1, f2]) }; let f1 = V::empty_map(); let f2 = V::str(s1); image.shape13.record([f0, f2, f1]) };
let mut s4 = s3.clone();
{ let mut t0 = image.shape13.field(s3.borrow(), 0, At(0, 42684, 42711))?.to_owned(); { let value = V::int(rt.add(s0, (10_i64), At(0, 42704, 42710))?); image.shape14.store(&mut t0, 0, value, At(0, 42684, 42711))?; } image.shape13.store(&mut s3, 0, t0, At(0, 42684, 42711))?; }
{ let mut t1 = image.shape13.field(s3.borrow(), 0, At(0, 42713, 42742))?.to_owned(); { let item = V::int(rt.add(s0, (1_i64), At(0, 42735, 42740))?); image.shape14.push(&mut t1, 1, item, At(0, 42713, 42742))?; } image.shape13.store(&mut s3, 0, t1, At(0, 42713, 42742))?; }
{ let mut t2 = image.shape13.field(s3.borrow(), 0, At(0, 42744, 42770))?.to_owned(); { let mut t3 = image.shape14.field(t2.borrow(), 1, At(0, 42744, 42770))?.to_owned(); { let key = (0_i64); let rhs = (3_i64); let old = rt.list_at(t3.borrow(), key, At(0, 42744, 42770))?.int(); let value = rt.add(old, rhs, At(0, 42744, 42770))?; rt.list_store(&mut t3, key, V::int(value), At(0, 42744, 42770))?; } image.shape14.store(&mut t2, 1, t3, At(0, 42744, 42770))?; } image.shape13.store(&mut s3, 0, t2, At(0, 42744, 42770))?; }
{ let mut t4 = image.shape13.field(s3.borrow(), 0, At(0, 42772, 42801))?.to_owned(); { let mut t5 = image.shape14.field(t4.borrow(), 1, At(0, 42772, 42801))?.to_owned(); { let key = (1_i64); let value = V::int(rt.add(s0, (5_i64), At(0, 42795, 42800))?); rt.list_store(&mut t5, key, value, At(0, 42772, 42801))?; } image.shape14.store(&mut t4, 1, t5, At(0, 42772, 42801))?; } image.shape13.store(&mut s3, 0, t4, At(0, 42772, 42801))?; }
{ let mut t6 = image.shape13.field(s3.borrow(), 0, At(0, 42803, 42832))?.to_owned(); { let key_value = V::str(s1); let value = V::int(s0); image.shape14.field_text_map_store(&mut t6, 2, key_value.text(), value, At(0, 42803, 42832))?; } image.shape13.store(&mut s3, 0, t6, At(0, 42803, 42832))?; }
{ let key_value = V::str(s1); let value = V::int(rt.add(s0, (2_i64), At(0, 42856, 42861))?); image.shape13.field_text_map_store(&mut s3, 2, key_value.text(), value, At(0, 42834, 42862))?; }
{ let value = { let value = image.constants[137].clone(); V::concat(&[image.shape13.field(s3.borrow(), 1, At(0, 42864, 42883))?.text(), value.text()]) }; image.shape13.store(&mut s3, 1, value, At(0, 42864, 42883))?; }
let mut s5 = image.constants[138].clone();
{ let outer = (s0 & (1_i64)); let inner = (1_i64); let value = V::int(s0); rt.list_row_map_store(&mut s5, outer, inner, value, At(0, 42929, 42957))?; }
{ let outer = (0_i64); let inner = (2_i64); let value = V::int(rt.add(s0, (1_i64), At(0, 42973, 42978))?); rt.list_row_map_store(&mut s5, outer, inner, value, At(0, 42959, 42979))?; }
return Ok({ let mut items = Vec::with_capacity(13); let item = V::int(image.shape14.field(image.shape13.field(s4.borrow(), 0, At(0, 42982, 42993))?, 0, At(0, 42982, 42999))?.int()); items.push(item); let item = V::int(image.shape14.field(image.shape13.field(s4.borrow(), 0, At(0, 43001, 43012))?, 1, At(0, 43001, 43018))?.list_int_count()); items.push(item); let item = V::int(image.shape14.field(image.shape13.field(s4.borrow(), 0, At(0, 43026, 43037))?, 2, At(0, 43026, 43044))?.count()); items.push(item); let item = V::int(image.shape13.field(s4.borrow(), 2, At(0, 43052, 43065))?.count()); items.push(item); let item = V::int(image.shape14.field(image.shape13.field(s3.borrow(), 0, At(0, 43073, 43084))?, 0, At(0, 43073, 43090))?.int()); items.push(item); let item = V::int(image.shape14.field(image.shape13.field(s3.borrow(), 0, At(0, 43092, 43103))?, 1, At(0, 43092, 43109))?.list_int_count()); items.push(item); let item = V::int(rt.list_int_at(image.shape14.field(image.shape13.field(s3.borrow(), 0, At(0, 43117, 43128))?, 1, At(0, 43117, 43134))?, (0_i64), At(0, 43117, 43137))?); items.push(item); let item = V::int(rt.list_int_at(image.shape14.field(image.shape13.field(s3.borrow(), 0, At(0, 43139, 43150))?, 1, At(0, 43139, 43156))?, (1_i64), At(0, 43139, 43159))?); items.push(item); let item = V::int(rt.text_at(image.shape14.field(image.shape13.field(s3.borrow(), 0, At(0, 43161, 43172))?, 2, At(0, 43161, 43179))?, s1, At(0, 43161, 43185))?.int()); items.push(item); let item = V::int(rt.text_at(image.shape13.field(s3.borrow(), 2, At(0, 43187, 43200))?, s1, At(0, 43187, 43206))?.int()); items.push(item); let item = V::int((image.shape13.field(s3.borrow(), 1, At(0, 43208, 43219))?.text().len() as i64)); items.push(item); let item = match rt.list_at(s5.borrow(), (0_i64), At(0, 43232, 43240))?.int_entry((2_i64)) { Some(value) => value.to_owned(), None => V::int(rt.sub((0_i64), (1_i64), At(0, 43251, 43253))?) }; items.push(item); let item = match rt.list_at(s5.borrow(), (1_i64), At(0, 43255, 43263))?.int_entry((1_i64)) { Some(value) => value.to_owned(), None => match rt.list_at(s5.borrow(), (0_i64), At(0, 43274, 43282))?.int_entry((1_i64)) { Some(value) => value.to_owned(), None => V::int(rt.sub((0_i64), (2_i64), At(0, 43293, 43295))?) } }; items.push(item); V::list(items) });
}

fn xsh_147_unit_check(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<(), Exit> {
let _profile_frame = rt.profile_frame(147);
if (s0 == (2_i64)) { return Ok::<(), Exit>(());
 }
{ let list = rt.split(s1, ","); let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(0, 43475, 43566))?; position += 1; let mut s3 = value; if (s3.text() == "a") { return Err::<(), Exit>(raise("Case", "Case", "Failed", vec![("message", V::str(s1)), ("code", V::int(s0))]));
 }
 } }
return Ok::<(), Exit>(());
}

fn xsh_148_case_unit_returns(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<(), Exit> {
let _profile_frame = rt.profile_frame(148);
match { let a0 = s0; let a1 = s1; rt.enter_call(147); let result = xsh_147_unit_check(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 147, At(0, 43647, 43666))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 43647, 43667))) };
let _ = { let result = { let a0 = rt.sub(s0, (2_i64), At(0, 43688, 43693))?; let a1 = "a"; rt.enter_call(147); let result = xsh_147_unit_check(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 147, At(0, 43677, 43699))) }; rt.settle(result.map(|()| V::unit()))? };
if (s0 == (1_i64)) { return Ok::<(), Exit>(());
 }
match { let a0 = rt.add(s0, (1_i64), At(0, 43741, 43746))?; let a1 = s1; rt.enter_call(147); let result = xsh_147_unit_check(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 147, At(0, 43730, 43753))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 43730, 43754))) };
return Ok(());
}

fn xsh_149_size_result(rt: &mut Runtime<'_>, image: &Image, s0: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(149);
return { let subject = V::str(s0); match subject.borrow().text() { "Empty" => { Ok::<V, Exit>(image.constants[139].clone()) }, "Short" => { Ok::<V, Exit>(image.constants[140].clone()) }, _ => { Err::<V, Exit>(raise("Case", "Case", "Failed", vec![("message", V::str(s0)), ("code", V::int(rt.sub((0_i64), (1_i64), At(0, 44019, 44021))?))])) } } };
}

fn xsh_150_case_str_match_result(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(150);
let mut s3 = match { let a0 = (if ((s0 == (7_i64)) || (s1 == "ab")) { "Short" } else { "Empty" }); rt.enter_call(149); let result = xsh_149_size_result(rt, image, a0); result.map_err(|exit| rt.left(exit, 149, At(0, 44114, 44181))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 44114, 44182))) };
let mut s4 = match { let a0 = s1; rt.enter_call(149); let result = xsh_149_size_result(rt, image, a0); result.map_err(|exit| rt.left(exit, 149, At(0, 44200, 44217))) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[141].clone() } };
return Ok::<V, Exit>(V::list(vec![{ let a0 = s3.borrow(); rt.enter_call(27); let result = xsh_27_size_name(rt, image, a0); result }?, { let a0 = s4.borrow(); rt.enter_call(27); let result = xsh_27_size_name(rt, image, a0); result }?]));
}

fn xsh_151_case_bytes_predicates(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(151);
let mut s3 = image.constants[142].clone();
let mut s4 = V::bytes(s1.as_bytes());
let mut s5 = { let mut items = Vec::with_capacity(6); let item = (if { let a0 = s3.borrow(); let a1 = image.constants[143].borrow(); rt.bytes_starts_with(a0, a1) } { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); let item = (if { let a0 = s3.borrow(); let a1 = image.constants[144].borrow(); rt.bytes_starts_with(a0, a1) } { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); let item = (if { let a0 = s3.borrow(); let a1 = image.constants[145].borrow(); rt.bytes_ends_with(a0, a1) } { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); let item = (if { let a0 = s3.borrow(); let a1 = image.constants[60].borrow(); rt.bytes_ends_with(a0, a1) } { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); let item = (if { let a0 = s4.borrow(); let a1 = image.constants[146].borrow(); rt.bytes_starts_with(a0, a1) } { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); let item = (if { let a0 = s4.borrow(); let a1 = image.constants[147].borrow(); rt.bytes_ends_with(a0, a1) } { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); V::list(items) };
if { let a0 = s3.borrow(); let a1 = image.constants[144].borrow(); rt.bytes_starts_with(a0, a1) } { { let item = V::int((7_i64)); rt.list_push(&mut s5, item); }
 }
if { let a0 = s3.borrow(); let a1 = image.constants[148].borrow(); rt.bytes_ends_with(a0, a1) } { { let item = V::int((8_i64)); rt.list_push(&mut s5, item); }
 }
if { let a0 = s4.borrow(); let a1 = image.constants[146].borrow(); rt.bytes_starts_with(a0, a1) } { { let item = V::int((9_i64)); rt.list_push(&mut s5, item); }
 }
if { let a0 = s4.borrow(); let a1 = image.constants[147].borrow(); rt.bytes_ends_with(a0, a1) } { { let item = V::int((10_i64)); rt.list_push(&mut s5, item); }
 }
{ let item = V::int(rt.add(s3.borrow().bytes_count(), s0, At(0, 44955, 44969))?); rt.list_push(&mut s5, item); }
return Ok(s5);
}

fn xsh_152_case_field_list_store(rt: &mut Runtime<'_>, image: &Image, call_site: CallSite, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(152);
let mut s3 = (if (s0 < (0_i64)) { { (0_i64) } } else if (s0 > (40_i64)) { { (40_i64) } } else { { s0 } });
let mut s4 = rt.rem(s3, (5_i64), At(0, 45301, 45310))?;
let mut s5 = V::concat(&[s1, "!"]);
let mut s6 = V::empty_list();
let mut s7 = V::empty_list();
let mut s8 = V::empty_list();
let mut s9 = (0_i64);
while (s9 < s3) { rt.poll_while(call_site, At(0, 45403, 45504))?; { let item = V::int(rt.add(s9, s4, At(0, 45435, 45443))?); rt.list_push(&mut s6, item); }
{ let item = V::bool((rt.rem(s9, (2_i64), At(0, 45459, 45464))? == (0_i64))); rt.list_push(&mut s7, item); }
{ let item = V::str(s1); rt.list_push(&mut s8, item); }
s9 = { let value = (1_i64); rt.add(s9, value, At(0, 45494, 45501))? };
 }
let mut s10 = { let f0 = s6.clone(); let f1 = s7.clone(); let f2 = s8.clone(); image.shape15.record([f0, f1, f2]) };
let mut s11 = (0_i64);
while (s11 < (3_i64)) { rt.poll_while(call_site, At(0, 45570, 45759))?; let mut s12 = (0_i64);
while (s12 < s3) { rt.poll_while(call_site, At(0, 45605, 45741))?; { let key = s12; let value = V::int(rt.add(s12, s11, At(0, 45646, 45654))?); image.shape15.field_list_store(&mut s10, 0, key, value, At(0, 45629, 45655))?; }
{ let key = s12; let value = V::bool((rt.rem(s11, (2_i64), At(0, 45678, 45686))? == (0_i64))); image.shape15.field_list_store(&mut s10, 1, key, value, At(0, 45661, 45692))?; }
{ let key = s12; let value = s5.clone(); image.shape15.field_list_store(&mut s10, 2, key, value, At(0, 45698, 45723))?; }
s12 = { let value = (1_i64); rt.add(s12, value, At(0, 45729, 45736))? };
 }
s11 = { let value = (1_i64); rt.add(s11, value, At(0, 45746, 45756))? };
 }
let mut s13 = s10.clone();
if (s3 > (0_i64)) { { let key = (0_i64); let value = V::int((77_i64)); image.shape15.field_list_store(&mut s10, 0, key, value, At(0, 45802, 45822))?; }
{ let key = (0_i64); let value = (if rt.list_at(image.shape15.field(s13.borrow(), 1, At(0, 45844, 45856))?, (0_i64), At(0, 45844, 45859))?.bool() { V::bool(false) } else { V::bool(true) }); image.shape15.field_list_store(&mut s10, 1, key, value, At(0, 45826, 45860))?; }
{ let key = (0_i64); let value = image.constants[149].clone(); image.shape15.field_list_store(&mut s10, 2, key, value, At(0, 45864, 45890))?; }
 }
let mut s14 = (0_i64);
let mut s15 = (0_i64);
while (s15 < s3) { rt.poll_while(call_site, At(0, 45924, 46219))?; s14 = { let value = rt.list_int_at(image.shape15.field(s10.borrow(), 0, At(0, 45955, 45966))?, s15, At(0, 45955, 45969))?; rt.add(s14, value, At(0, 45946, 45970))? };
if rt.list_at(image.shape15.field(s10.borrow(), 1, At(0, 45977, 45988))?, s15, At(0, 45977, 45991))?.bool() { s14 = { let value = (3_i64); rt.add(s14, value, At(0, 45994, 46004))? };
 }
s14 = { let value = (rt.list_at(image.shape15.field(s10.borrow(), 2, At(0, 46020, 46030))?, s15, At(0, 46020, 46033))?.text().len() as i64); rt.add(s14, value, At(0, 46011, 46045))? };
if (rt.list_int_at(image.shape15.field(s13.borrow(), 0, At(0, 46052, 46064))?, s15, At(0, 46052, 46067))? == (77_i64)) { s14 = { let value = (1000_i64); rt.add(s14, value, At(0, 46076, 46089))? };
 }
if (rt.list_at(image.shape15.field(s13.borrow(), 1, At(0, 46099, 46111))?, s15, At(0, 46099, 46114))?.bool() != rt.list_at(image.shape15.field(s10.borrow(), 1, At(0, 46118, 46129))?, s15, At(0, 46118, 46132))?.bool()) { s14 = { let value = (100_i64); rt.add(s14, value, At(0, 46135, 46147))? };
 }
if (rt.list_at(image.shape15.field(s13.borrow(), 2, At(0, 46157, 46168))?, s15, At(0, 46157, 46171))?.text() != rt.list_at(image.shape15.field(s10.borrow(), 2, At(0, 46175, 46185))?, s15, At(0, 46175, 46188))?.text()) { s14 = { let value = (10_i64); rt.add(s14, value, At(0, 46191, 46202))? };
 }
s15 = { let value = (1_i64); rt.add(s15, value, At(0, 46209, 46216))? };
 }
return Ok::<i64, Exit>(s14);
}

fn xsh_153_case_bytes_patch_handover(rt: &mut Runtime<'_>, image: &Image, call_site: CallSite, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(153);
let mut s3 = (if (s0 < (0_i64)) { { (0_i64) } } else if (s0 > (60_i64)) { { (60_i64) } } else { { s0 } });
let mut s4 = V::bytes(s1.as_bytes());
let mut s5 = s4.clone();
let mut s6 = image.constants[67].clone();
let mut s7 = (0_i64);
while (s7 < s3) { rt.poll_while(call_site, At(0, 46576, 46661))?; { let offset = rt.rem(s7, (7_i64), At(0, 46626, 46631))?; let patch = s6.borrow(); match rt.bytes_with_handover(&mut s5, offset, patch, At(0, 46604, 46639)) { Some(value) => s5 = value, None => () } };
s7 = { let value = (1_i64); rt.add(s7, value, At(0, 46651, 46658))? };
 }
let mut s10 = match rt.bytes_with(s5.borrow(), (100000_i64), s6.borrow(), At(0, 46677, 46713)) { None => s5.clone(), Some(value) => { let s9 = value; s9.clone() } };
let mut s11 = s5.clone();
{ let offset = (0_i64); let patch = image.constants[150].borrow(); match rt.bytes_with_handover(&mut s5, offset, patch, At(0, 46747, 46777)) { Some(value) => s5 = value, None => () } };
let mut s13 = rt.slice_value(s4.borrow(), Option::<i64>::None, Some((2_i64)), At(0, 46798, 46807))?;
{ let offset = (1_i64); let patch = image.constants[151].borrow(); match rt.bytes_with_handover(&mut s13, offset, patch, At(0, 46817, 46848)) { Some(value) => s13 = value, None => () } };
s5 = match rt.bytes_with(s5.borrow(), (1_i64), (rt.slice_value(s5.borrow(), Option::<i64>::None, Some((1_i64)), At(0, 46890, 46898))?).borrow(), At(0, 46865, 46899)) { None => s5.clone(), Some(value) => { let s15 = value; s15.clone() } };
let mut s17 = match rt.bytes_with(s4.borrow(), (100000_i64), s6.borrow(), At(0, 46921, 46958)) { None => image.constants[38].clone(), Some(value) => { let s16 = value; s16.clone() } };
return Ok::<V, Exit>(V::concat(&[({ let a0 = s4.borrow(); rt.bytes_hex(a0) }).borrow().text(), "|", ({ let a0 = s5.borrow(); rt.bytes_hex(a0) }).borrow().text(), "|", ({ let a0 = s10.borrow(); rt.bytes_hex(a0) }).borrow().text(), "|", ({ let a0 = s11.borrow(); rt.bytes_hex(a0) }).borrow().text(), "|", ({ let a0 = s13.borrow(); rt.bytes_hex(a0) }).borrow().text(), "|", ({ let a0 = s17.borrow(); rt.bytes_hex(a0) }).borrow().text()]));
}

fn xsh_154_case_list_build(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(154);
let len1 = (s1.len() as i64);
let mut s3 = V::list(vec![V::int(s0), V::int(len1)]);
let mut s4 = V::list(vec![V::int(rt.add(s0, (1_i64), At(0, 47275, 47280))?), V::int((4_i64))]);
let mut s5 = { let mut __items = rt.list_builder(4); let item = s3.clone(); __items.splice(item, At(0, 47300, 47305))?; let item = V::int((9_i64)); __items.push(item, At(0, 47307, 47308))?; let item = s4.clone(); __items.splice(item, At(0, 47310, 47315))?; let item = V::int(s0); __items.push(item, At(0, 47317, 47318))?; __items.finish() };
let mut s6 = { let mut __items = rt.list_builder(2); let item = rt.split(s1, ","); __items.splice(item, At(0, 47335, 47351))?; let item = image.constants[152].clone(); __items.push(item, At(0, 47353, 47358))?; __items.finish() };
return Ok({ let mut __items = rt.list_builder(2); let item = s5; __items.splice(item, At(0, 47363, 47369))?; let item = V::int(s6.borrow().list_count()); __items.push(item, At(0, 47371, 47382))?; __items.finish() });
}

fn xsh_155_case_list_build_shared(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(155);
let mut s3 = V::list(vec![V::str(s1), { let mut text = String::new(); let part = V::int(s0); rt.show(&mut text, &part, At(0, 47474, 47475))?; V::string(text) }]);
let mut s4 = { let mut __items = rt.list_builder(2); let item = s3.clone(); __items.splice(item, At(0, 47494, 47501))?; let item = image.constants[80].clone(); __items.push(item, At(0, 47503, 47506))?; __items.finish() };
{ let item = image.constants[82].clone(); rt.list_push(&mut s3, item); }
return Ok({ let mut __items = rt.list_builder(2); let item = s4; __items.splice(item, At(0, 47529, 47535))?; let item = s3; __items.splice(item, At(0, 47537, 47544))?; __items.finish() });
}

fn xsh_156_case_list_build_alias(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(156);
let len1 = (s1.len() as i64);
let mut s3 = image.constants[153].clone();
let mut s4 = { let mut __items = rt.list_builder(2); let item = s3.clone(); __items.splice(item, At(0, 47712, 47719))?; let item = V::int(s0); __items.push(item, At(0, 47721, 47722))?; __items.finish() };
{ let key = (0_i64); let value = V::int((99_i64)); rt.list_store(&mut s3, key, value, At(0, 47726, 47741))?; }
{ let item = V::int((100_i64)); rt.list_push(&mut s3, item); }
return Ok({ let mut items = Vec::with_capacity(6); let item = V::int(rt.list_int_at(s4.borrow(), (0_i64), At(0, 47762, 47770))?); items.push(item); let item = V::int(s4.borrow().list_int_count()); items.push(item); let item = V::int(rt.list_int_at(s3.borrow(), (0_i64), At(0, 47785, 47794))?); items.push(item); let item = V::int(s3.borrow().list_int_count()); items.push(item); let item = V::int(rt.list_int_at(s4.borrow(), (20_i64), At(0, 47810, 47819))?); items.push(item); let item = V::int(len1); items.push(item); V::list(items) });
}

fn xsh_157_path_join_case(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(157);
let mut s3 = { let mut __path: Vec<u8> = Vec::new(); let part = s0.to_owned(); rt.path_value(&mut __path, part.borrow(), At(0, 47958, 47964))?; rt.path_text(&mut __path, "/"); let part = V::str(s1); rt.path_value(&mut __path, part.borrow(), At(0, 47967, 47971))?; rt.path_text(&mut __path, ".sock"); rt.path_finish(__path, At(0, 47954, 47978))? };
let mut s4 = { let mut __path: Vec<u8> = Vec::new(); let part = s3.clone(); rt.path_value(&mut __path, part.borrow(), At(0, 47998, 48004))?; rt.path_text(&mut __path, "/run"); rt.path_finish(__path, At(0, 47994, 48010))? };
let mut s5 = { let a0 = s3.borrow(); rt.path_method(a0, "display", vec![], At(0, 48025, 48041))? };
let mut s6 = { let a0 = s0; rt.path_method(a0, "display", vec![], At(0, 48063, 48079))? };
return Ok({ let mut text = String::new(); text.push_str(s5.text()); text.push_str("|"); text.push_str(({ let a0 = s4.borrow(); rt.path_method(a0, "name", vec![], At(0, 48093, 48106))? }).borrow().text()); text.push_str("|"); text.push_str(s6.text()); V::string(text) });
}

fn xsh_158_case_path_format(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(158);
let mut s3 = image.constants[154].clone();
let mut s4 = image.constants[155].clone();
let mut s5 = { let mut __path: Vec<u8> = Vec::new(); let part = s3.clone(); rt.path_value(&mut __path, part.borrow(), At(0, 48252, 48260))?; rt.path_text(&mut __path, "/"); let part = V::int(s0); rt.path_value(&mut __path, part.borrow(), At(0, 48263, 48264))?; rt.path_text(&mut __path, "/"); let part = V::str(s1); rt.path_value(&mut __path, part.borrow(), At(0, 48267, 48271))?; rt.path_finish(__path, At(0, 48248, 48273))? };
let mut s6 = { let a0 = s5.borrow(); rt.path_method(a0, "display", vec![], At(0, 48288, 48306))? };
return Ok({ let mut text = String::new(); text.push_str(({ let a0 = s3.borrow(); let a1 = s1; rt.enter_call(157); let result = xsh_157_path_join_case(rt, image, a0, a1); result }?).borrow().text()); text.push_str(";"); text.push_str(({ let a0 = s4.borrow(); let a1 = s1; rt.enter_call(157); let result = xsh_157_path_join_case(rt, image, a0, a1); result }?).borrow().text()); text.push_str(";"); text.push_str(s6.text()); text.push_str(";"); text.push_str(({ let a0 = s5.borrow(); rt.path_method(a0, "name", vec![], At(0, 48386, 48401))? }).borrow().text()); V::string(text) });
}

fn xsh_159_error_param_label(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(159);
return Ok({ let subject = s0.to_owned(); if subject.borrow().error_is("Case", "Failed") && subject.borrow().error_field("message").is_some() && subject.borrow().error_field("code").is_some() { let field2 = subject.borrow().error_field("message").expect("a checked error field"); let mut s2 = field2; let field3 = subject.borrow().error_field("code").expect("a checked error field"); let mut s3 = field3.borrow().int(); { { let mut text = String::new(); let part = V::int(s3); rt.show(&mut text, &part, At(0, 48586, 48590))?; text.push_str(":"); text.push_str(s2.text()); V::string(text) } } } else if subject.borrow().error_is("OtherCase", "Boom") { { image.constants[156].clone() } } else { { { let base = s0.to_owned(); let element = rt.error_value_field(base.borrow(), "message", At(0, 48644, 48659))?.to_owned(); element } } } });
}

fn xsh_160_error_param_message(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(160);
return Ok({ let base = s0.to_owned(); let element = rt.error_value_field(base.borrow(), "message", At(0, 48719, 48734))?.to_owned(); element });
}

fn xsh_161_case_error_param(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(161);
let mut s5 = { let s3 = V::str(s1); { let s4 = s0; error_value("Case", "Case", "Failed", vec![("message", s3.clone()), ("code", V::int(s4))]) } };
let mut s6 = error_value("OtherCase", "OtherCase", "Boom", vec![("message", V::str(s1))]);
return Ok({ let mut text = String::new(); text.push_str(({ let a0 = s5.borrow(); rt.enter_call(159); let result = xsh_159_error_param_label(rt, image, a0); result }?).borrow().text()); text.push_str("|"); text.push_str(({ let a0 = s6.borrow(); rt.enter_call(159); let result = xsh_159_error_param_label(rt, image, a0); result }?).borrow().text()); text.push_str("|"); text.push_str(({ let a0 = s5.borrow(); rt.enter_call(160); let result = xsh_160_error_param_message(rt, image, a0); result }?).borrow().text()); text.push_str("|"); text.push_str(({ let base = s6.clone(); let element = rt.error_value_field(base.borrow(), "message", At(0, 48967, 48980))?.to_owned(); element }).borrow().text()); V::string(text) });
}

fn xsh_162_case_print(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(162);
let len1 = (s1.len() as i64);
{ let mut line = String::new(); let value = { let mut text = String::new(); text.push_str("n="); let part = V::int(s0); rt.show(&mut text, &part, At(0, 49105, 49106))?; text.push_str(" text="); text.push_str(s1); V::string(text) }; rt.show(&mut line, &value, At(0, 49094, 49121))?; rt.print_stdout(&line); }
if (s0 == (7_i64)) { { let mut line = String::new(); let value = { let mut text = String::new(); text.push_str("seven"); V::string(text) }; rt.show(&mut line, &value, At(0, 49135, 49149))?; rt.print_stderr(&line); }
 }
return Ok(rt.add(s0, len1, At(0, 49154, 49173))?);
}

fn xsh_163_case_abort(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(163);
let len1 = (s1.len() as i64);
if (s0 >= (0_i64)) { if (s0 == (7_i64)) { let _ = { let status = (256_i64); return Err(rt.abort(status, At(0, 49315, 49323))) };
 }
return Ok(rt.add(s0, len1, At(0, 49330, 49349))?);
 } else { return Ok({ let status = (2_i64); return Err(rt.abort(status, At(0, 49365, 49372))) });
 }
unreachable!("a body without a value")
}

fn xsh_164_case_defer(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(164);
let len1 = (s1.len() as i64);
let mut s3 = V::empty_list();
if (s0 > rt.sub((0_i64), (100_i64), At(0, 49537, 49541))?) { { match {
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
            let error = rt.defer_failure(exit, At(0, 49608, 49636));
            __failed = true;
            if __cleanup.is_none() && __primary_failed { rt.report_cleanup_error(&error, At(0, 49608, 49636)); } else if __cleanup.is_none() { __cleanup = Some(rt.cleanup_exit_result(error)); } else { rt.report_cleanup_error(&error, At(0, 49608, 49636)); }
        }
    }
}
if __d0 {
    match (|| -> Result<(), Exit> { let _ = { { let item = V::int(s0); rt.list_push(&mut s3, item); }
 };  Ok(()) })() {
        Ok(()) => {}
        Err(exit) => {
            let error = rt.defer_failure(exit, At(0, 49548, 49571));
            __failed = true;
            if __cleanup.is_none() && __primary_failed { rt.report_cleanup_error(&error, At(0, 49548, 49571)); } else if __cleanup.is_none() { __cleanup = Some(rt.cleanup_exit_result(error)); } else { rt.report_cleanup_error(&error, At(0, 49548, 49571)); }
        }
    }
}
match __cleanup { Some(exit) => Err(exit), None => __outcome }
} { Ok(Flow::Normal(value)) => value, Ok(Flow::Return(result)) => { return result }, Ok(Flow::Break) => { unreachable!("break outside a loop") }, Ok(Flow::Continue) => { unreachable!("continue outside a loop") }, Err(exit) => return Err(exit) } } }
return Ok::<V, Exit>(s3);
}

fn xsh_165_case_defer_loop(rt: &mut Runtime<'_>, image: &Image, call_site: CallSite, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(165);
let mut s3 = V::empty_list();
let mut s4 = (0_i64);
while (s4 < (3_i64)) { rt.poll_while(call_site, At(0, 49831, 49948))?; { match {
let mut __d0 = false;
let __outcome: Result<Flow<(), V>, Exit> = (|| -> Result<Flow<(), V>, Exit> {
__d0 = true;
s4 = { let value = (1_i64); rt.add(s4, value, At(0, 49876, 49883))? };
if ((s4 > s0) || (s1 == "stop")) { return Ok(Flow::Break);
 }
{ let item = V::int(rt.add((100_i64), s4, At(0, 49936, 49943))?); rt.list_push(&mut s3, item); }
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
            let error = rt.defer_failure(exit, At(0, 49849, 49872));
            __failed = true;
            if __cleanup.is_none() && __primary_failed { rt.report_cleanup_error(&error, At(0, 49849, 49872)); } else if __cleanup.is_none() { __cleanup = Some(rt.cleanup_exit_result(error)); } else { rt.report_cleanup_error(&error, At(0, 49849, 49872)); }
        }
    }
}
match __cleanup { Some(exit) => Err(exit), None => __outcome }
} { Ok(Flow::Normal(value)) => value, Ok(Flow::Return(result)) => { return result }, Ok(Flow::Break) => { break }, Ok(Flow::Continue) => { continue }, Err(exit) => return Err(exit) } } }
return Ok::<V, Exit>(s3);
}

fn xsh_166_defer_fallible(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(166);
let len1 = (s1.len() as i64);
if (s0 < (0_i64)) { return Err::<i64, Exit>({ let s3 = V::str(s1); { let s4 = s0; raise("Case", "Case", "Failed", vec![("message", s3), ("code", V::int(s4))]) } });
 }
return Ok::<i64, Exit>(rt.add(s0, len1, At(0, 50086, 50105))?);
}

fn xsh_167_case_defer_flow(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(167);
let mut s3 = V::empty_list();
let mut s5 = { let result = { match {
let mut s4: i64 = 0;
let mut __d0 = false;
let mut __d1 = false;
let mut __d2 = false;
let __outcome: Result<Flow<V, V>, Exit> = (|| -> Result<Flow<V, V>, Exit> {
__d0 = true;
__d1 = true;
s4 = match { let a0 = s0; let a1 = s1; rt.enter_call(166); let result = xsh_166_defer_fallible(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 166, At(0, 50365, 50388))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 50365, 50389))) };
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
            let error = rt.defer_failure(exit, At(0, 50394, 50417));
            __failed = true;
            if __cleanup.is_none() && __primary_failed { rt.report_cleanup_error(&error, At(0, 50394, 50417)); } else if __cleanup.is_none() { __cleanup = Some(rt.cleanup_exit_result(error)); } else { rt.report_cleanup_error(&error, At(0, 50394, 50417)); }
        }
    }
}
if __d1 && __failed {
    match (|| -> Result<(), Exit> { let _ = { { let item = V::int((4_i64)); rt.list_push(&mut s3, item); }
 };  Ok(()) })() {
        Ok(()) => {}
        Err(exit) => {
            let error = rt.defer_failure(exit, At(0, 50323, 50349));
            __failed = true;
            if __cleanup.is_none() && __primary_failed { rt.report_cleanup_error(&error, At(0, 50323, 50349)); } else if __cleanup.is_none() { __cleanup = Some(rt.cleanup_exit_result(error)); } else { rt.report_cleanup_error(&error, At(0, 50323, 50349)); }
        }
    }
}
if __d0 {
    match (|| -> Result<(), Exit> { let _ = { { let item = V::int((1_i64)); rt.list_push(&mut s3, item); }
 };  Ok(()) })() {
        Ok(()) => {}
        Err(exit) => {
            let error = rt.defer_failure(exit, At(0, 50296, 50319));
            __failed = true;
            if __cleanup.is_none() && __primary_failed { rt.report_cleanup_error(&error, At(0, 50296, 50319)); } else if __cleanup.is_none() { __cleanup = Some(rt.cleanup_exit_result(error)); } else { rt.report_cleanup_error(&error, At(0, 50296, 50319)); }
        }
    }
}
match __cleanup { Some(exit) => Err(exit), None => __outcome }
} { Ok(Flow::Normal(value)) => Ok::<V, Exit>(value), Ok(Flow::Return(result)) => { return result }, Ok(Flow::Break) => { unreachable!("break outside a loop") }, Ok(Flow::Continue) => { unreachable!("continue outside a loop") }, Err(exit) => Err(exit) } }; rt.settle(result)? };
{ let subject = s5.clone(); match subject.borrow().result_ok(false) { Some(value) => { let mut s6 = value.borrow().int(); return Ok::<V, Exit>({ let mut __items = rt.list_builder(2); let item = s3; __items.splice(item, At(0, 50484, 50490))?; let item = V::int(s6); __items.push(item, At(0, 50492, 50497))?; __items.finish() });
 }, None => { return Ok::<V, Exit>(s3);
 } } }
unreachable!("a body without a value")
}

fn xsh_168_case_try(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(168);
let mut s3 = { let result = { match {
let __outcome: Result<Flow<V, V>, Exit> = (|| -> Result<Flow<V, V>, Exit> {
let value = { V::int({ let left = match { let a0 = s0; let a1 = s1; rt.enter_call(166); let result = xsh_166_defer_fallible(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 166, At(0, 50606, 50629))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 50606, 50630))) }; let right = (1_i64); rt.add(left, right, At(0, 50606, 50634))? }) }; Ok(Flow::Normal(value))
})();
let mut __failed: bool = match &__outcome { Err(exit) => rt.exit_leaves_with_error(exit), Ok(Flow::Return(Err(exit))) => rt.exit_leaves_with_error(exit), _ => false };
let __primary_failed = matches!(&__outcome, Err(_) | Ok(Flow::Return(Err(_))));
let mut __cleanup: Option<Exit> = None;
match __cleanup { Some(exit) => Err(exit), None => __outcome }
} { Ok(Flow::Normal(value)) => Ok::<V, Exit>(value), Ok(Flow::Return(result)) => { return result }, Ok(Flow::Break) => { unreachable!("break outside a loop") }, Ok(Flow::Continue) => { unreachable!("continue outside a loop") }, Err(exit) => Err(exit) } }; rt.settle(result)? };
let mut s4 = { let result = { match {
let __outcome: Result<Flow<V, V>, Exit> = (|| -> Result<Flow<V, V>, Exit> {
let value = { match { let a0 = rt.sub(s0, (2_i64), At(0, 50670, 50675))?; let a1 = s1; rt.enter_call(166); let result = xsh_166_defer_fallible(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 166, At(0, 50655, 50682))) }.map(V::int) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 50655, 50683))) } }; Ok(Flow::Normal(value))
})();
let mut __failed: bool = match &__outcome { Err(exit) => rt.exit_leaves_with_error(exit), Ok(Flow::Return(Err(exit))) => rt.exit_leaves_with_error(exit), _ => false };
let __primary_failed = matches!(&__outcome, Err(_) | Ok(Flow::Return(Err(_))));
let mut __cleanup: Option<Exit> = None;
match __cleanup { Some(exit) => Err(exit), None => __outcome }
} { Ok(Flow::Normal(value)) => Ok::<V, Exit>(value), Ok(Flow::Return(result)) => { return result }, Ok(Flow::Break) => { unreachable!("break outside a loop") }, Ok(Flow::Continue) => { unreachable!("continue outside a loop") }, Err(exit) => Err(exit) } }; rt.settle(result)? };
{ let subject = s3.clone(); match subject.borrow().result_ok(false) { Some(value) => { let mut s5 = value.borrow().int(); return Ok::<V, Exit>(V::list(vec![V::int(s5), match unwrap(s4) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; V::int(rt.sub((0_i64), (1_i64), At(0, 50731, 50733))?) } }]));
 }, None => { return Ok::<V, Exit>(V::list(vec![V::int(rt.sub((0_i64), (1_i64), At(0, 50749, 50751))?), V::int((2_i64))]));
 } } }
unreachable!("a body without a value")
}

fn xsh_169_defer_action_fails(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<(), Exit> {
let _profile_frame = rt.profile_frame(169);
if (s0 < (0_i64)) { return Err::<(), Exit>({ let s3 = V::str(s1); { let s4 = s0; raise("Case", "Case", "Failed", vec![("message", s3), ("code", V::int(s4))]) } });
 }
return Ok::<(), Exit>(());
}

fn xsh_170_case_defer_failure(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(170);
let len1 = (s1.len() as i64);
{
let mut __d0 = false;
let __outcome: Result<Flow<(), i64>, Exit> = (|| -> Result<Flow<(), i64>, Exit> {
__d0 = true;
if (s0 == (7_i64)) { return Ok(Flow::Return(Err::<i64, Exit>({ let s3 = image.constants[157].clone(); { let s4 = s0; raise("Case", "Case", "Failed", vec![("message", s3.clone()), ("code", V::int(s4))]) } })));
 }
return Ok(Flow::Return(Ok::<i64, Exit>(len1)));
Ok(Flow::Normal(()))
})();
let mut __failed: bool = match &__outcome { Err(exit) => rt.exit_leaves_with_error(exit), Ok(Flow::Return(Err(exit))) => rt.exit_leaves_with_error(exit), _ => false };
let __primary_failed = matches!(&__outcome, Err(_) | Ok(Flow::Return(Err(_))));
let mut __cleanup: Option<Exit> = None;
if __d0 {
    match (|| -> Result<(), Exit> { let _ = match { let a0 = s0; let a1 = s1; rt.enter_call(169); let result = xsh_169_defer_action_fails(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 169, At(0, 51050, 51077))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 51050, 51077))) };  Ok(()) })() {
        Ok(()) => {}
        Err(exit) => {
            let error = rt.defer_failure(exit, At(0, 51044, 51078));
            __failed = true;
            if __cleanup.is_none() && __primary_failed { rt.report_cleanup_error(&error, At(0, 51044, 51078)); } else if __cleanup.is_none() { __cleanup = Some(rt.cleanup_exit_result(error)); } else { rt.report_cleanup_error(&error, At(0, 51044, 51078)); }
        }
    }
}
if let Some(exit) = __cleanup { return Err(exit); } match __outcome { Ok(Flow::Normal(())) => {}, Ok(Flow::Return(result)) => { return result }, Ok(Flow::Break) => { unreachable!("break outside a loop") }, Ok(Flow::Continue) => { unreachable!("continue outside a loop") }, Err(exit) => return Err(exit) }
}
unreachable!("a body without a value")
}

fn xsh_171_case_defer_block_failure(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(171);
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
    match (|| -> Result<(), Exit> { let _ = { match { let a0 = s0; let a1 = s1; rt.enter_call(169); let result = xsh_169_defer_action_fails(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 169, At(0, 51251, 51278))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 51251, 51278))) };
 };  Ok(()) })() {
        Ok(()) => {}
        Err(exit) => {
            let error = rt.defer_failure(exit, At(0, 51243, 51281));
            __failed = true;
            if __cleanup.is_none() && __primary_failed { rt.report_cleanup_error(&error, At(0, 51243, 51281)); } else if __cleanup.is_none() { __cleanup = Some(rt.cleanup_exit_result(error)); } else { rt.report_cleanup_error(&error, At(0, 51243, 51281)); }
        }
    }
}
if let Some(exit) = __cleanup { return Err(exit); } match __outcome { Ok(Flow::Normal(())) => {}, Ok(Flow::Return(result)) => { return result }, Ok(Flow::Break) => { unreachable!("break outside a loop") }, Ok(Flow::Continue) => { unreachable!("continue outside a loop") }, Err(exit) => return Err(exit) }
}
unreachable!("a body without a value")
}

fn xsh_172_case_defer_return(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(172);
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
    match (|| -> Result<(), Exit> { let _ = { if (s0 == (0_i64)) { let _ = { let status = (4_i64); return Err(rt.abort(status, At(0, 51385, 51391))) };
 }
 };  Ok(()) })() {
        Ok(()) => {}
        Err(exit) => {
            let error = rt.defer_failure(exit, At(0, 51377, 51406));
            __failed = true;
            if __cleanup.is_none() && __primary_failed { rt.report_cleanup_error(&error, At(0, 51377, 51406)); } else if __cleanup.is_none() { __cleanup = Some(rt.cleanup_exit_result(error)); } else { rt.report_cleanup_error(&error, At(0, 51377, 51406)); }
        }
    }
}
if let Some(exit) = __cleanup { return Err(exit); } match __outcome { Ok(Flow::Normal(())) => {}, Ok(Flow::Return(result)) => { return result }, Ok(Flow::Break) => { unreachable!("break outside a loop") }, Ok(Flow::Continue) => { unreachable!("continue outside a loop") }, Err(exit) => return Err(exit) }
}
unreachable!("a body without a value")
}

fn xsh_173_defer_box_copy(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>, s1: i64) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(173);
{
let mut s3: V = V::unit();
let mut __d0 = false;
let __outcome: Result<Flow<(), i64>, Exit> = (|| -> Result<Flow<(), i64>, Exit> {
s3 = s0.to_owned();
__d0 = true;
{ let item = V::int((100_i64)); image.shape16.push(&mut s3, 0, item, At(0, 51616, 51635))?; }
return Ok(Flow::Return(Ok::<i64, Exit>(rt.add(image.shape16.field(s3.borrow(), 0, At(0, 51640, 51649))?.list_int_count(), (image.shape16.field(s3.borrow(), 1, At(0, 51658, 51667))?.text().len() as i64), At(0, 51640, 51678))?)));
Ok(Flow::Normal(()))
})();
let mut __failed: bool = match &__outcome { Err(exit) => rt.exit_leaves_with_error(exit), Ok(Flow::Return(Err(exit))) => rt.exit_leaves_with_error(exit), _ => false };
let __primary_failed = matches!(&__outcome, Err(_) | Ok(Flow::Return(Err(_))));
let mut __cleanup: Option<Exit> = None;
if __d0 {
    match (|| -> Result<(), Exit> { let _ = { { let item = V::int(s1); image.shape16.push(&mut s3, 0, item, At(0, 51595, 51611))?; }
 };  Ok(()) })() {
        Ok(()) => {}
        Err(exit) => {
            let error = rt.defer_failure(exit, At(0, 51587, 51614));
            __failed = true;
            if __cleanup.is_none() && __primary_failed { rt.report_cleanup_error(&error, At(0, 51587, 51614)); } else if __cleanup.is_none() { __cleanup = Some(rt.cleanup_exit_result(error)); } else { rt.report_cleanup_error(&error, At(0, 51587, 51614)); }
        }
    }
}
if let Some(exit) = __cleanup { return Err(exit); } match __outcome { Ok(Flow::Normal(())) => {}, Ok(Flow::Return(result)) => { return result }, Ok(Flow::Break) => { unreachable!("break outside a loop") }, Ok(Flow::Continue) => { unreachable!("continue outside a loop") }, Err(exit) => return Err(exit) }
}
unreachable!("a body without a value")
}

fn xsh_174_case_defer_taken(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(174);
let len1 = (s1.len() as i64);
let mut s3 = { let f0 = V::list(vec![V::int(s0)]); let f1 = V::str(s1); image.shape16.record([f0, f1]) };
return { let a0 = s3.borrow(); let a1 = len1; rt.enter_call(173); let result = xsh_173_defer_box_copy(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 173, At(0, 51778, 51814))) };
}

fn xsh_175_case_module_unpack(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(175);
let mut s3 = V::bytes(s1.as_bytes());
let mut s4 = (if (s0 < (1_i64)) { { (2_i64) } } else if (s0 > (8_i64)) { { (8_i64) } } else { { s0 } });
let mut s5 = (if (s0 < (0_i64)) { { (0_i64) } } else if (s0 > (3_i64)) { { (3_i64) } } else { { s0 } });
let mut s6 = match unwrap({ let a0 = s3.clone(); let a1 = V::int(s4); let a2 = V::int(s5); rt.module_call(RuntimeOp::BytesUnpackBe, vec![Some(a0), Some(a1), Some(a2)], At(0, 52177, 52213), 0u8) }?).map(|value| value.borrow().int()) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 52177, 52214))) };
let mut s7 = match unwrap({ let a0 = s3.clone(); let a1 = V::int((2_i64)); let a2 = V::int(s5); rt.module_call(RuntimeOp::BytesUnpackLe, vec![Some(a0), Some(a1), Some(a2)], At(0, 52230, 52262), 0u8) }?).map(|value| value.borrow().int()) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 52230, 52263))) };
let mut s8 = match unwrap({ let a0 = s3.clone(); let a1 = V::int((2_i64)); rt.module_call(RuntimeOp::BytesUnpackBe, vec![Some(a0), Some(a1)], At(0, 52282, 52306), 0u8) }?).map(|value| value.borrow().int()) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 52282, 52307))) };
return Ok::<V, Exit>({ let mut items = Vec::with_capacity(6); let item = V::int(s6); items.push(item); let item = V::int(s7); items.push(item); let item = V::int(s8); items.push(item); let item = V::int(s4); items.push(item); let item = V::int(s5); items.push(item); let item = V::int(s3.borrow().bytes_count()); items.push(item); V::list(items) });
}

fn xsh_176_case_module_crypto(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(176);
let mut s3 = image.constants[158].clone();
let mut s4 = V::bytes(s1.as_bytes());
let mut s5 = match unwrap({ let a0 = s3.clone(); rt.module_call(RuntimeOp::CryptoEd25519Public, vec![Some(a0)], At(0, 52530, 52557), 0u8) }?) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[68].clone() } };
let mut s6 = match unwrap({ let a0 = s3.clone(); let a1 = s4.clone(); rt.module_call(RuntimeOp::CryptoEd25519Sign, vec![Some(a0), Some(a1)], At(0, 52583, 52617), 0u8) }?) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[68].clone() } };
let mut s7 = match unwrap({ let a0 = s4.clone(); let a1 = s5.clone(); let a2 = s6.clone(); rt.module_call(RuntimeOp::CryptoEd25519Verify, vec![Some(a0), Some(a1), Some(a2)], At(0, 52642, 52691), 0u8) }?).map(|value| value.borrow().bool()) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; false } };
let mut s8 = match unwrap({ let a0 = rt.bytes_concat((V::list(vec![s4.clone(), image.constants[159].clone()])).borrow(), At(0, 52740, 52769))?; let a1 = s5.clone(); let a2 = s6.clone(); rt.module_call(RuntimeOp::CryptoEd25519Verify, vec![Some(a0), Some(a1), Some(a2)], At(0, 52718, 52789), 0u8) }?).map(|value| value.borrow().bool()) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; false } };
let mut s9 = match unwrap({ let a0 = s4.clone(); let a1 = image.constants[160].clone(); let a2 = s6.clone(); rt.module_call(RuntimeOp::CryptoEd25519Verify, vec![Some(a0), Some(a1), Some(a2)], At(0, 52815, 52866), 0u8) }?).map(|value| value.borrow().bool()) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; false } };
let mut s10 = match unwrap({ let a0 = s3.clone(); rt.module_call(RuntimeOp::CryptoX25519Public, vec![Some(a0)], At(0, 52892, 52918), 0u8) }?) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[68].clone() } };
let mut s11 = match rt.bytes_from_ints(image.constants[161].borrow(), At(0, 52938, 53035)) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[68].clone() } };
let mut s12 = match rt.bytes_from_ints(image.constants[162].borrow(), At(0, 53055, 53216)) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[68].clone() } };
let mut s13 = match unwrap({ let a0 = s11.clone(); let a1 = image.constants[163].clone(); let a2 = s12.clone(); rt.module_call(RuntimeOp::CryptoHmacSha256Verify, vec![Some(a0), Some(a1), Some(a2)], At(0, 53240, 53288), 0u8) }?).map(|value| value.borrow().bool()) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; false } };
let mut s14 = match unwrap({ let a0 = s11.clone(); let a1 = image.constants[164].clone(); let a2 = s12.clone(); rt.module_call(RuntimeOp::CryptoHmacSha256Verify, vec![Some(a0), Some(a1), Some(a2)], At(0, 53315, 53364), 0u8) }?).map(|value| value.borrow().bool()) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; false } };
return Ok({ let mut items = Vec::with_capacity(7); let item = V::bool(s7); items.push(item); let item = V::bool(s8); items.push(item); let item = V::bool(s9); items.push(item); let item = V::bool((s10.borrow().bytes_count() == (32_i64))); items.push(item); let item = V::bool(s13); items.push(item); let item = V::bool(s14); items.push(item); let item = V::bool((s0 < (0_i64))); items.push(item); V::list(items) });
}

fn xsh_177_case_module_hmac(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(177);
let mut s3 = match rt.bytes_from_ints(image.constants[161].borrow(), At(0, 53540, 53637)) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 53540, 53638))) };
let mut s4 = match unwrap({ let a0 = s3.clone(); let a1 = V::bytes(s1.as_bytes()); rt.module_call(RuntimeOp::CryptoHmacSha256, vec![Some(a0), Some(a1)], At(0, 53654, 53700), 0u8) }?) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 53654, 53701))) };
let _ = s4.clone();
let mut s5 = match rt.bytes_from_ints(image.constants[162].borrow(), At(0, 53731, 53892)) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 53731, 53893))) };
let mut s6 = match unwrap({ let a0 = s3.clone(); let a1 = image.constants[163].clone(); let a2 = s5.clone(); rt.module_call(RuntimeOp::CryptoHmacSha256Verify, vec![Some(a0), Some(a1), Some(a2)], At(0, 53910, 53958), 0u8) }?).map(|value| value.borrow().bool()) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 53910, 53959))) };
let mut s7 = match unwrap({ let a0 = s3.clone(); let a1 = V::bytes(s1.as_bytes()); let a2 = s5.clone(); rt.module_call(RuntimeOp::CryptoHmacSha256Verify, vec![Some(a0), Some(a1), Some(a2)], At(0, 53977, 54035), 0u8) }?).map(|value| value.borrow().bool()) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 53977, 54036))) };
return Ok::<V, Exit>(V::list(vec![V::bool(s6), V::bool(s7), V::bool((s1 == "Hi There")), V::bool((s0 < (0_i64)))]));
}

fn xsh_178_case_module_json(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(178);
let mut s3 = { let f0 = V::int(s0); let f1 = V::str(s1); let f2 = V::bool((s1 == "")); let f3 = V::list(vec![V::bool((s0 > (0_i64))), V::bool((s0 < (3_i64)))]); image.shape17.record([f0, f2, f3, f1]) };
let mut s4 = match unwrap({ let a0 = s3.clone(); rt.module_call(RuntimeOp::JsonEncode, vec![Some(a0)], At(0, 54257, 54275), 0u8) }?) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 54257, 54276))) };
let mut s7 = match unwrap({ let a0 = s3.clone(); let a1 = V::bool(true); rt.module_call(RuntimeOp::JsonEncode, vec![Some(a0), Some(a1)], At(0, 54292, 54324), 0u8) }?) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 54292, 54325))) };
let mut s11 = match unwrap({ let a0 = s3.clone(); let a1 = V::bool(true); let a2 = V::bool(true); rt.module_call(RuntimeOp::JsonEncode, vec![Some(a0), Some(a1), Some(a2)], At(0, 54340, 54392), 0u8) }?) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 54340, 54393))) };
let mut s14 = match unwrap({ let a0 = s3.clone(); let a3 = V::bool(true); rt.module_call(RuntimeOp::JsonEncode, vec![Some(a0), None, None, Some(a3)], At(0, 54409, 54441), 0u8) }?) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 54409, 54442))) };
let mut s17 = match unwrap({ let a0 = s3.clone(); let a4 = image.constants[165].clone(); rt.module_call(RuntimeOp::JsonEncode, vec![Some(a0), None, None, None, Some(a4)], At(0, 54459, 54509), 0u8) }?) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 54459, 54510))) };
return Ok::<V, Exit>({ let mut items = Vec::with_capacity(5); let item = s4; items.push(item); let item = s7; items.push(item); let item = s11; items.push(item); let item = s14; items.push(item); let item = s17; items.push(item); V::list(items) });
}

fn xsh_179_case_module_hash(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(179);
let mut s3 = V::bytes(s1.as_bytes());
let _ = { let a0 = s3.clone(); rt.module_call(RuntimeOp::HashSha256, vec![Some(a0)], At(0, 54661, 54678), 0u8) }?;
let mut s4 = { { let a0 = s3.clone(); rt.module_call(RuntimeOp::HashCrc32, vec![Some(a0)], At(0, 54691, 54707), 0u8) }?.borrow().int() };
return Ok(V::list(vec![V::int(s4), V::int(s3.borrow().bytes_count()), V::int(s0)]));
}

fn xsh_180_case_module_net_constants(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(180);
let len1 = (s1.len() as i64);
let mut s3 = { rt.module_call(RuntimeOp::LinuxNetConstants, vec![], At(0, 54817, 54838), 0u8) }?;
return Ok({ let mut items = Vec::with_capacity(10); let item = V::int(image.shape18.field(s3.borrow(), 0, At(0, 54842, 54859))?.int()); items.push(item); let item = V::int(image.shape18.field(s3.borrow(), 1, At(0, 54861, 54879))?.int()); items.push(item); let item = V::int(image.shape18.field(s3.borrow(), 322, At(0, 54881, 54902))?.int()); items.push(item); let item = V::int(image.shape18.field(s3.borrow(), 317, At(0, 54904, 54924))?.int()); items.push(item); let item = V::int(image.shape18.field(s3.borrow(), 329, At(0, 54929, 54949))?.int()); items.push(item); let item = V::int(image.shape18.field(s3.borrow(), 359, At(0, 54951, 54972))?.int()); items.push(item); let item = V::int(image.shape18.field(s3.borrow(), 192, At(0, 54974, 54997))?.int()); items.push(item); let item = V::int(image.shape18.field(s3.borrow(), 191, At(0, 54999, 55026))?.int()); items.push(item); let item = (if (s0 < (0_i64)) { { V::int((0_i64)) } } else { { V::int(s0) } }); items.push(item); let item = V::int(len1); items.push(item); V::list(items) });
}

fn xsh_181_case_module_path(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(181);
let mut s3 = V::bytes(s1.as_bytes());
let mut s4 = V::empty_list();
{ let subject = { let result = unwrap({ let a0 = s3.clone(); rt.module_call(RuntimeOp::PathParseBytes, vec![Some(a0)], At(0, 55206, 55227), 0u8) }?); rt.settle(result)? }; if let Some(value) = subject.borrow().result_ok(false) { let mut s5 = value; { let value = V::list(vec![V::int((1_i64)), V::int((({ let a0 = s5.borrow(); rt.path_method(a0, "display", vec![], At(0, 55259, 55273))? }).borrow().text().len() as i64))]); rt.list_extend(&mut s4, &value); }
 } else if let Some(value) = subject.borrow().result_err(false) { let mut s6 = value; { let value = V::list(vec![V::int((0_i64)), V::int((({ let base = s6.clone(); let element = rt.error_value_field(base.borrow(), "message", At(0, 55319, 55332))?.to_owned(); element }).borrow().text().len() as i64))]); rt.list_extend(&mut s4, &value); }
 } else { unreachable!("a match that names every variant") } }
let mut s7 = match rt.bytes_from_ints(image.constants[166].borrow(), At(0, 55363, 55391)) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 55363, 55392))) };
{ let subject = { let result = unwrap({ let a0 = s7.clone(); rt.module_call(RuntimeOp::PathParseBytes, vec![Some(a0)], At(0, 55413, 55434), 0u8) }?); rt.settle(result)? }; match subject.borrow().result_ok(false) { Some(value) => { let mut s8 = value; { let value = V::list(vec![V::int((2_i64)), V::int((({ let a0 = s8.borrow(); rt.path_method(a0, "display", vec![], At(0, 55452, 55466))? }).borrow().text().len() as i64))]); rt.list_extend(&mut s4, &value); }
 }, None => { { let item = V::int((3_i64)); rt.list_push(&mut s4, item); }
 } } }
let mut s9 = match unwrap({ let a0 = image.constants[68].clone(); rt.module_call(RuntimeOp::PathParseBytes, vec![Some(a0)], At(0, 55523, 55534), 0u8) }?) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 55523, 55534))) };
{ let value = V::list(vec![V::int((({ let a0 = s9.borrow(); rt.path_method(a0, "display", vec![], At(0, 55545, 55560))? }).borrow().text().len() as i64)), (if (s0 < (0_i64)) { { V::int((0_i64)) } } else { { V::int(s0) } })]); rt.list_extend(&mut s4, &value); }
return Ok::<V, Exit>(s4);
}

fn xsh_182_case_hybrid_module_time(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(182);
let len1 = (s1.len() as i64);
let mut s3 = rt.sub(s0, s0, At(0, 55825, 55830))?;
match unwrap({ let a0 = { let a0 = V::int(s3); rt.module_call(RuntimeOp::TimeMillis, vec![Some(a0)], At(0, 55844, 55861), 0u8) }?; rt.module_call(RuntimeOp::TimeSleep, vec![Some(a0)], At(0, 55833, 55862), 16u8) }?).map(|_| ()) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 55833, 55863))) };
return Ok::<V, Exit>(V::list(vec![V::int(s0), V::int(len1)]));
}

fn xsh_183_case_hybrid_module_path_kind(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(183);
let len1 = (s1.len() as i64);
let mut s3 = match unwrap({ rt.module_call(RuntimeOp::FsCwd, vec![], At(0, 56000, 56008), 1u8) }?) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 56000, 56009))) };
let mut s4 = match unwrap({ let a0 = s3.clone(); rt.module_call(RuntimeOp::FsPathKind, vec![Some(a0)], At(0, 56023, 56033), 1u8) }?) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[1].clone() } };
return Ok::<V, Exit>(V::list(vec![(if same(s4.borrow(), image.constants[167].borrow()) { { V::int((1_i64)) } } else { { V::int((0_i64)) } }), V::int(s0), V::int(len1)]));
}

fn xsh_184_case_hybrid_module_io(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(184);
let len1 = (s1.len() as i64);
match unwrap({ rt.module_call(RuntimeOp::IoFlushStdout, vec![], At(0, 56199, 56216), 64u8) }?).map(|_| ()) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 56199, 56217))) };
return Ok::<V, Exit>(V::list(vec![V::int(s0), V::int(len1)]));
}

fn xsh_185_case_hybrid_module_process(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(185);
let len1 = (s1.len() as i64);
let mut s3 = match unwrap({ rt.module_call(RuntimeOp::ProcessCurrentPid, vec![], At(0, 56357, 56378), 4u8) }?).map(|value| value.borrow().int()) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 56357, 56379))) };
return Ok::<V, Exit>(V::list(vec![(if (s3 > (0_i64)) { { V::int((1_i64)) } } else { { V::int((0_i64)) } }), V::int(s0), V::int(len1)]));
}

pub const NATIVE: &[Native<Image>] = &[
    Native { index: 0, name: "case_copies", depth: 1, fallible: true, run: |rt, image, args| { let call_site = rt.entry_call_site(); xsh_0_case_copies(rt, image, call_site, args.at(0).int(), args.at(1).text()) }, boundaries: &[] },
    Native { index: 1, name: "checked", depth: 1, fallible: true, run: |rt, image, args| xsh_1_checked(rt, image, args.at(0).int()).map(V::int), boundaries: &[] },
    Native { index: 2, name: "case_kept_result", depth: 2, fallible: true, run: |rt, image, args| xsh_2_case_kept_result(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 3, name: "case_result_items", depth: 2, fallible: true, run: |rt, image, args| xsh_3_case_result_items(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 4, name: "case_result_choice", depth: 2, fallible: true, run: |rt, image, args| xsh_4_case_result_choice(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 5, name: "case_result_record", depth: 2, fallible: false, run: |rt, image, args| xsh_5_case_result_record(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 6, name: "case_unsigned_let", depth: 1, fallible: false, run: |rt, image, args| xsh_6_case_unsigned_let(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 7, name: "case_unsigned_assign", depth: 1, fallible: false, run: |rt, image, args| xsh_7_case_unsigned_assign(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 8, name: "case_parts", depth: 1, fallible: false, run: |rt, image, args| xsh_8_case_parts(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 9, name: "case_call_order", depth: 2, fallible: true, run: |rt, image, args| xsh_9_case_call_order(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 10, name: "case_written_list", depth: 1, fallible: false, run: |rt, image, args| xsh_10_case_written_list(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 11, name: "case_kept_items", depth: 1, fallible: false, run: |rt, image, args| xsh_11_case_kept_items(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 12, name: "case_guard", depth: 1, fallible: false, run: |rt, image, args| xsh_12_case_guard(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 13, name: "case_find", depth: 1, fallible: false, run: |rt, image, args| xsh_13_case_find(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 14, name: "case_edges", depth: 1, fallible: false, run: |rt, image, args| xsh_14_case_edges(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 15, name: "propagated", depth: 2, fallible: true, run: |rt, image, args| xsh_15_propagated(rt, image, args.at(0).int()).map(V::int), boundaries: &[] },
    Native { index: 16, name: "returned", depth: 3, fallible: true, run: |rt, image, args| xsh_16_returned(rt, image, args.at(0).int()).map(V::int), boundaries: &[] },
    Native { index: 17, name: "held", depth: 3, fallible: true, run: |rt, image, args| xsh_17_held(rt, image, args.at(0).int()).map(V::int), boundaries: &[] },
    Native { index: 18, name: "stated", depth: 4, fallible: true, run: |rt, image, args| xsh_18_stated(rt, image, args.at(0).int()).map(|()| V::unit()), boundaries: &[] },
    Native { index: 19, name: "case_path_returned", depth: 4, fallible: true, run: |rt, image, args| xsh_19_case_path_returned(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 20, name: "case_path_kept", depth: 4, fallible: true, run: |rt, image, args| xsh_20_case_path_kept(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 21, name: "case_path_stated", depth: 5, fallible: true, run: |rt, image, args| xsh_21_case_path_stated(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 22, name: "case_path_handled", depth: 4, fallible: true, run: |rt, image, args| xsh_22_case_path_handled(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 23, name: "case_path_unpropagated", depth: 4, fallible: true, run: |rt, image, args| xsh_23_case_path_unpropagated(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 24, name: "case_spin", depth: 1, fallible: false, run: |rt, image, args| { let call_site = rt.entry_call_site(); xsh_24_case_spin(rt, image, call_site, args.at(0).int(), args.at(1).text()).map(V::int) }, boundaries: &[] },
    Native { index: 25, name: "size_of", depth: 1, fallible: false, run: |rt, image, args| xsh_25_size_of(rt, image, args.at(0).text(), args.or(1, &image.constants[4]).int(), args.or(2, &image.constants[5])), boundaries: &[] },
    Native { index: 26, name: "moved", depth: 1, fallible: false, run: |rt, image, args| xsh_26_moved(rt, image, args.at(0).to_owned(), args.at(1).int(), args.or(2, &image.constants[6]).text()), boundaries: &[] },
    Native { index: 27, name: "size_name", depth: 1, fallible: false, run: |rt, image, args| xsh_27_size_name(rt, image, args.at(0)), boundaries: &[] },
    Native { index: 28, name: "case_variants", depth: 2, fallible: false, run: |rt, image, args| xsh_28_case_variants(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 29, name: "case_record_stores", depth: 2, fallible: false, run: |rt, image, args| xsh_29_case_record_stores(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 30, name: "wound", depth: 1, fallible: false, run: |rt, image, args| xsh_30_wound(rt, image, args.at(0).to_owned(), args.at(1).int()), boundaries: &[] },
    Native { index: 31, name: "case_record_handed", depth: 2, fallible: false, run: |rt, image, args| xsh_31_case_record_handed(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 32, name: "case_bytes", depth: 1, fallible: false, run: |rt, image, args| xsh_32_case_bytes(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 33, name: "case_byte_overflow", depth: 1, fallible: false, run: |rt, image, args| xsh_33_case_byte_overflow(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 34, name: "case_division", depth: 1, fallible: false, run: |rt, image, args| xsh_34_case_division(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 35, name: "case_regex", depth: 1, fallible: false, run: |rt, image, args| xsh_35_case_regex(rt, image, args.at(0).int(), args.at(1).text()).map(V::bool), boundaries: &[] },
    Native { index: 36, name: "case_numbers", depth: 1, fallible: false, run: |rt, image, args| xsh_36_case_numbers(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 37, name: "lookup", depth: 1, fallible: false, run: |rt, image, args| xsh_37_lookup(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 38, name: "case_optional_binding", depth: 2, fallible: false, run: |rt, image, args| xsh_38_case_optional_binding(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 39, name: "case_from_end", depth: 1, fallible: false, run: |rt, image, args| xsh_39_case_from_end(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 40, name: "case_decode", depth: 1, fallible: false, run: |rt, image, args| xsh_40_case_decode(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 41, name: "case_decode_error", depth: 1, fallible: true, run: |rt, image, args| xsh_41_case_decode_error(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 42, name: "case_ranges", depth: 1, fallible: false, run: |rt, image, args| xsh_42_case_ranges(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 43, name: "case_range_ends", depth: 1, fallible: false, run: |rt, image, args| xsh_43_case_range_ends(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 44, name: "case_map_index", depth: 1, fallible: false, run: |rt, image, args| xsh_44_case_map_index(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 45, name: "case_join", depth: 1, fallible: false, run: |rt, image, args| xsh_45_case_join(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 46, name: "case_constant_records", depth: 1, fallible: false, run: |rt, image, args| xsh_46_case_constant_records(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 49, name: "case_record_field_order", depth: 1, fallible: false, run: |rt, image, args| xsh_49_case_record_field_order(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 50, name: "record_list_item", depth: 1, fallible: true, run: |rt, image, args| xsh_50_record_list_item(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 51, name: "case_record_direct_list", depth: 2, fallible: true, run: |rt, image, args| xsh_51_case_record_direct_list(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 52, name: "record_mixed_item", depth: 1, fallible: true, run: |rt, image, args| xsh_52_record_mixed_item(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 53, name: "case_record_mixed_consumer", depth: 2, fallible: true, run: |rt, image, args| xsh_53_case_record_mixed_consumer(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 54, name: "record_narrow", depth: 1, fallible: false, run: |rt, image, args| xsh_54_record_narrow(rt, image, args.at(0)), boundaries: &[] },
    Native { index: 55, name: "case_record_width", depth: 2, fallible: false, run: |rt, image, args| xsh_55_case_record_width(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 56, name: "long_list_item", depth: 1, fallible: true, run: |rt, image, args| xsh_56_long_list_item(rt, image, args.at(0).int(), args.at(1).int(), args.at(2).text()), boundaries: &[] },
    Native { index: 57, name: "case_long_list", depth: 2, fallible: true, run: |rt, image, args| xsh_57_case_long_list(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 58, name: "case_long_nested", depth: 1, fallible: false, run: |rt, image, args| xsh_58_case_long_nested(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 59, name: "case_long_record_snapshots", depth: 2, fallible: false, run: |rt, image, args| xsh_59_case_long_record_snapshots(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 60, name: "case_list_shapes", depth: 1, fallible: false, run: |rt, image, args| xsh_60_case_list_shapes(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 61, name: "long_word", depth: 1, fallible: false, run: |rt, image, args| xsh_61_long_word(rt, image, args.or(0, &image.constants[31]).int(), args.or(1, &image.constants[32]).text()), boundaries: &[] },
    Native { index: 62, name: "case_long_checks_defaults", depth: 2, fallible: true, run: |rt, image, args| xsh_62_case_long_checks_defaults(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 63, name: "case_word_ops", depth: 1, fallible: false, run: |rt, image, args| xsh_63_case_word_ops(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 64, name: "case_word_shift_count", depth: 1, fallible: false, run: |rt, image, args| xsh_64_case_word_shift_count(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 65, name: "case_bytes_reads", depth: 1, fallible: false, run: |rt, image, args| xsh_65_case_bytes_reads(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 66, name: "case_bytes_sum", depth: 1, fallible: false, run: |rt, image, args| xsh_66_case_bytes_sum(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 67, name: "case_bytes_slice", depth: 1, fallible: false, run: |rt, image, args| xsh_67_case_bytes_slice(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 68, name: "case_bytes_pack", depth: 1, fallible: true, run: |rt, image, args| xsh_68_case_bytes_pack(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 69, name: "case_bytes_pack_errors", depth: 1, fallible: false, run: |rt, image, args| xsh_69_case_bytes_pack_errors(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 70, name: "error_make", depth: 1, fallible: false, run: |rt, image, args| xsh_70_error_make(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 71, name: "case_error_raised", depth: 2, fallible: true, run: |rt, image, args| xsh_71_case_error_raised(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 72, name: "case_error_branch", depth: 1, fallible: true, run: |rt, image, args| xsh_72_case_error_branch(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 73, name: "case_error_fallback", depth: 3, fallible: false, run: |rt, image, args| xsh_73_case_error_fallback(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 74, name: "case_discard_comp", depth: 1, fallible: false, run: |rt, image, args| xsh_74_case_discard_comp(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 75, name: "case_bytes_module", depth: 1, fallible: true, run: |rt, image, args| xsh_75_case_bytes_module(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 76, name: "case_bytes_module_errors", depth: 1, fallible: false, run: |rt, image, args| xsh_76_case_bytes_module_errors(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 77, name: "frame_size_sum", depth: 1, fallible: false, run: |rt, image, args| xsh_77_frame_size_sum(rt, image, args.at(0)).map(V::int), boundaries: &[] },
    Native { index: 78, name: "frame_rank", depth: 1, fallible: false, run: |rt, image, args| xsh_78_frame_rank(rt, image, args.at(0)).map(V::int), boundaries: &[] },
    Native { index: 79, name: "case_variant_patterns", depth: 2, fallible: false, run: |rt, image, args| xsh_79_case_variant_patterns(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 80, name: "case_variant_fields", depth: 1, fallible: false, run: |rt, image, args| xsh_80_case_variant_fields(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 81, name: "variant_helper", depth: 1, fallible: false, run: |rt, image, args| xsh_81_variant_helper(rt, image, args.at(0).int()).map(V::int), boundaries: &[] },
    Native { index: 82, name: "case_variant_call", depth: 2, fallible: false, run: |rt, image, args| xsh_82_case_variant_call(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 83, name: "case_record_spread", depth: 1, fallible: false, run: |rt, image, args| xsh_83_case_record_spread(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 84, name: "case_const_spread", depth: 1, fallible: false, run: |rt, image, args| xsh_84_case_const_spread(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 85, name: "pick_index", depth: 1, fallible: false, run: |rt, image, args| xsh_85_pick_index(rt, image, args.at(0).int()).map(V::int), boundaries: &[] },
    Native { index: 86, name: "pick_key", depth: 1, fallible: false, run: |rt, image, args| xsh_86_pick_key(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 87, name: "pick_bytes", depth: 1, fallible: false, run: |rt, image, args| xsh_87_pick_bytes(rt, image, args.at(0).int()), boundaries: &[] },
    Native { index: 88, name: "case_method_call_args", depth: 2, fallible: true, run: |rt, image, args| xsh_88_case_method_call_args(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 89, name: "case_list_slice", depth: 1, fallible: false, run: |rt, image, args| xsh_89_case_list_slice(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 90, name: "case_bytes_loop_slice", depth: 1, fallible: false, run: |rt, image, args| xsh_90_case_bytes_loop_slice(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 91, name: "case_str_map", depth: 1, fallible: false, run: |rt, image, args| xsh_91_case_str_map(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 92, name: "case_compound_stores", depth: 1, fallible: false, run: |rt, image, args| xsh_92_case_compound_stores(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 93, name: "case_str_methods", depth: 1, fallible: true, run: |rt, image, args| xsh_93_case_str_methods(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 94, name: "pick_rel", depth: 1, fallible: false, run: |rt, image, args| xsh_94_pick_rel(rt, image, args.at(0), args.at(1).int()), boundaries: &[] },
    Native { index: 95, name: "case_utf8_nullmatch", depth: 2, fallible: true, run: |rt, image, args| xsh_95_case_utf8_nullmatch(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 96, name: "case_pipelines", depth: 1, fallible: false, run: |rt, image, args| xsh_96_case_pipelines(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 97, name: "problem_of", depth: 1, fallible: true, run: |rt, image, args| xsh_97_problem_of(rt, image, args.at(0).int()).map(V::int), boundaries: &[] },
    Native { index: 98, name: "problem_size", depth: 1, fallible: false, run: |rt, image, args| xsh_98_problem_size(rt, image, args.at(0)).map(V::int), boundaries: &[] },
    Native { index: 99, name: "problem_result_size", depth: 1, fallible: false, run: |rt, image, args| xsh_99_problem_result_size(rt, image, args.at(0)).map(V::int), boundaries: &[] },
    Native { index: 100, name: "problem_text", depth: 1, fallible: false, run: |rt, image, args| xsh_100_problem_text(rt, image, args.at(0), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 101, name: "case_error_patterns", depth: 2, fallible: false, run: |rt, image, args| xsh_101_case_error_patterns(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 102, name: "case_path_stores", depth: 1, fallible: false, run: |rt, image, args| xsh_102_case_path_stores(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 103, name: "tag_name", depth: 1, fallible: false, run: |rt, image, args| xsh_103_tag_name(rt, image, args.at(0).text()), boundaries: &[] },
    Native { index: 104, name: "code_of", depth: 1, fallible: false, run: |rt, image, args| xsh_104_code_of(rt, image, args.at(0).text(), args.at(1).int()).map(V::int), boundaries: &[] },
    Native { index: 105, name: "case_str_match", depth: 2, fallible: false, run: |rt, image, args| xsh_105_case_str_match(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 106, name: "find_limit", depth: 1, fallible: false, run: |rt, image, args| xsh_106_find_limit(rt, image, args.at(0).int(), args.at(1).int()).map(V::int), boundaries: &[] },
    Native { index: 107, name: "count_bytes", depth: 1, fallible: false, run: |rt, image, args| xsh_107_count_bytes(rt, image, args.at(0).text()).map(V::int), boundaries: &[] },
    Native { index: 108, name: "early", depth: 1, fallible: true, run: |rt, image, args| xsh_108_early(rt, image, args.at(0).int()).map(V::int), boundaries: &[] },
    Native { index: 109, name: "case_loops", depth: 2, fallible: false, run: |rt, image, args| xsh_109_case_loops(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 110, name: "case_list_concat", depth: 1, fallible: false, run: |rt, image, args| xsh_110_case_list_concat(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 111, name: "case_const_tags", depth: 2, fallible: false, run: |rt, image, args| xsh_111_case_const_tags(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 112, name: "byte_shift", depth: 1, fallible: false, run: |rt, image, args| xsh_112_byte_shift(rt, image, args.at(0).int(), args.at(1).int()).map(V::int), boundaries: &[] },
    Native { index: 113, name: "byte_width", depth: 1, fallible: false, run: |rt, image, args| xsh_113_byte_width(rt, image, args.at(0).int()).map(V::int), boundaries: &[] },
    Native { index: 114, name: "case_bytes_computed", depth: 2, fallible: true, run: |rt, image, args| xsh_114_case_bytes_computed(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 115, name: "case_result_patterns", depth: 1, fallible: true, run: |rt, image, args| xsh_115_case_result_patterns(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 116, name: "case_result_propagate", depth: 1, fallible: true, run: |rt, image, args| xsh_116_case_result_propagate(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 117, name: "case_result_statements", depth: 1, fallible: false, run: |rt, image, args| xsh_117_case_result_statements(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 118, name: "case_for_enumerate", depth: 1, fallible: false, run: |rt, image, args| xsh_118_case_for_enumerate(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 119, name: "case_for_enumerate_break", depth: 1, fallible: false, run: |rt, image, args| xsh_119_case_for_enumerate_break(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 120, name: "case_for_map", depth: 1, fallible: false, run: |rt, image, args| xsh_120_case_for_map(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 121, name: "case_method_results", depth: 1, fallible: true, run: |rt, image, args| xsh_121_case_method_results(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 123, name: "case_hybrid_recursive", depth: 1, fallible: false, run: |rt, image, args| xsh_123_case_hybrid_recursive(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: BOUNDARIES_123 },
    Native { index: 125, name: "case_hybrid_construct", depth: 1, fallible: false, run: |rt, image, args| xsh_125_case_hybrid_construct(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: BOUNDARIES_125 },
    Native { index: 126, name: "hybrid_forward", depth: 1, fallible: false, run: |rt, image, args| xsh_126_hybrid_forward(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: BOUNDARIES_126 },
    Native { index: 127, name: "case_hybrid_transitive", depth: 2, fallible: false, run: |rt, image, args| xsh_127_case_hybrid_transitive(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 129, name: "case_hybrid_result", depth: 1, fallible: true, run: |rt, image, args| xsh_129_case_hybrid_result(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: BOUNDARIES_129 },
    Native { index: 130, name: "case_hybrid_propagate", depth: 1, fallible: true, run: |rt, image, args| xsh_130_case_hybrid_propagate(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: BOUNDARIES_130 },
    Native { index: 132, name: "case_hybrid_nested", depth: 1, fallible: true, run: |rt, image, args| xsh_132_case_hybrid_nested(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: BOUNDARIES_132 },
    Native { index: 134, name: "case_hybrid_handled", depth: 1, fallible: true, run: |rt, image, args| xsh_134_case_hybrid_handled(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: BOUNDARIES_134 },
    Native { index: 135, name: "hybrid_defer_fails", depth: 1, fallible: true, run: |rt, image, args| xsh_135_hybrid_defer_fails(rt, image, args.at(0).int()).map(|()| V::unit()), boundaries: &[] },
    Native { index: 137, name: "case_hybrid_defer", depth: 1, fallible: true, run: |rt, image, args| xsh_137_case_hybrid_defer(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: BOUNDARIES_137 },
    Native { index: 138, name: "case_let_discard", depth: 2, fallible: true, run: |rt, image, args| xsh_138_case_let_discard(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 139, name: "default_total", depth: 2, fallible: false, run: |rt, image, args| xsh_139_default_total(rt, image, args.or(0, &image.constants[120]), args.or(1, &image.constants[49]), args.or(2, &image.constants[121]), args.or(3, &image.constants[122]), args.or(4, &image.constants[123]), args.or(5, &image.constants[124]).int()).map(V::int), boundaries: &[] },
    Native { index: 140, name: "case_defaults", depth: 3, fallible: false, run: |rt, image, args| xsh_140_case_defaults(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 141, name: "case_str_map_index", depth: 1, fallible: false, run: |rt, image, args| xsh_141_case_str_map_index(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 142, name: "case_partial_targets", depth: 1, fallible: false, run: |rt, image, args| xsh_142_case_partial_targets(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 143, name: "call_name", depth: 1, fallible: false, run: |rt, image, args| xsh_143_call_name(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 144, name: "call_num", depth: 1, fallible: false, run: |rt, image, args| xsh_144_call_num(rt, image, args.at(0).int()).map(V::int), boundaries: &[] },
    Native { index: 145, name: "case_membership_calls", depth: 2, fallible: false, run: |rt, image, args| xsh_145_case_membership_calls(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 146, name: "case_nested_stores", depth: 1, fallible: false, run: |rt, image, args| xsh_146_case_nested_stores(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 147, name: "unit_check", depth: 1, fallible: true, run: |rt, image, args| xsh_147_unit_check(rt, image, args.at(0).int(), args.at(1).text()).map(|()| V::unit()), boundaries: &[] },
    Native { index: 148, name: "case_unit_returns", depth: 2, fallible: true, run: |rt, image, args| xsh_148_case_unit_returns(rt, image, args.at(0).int(), args.at(1).text()).map(|()| V::unit()), boundaries: &[] },
    Native { index: 149, name: "size_result", depth: 1, fallible: true, run: |rt, image, args| xsh_149_size_result(rt, image, args.at(0).text()), boundaries: &[] },
    Native { index: 150, name: "case_str_match_result", depth: 2, fallible: true, run: |rt, image, args| xsh_150_case_str_match_result(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 151, name: "case_bytes_predicates", depth: 1, fallible: false, run: |rt, image, args| xsh_151_case_bytes_predicates(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 152, name: "case_field_list_store", depth: 1, fallible: true, run: |rt, image, args| { let call_site = rt.entry_call_site(); xsh_152_case_field_list_store(rt, image, call_site, args.at(0).int(), args.at(1).text()).map(V::int) }, boundaries: &[] },
    Native { index: 153, name: "case_bytes_patch_handover", depth: 1, fallible: true, run: |rt, image, args| { let call_site = rt.entry_call_site(); xsh_153_case_bytes_patch_handover(rt, image, call_site, args.at(0).int(), args.at(1).text()) }, boundaries: &[] },
    Native { index: 154, name: "case_list_build", depth: 1, fallible: false, run: |rt, image, args| xsh_154_case_list_build(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 155, name: "case_list_build_shared", depth: 1, fallible: false, run: |rt, image, args| xsh_155_case_list_build_shared(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 156, name: "case_list_build_alias", depth: 1, fallible: false, run: |rt, image, args| xsh_156_case_list_build_alias(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 157, name: "path_join_case", depth: 1, fallible: false, run: |rt, image, args| xsh_157_path_join_case(rt, image, args.at(0), args.at(1).text()), boundaries: &[] },
    Native { index: 158, name: "case_path_format", depth: 2, fallible: false, run: |rt, image, args| xsh_158_case_path_format(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 159, name: "error_param_label", depth: 1, fallible: false, run: |rt, image, args| xsh_159_error_param_label(rt, image, args.at(0)), boundaries: &[] },
    Native { index: 160, name: "error_param_message", depth: 1, fallible: false, run: |rt, image, args| xsh_160_error_param_message(rt, image, args.at(0)), boundaries: &[] },
    Native { index: 161, name: "case_error_param", depth: 2, fallible: false, run: |rt, image, args| xsh_161_case_error_param(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 162, name: "case_print", depth: 1, fallible: false, run: |rt, image, args| xsh_162_case_print(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 163, name: "case_abort", depth: 1, fallible: false, run: |rt, image, args| xsh_163_case_abort(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 164, name: "case_defer", depth: 1, fallible: true, run: |rt, image, args| xsh_164_case_defer(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 165, name: "case_defer_loop", depth: 1, fallible: true, run: |rt, image, args| { let call_site = rt.entry_call_site(); xsh_165_case_defer_loop(rt, image, call_site, args.at(0).int(), args.at(1).text()) }, boundaries: &[] },
    Native { index: 166, name: "defer_fallible", depth: 1, fallible: true, run: |rt, image, args| xsh_166_defer_fallible(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 167, name: "case_defer_flow", depth: 2, fallible: true, run: |rt, image, args| xsh_167_case_defer_flow(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 168, name: "case_try", depth: 2, fallible: true, run: |rt, image, args| xsh_168_case_try(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 169, name: "defer_action_fails", depth: 1, fallible: true, run: |rt, image, args| xsh_169_defer_action_fails(rt, image, args.at(0).int(), args.at(1).text()).map(|()| V::unit()), boundaries: &[] },
    Native { index: 170, name: "case_defer_failure", depth: 2, fallible: true, run: |rt, image, args| xsh_170_case_defer_failure(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 171, name: "case_defer_block_failure", depth: 2, fallible: true, run: |rt, image, args| xsh_171_case_defer_block_failure(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 172, name: "case_defer_return", depth: 1, fallible: true, run: |rt, image, args| xsh_172_case_defer_return(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 173, name: "defer_box_copy", depth: 1, fallible: true, run: |rt, image, args| xsh_173_defer_box_copy(rt, image, args.at(0), args.at(1).int()).map(V::int), boundaries: &[] },
    Native { index: 174, name: "case_defer_taken", depth: 2, fallible: true, run: |rt, image, args| xsh_174_case_defer_taken(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 175, name: "case_module_unpack", depth: 1, fallible: true, run: |rt, image, args| xsh_175_case_module_unpack(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 176, name: "case_module_crypto", depth: 1, fallible: false, run: |rt, image, args| xsh_176_case_module_crypto(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 177, name: "case_module_hmac", depth: 1, fallible: true, run: |rt, image, args| xsh_177_case_module_hmac(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 178, name: "case_module_json", depth: 1, fallible: true, run: |rt, image, args| xsh_178_case_module_json(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 179, name: "case_module_hash", depth: 1, fallible: false, run: |rt, image, args| xsh_179_case_module_hash(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 180, name: "case_module_net_constants", depth: 1, fallible: false, run: |rt, image, args| xsh_180_case_module_net_constants(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 181, name: "case_module_path", depth: 1, fallible: true, run: |rt, image, args| xsh_181_case_module_path(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 182, name: "case_hybrid_module_time", depth: 1, fallible: true, run: |rt, image, args| xsh_182_case_hybrid_module_time(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 183, name: "case_hybrid_module_path_kind", depth: 1, fallible: true, run: |rt, image, args| xsh_183_case_hybrid_module_path_kind(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 184, name: "case_hybrid_module_io", depth: 1, fallible: true, run: |rt, image, args| xsh_184_case_hybrid_module_io(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 185, name: "case_hybrid_module_process", depth: 1, fallible: true, run: |rt, image, args| xsh_185_case_hybrid_module_process(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
];
