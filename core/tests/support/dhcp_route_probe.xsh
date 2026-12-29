##! Checks the route-netlink socket open required by the DHCP world fixture.
##! The caller runs this in an owned namespace with the driver's mapping.

proc main() [process, io, error] -> Result[Unit, Error] {
  match linux.netlink_open(linux.net_constants().NETLINK_ROUTE) {
    Ok(fd) => unix.close_fd(fd)
    Err(failure) => {
      if (failure.errno ?? 0) in [1, 13] {
        print "DHCP route netlink refused"
        exit 92
      }
      Err(failure)
    }
  }
}
