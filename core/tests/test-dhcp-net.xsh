use core.lib.dhcp_machine as machine
use core.lib.dhcp_net as network
use core.lib.dhcp_wire as wire
use core.tests.support.dhcp_kernel as kernel_model

const IFINDEX = 3
const MAC = b"\x02\x00\x00\x00\x00\x01"
const ADDRESS = 3232235876
const BROADCAST = 3232236031
const ROUTER = 3232235777
const NEW_ADDRESS = 3232235877
const NEW_ROUTER = 3232235778
const FOREIGN = 167903489
const METRIC = 100
const LINK_MTU = 1500

pure lease(address: Int, router: Int) -> machine.Lease {
  machine.Lease(
    address:,
    prefix: 24,
    broadcast: BROADCAST,
    routers: [router],
    classless: [],
    mtu: null,
    dns: [ROUTER],
    domain: null,
    server: ROUTER,
    lease_secs: 600,
    acquired_at: 0,
    renew_at: 300000,
    rebind_at: 525000,
    expire_at: 600000,
    timers: .Default,
  )
}

pure host(address: Int) -> network.Address {
  {address: address, prefix: 24, broadcast: BROADCAST}
}

pure default_via(router: Int) -> network.Route {
  {destination: 0, prefix: 0, gateway: router, table: 254, tos: 0, priority: METRIC, protocol: 16}
}

pure connected(address: Int) -> network.Route {
  {destination: address - address % 256, prefix: 24, gateway: 0, table: 254, tos: 0, priority: 0, protocol: 2}
}

pure link(addresses: List[network.Address], routes: List[network.Route], up: Bool) -> network.Observation {
  {ifindex: IFINDEX, name: "eth0", mac: MAC, up: up, carrier: true, mtu: LINK_MTU, addresses: addresses, routes: routes}
}

pure static_route() -> network.Route {
  {destination: 167837696, prefix: 16, gateway: ROUTER, table: 254, tos: 0, priority: 0, protocol: 4}
}

pure owned_of(addresses: List[network.Address], routes: List[network.Route]) -> network.Owned {
  {ifindex: IFINDEX, addresses: addresses, routes: routes, mtu: null}
}

pure op_names(operations: List[network.Operation]) -> List[Str] {
  [kernel_model.operation_name(operation) for operation in operations]
}

test test_a_fresh_lease_adds_the_address_then_the_default_route {
  let planned = network.plan(lease(ADDRESS, ROUTER), METRIC, network.empty_owned(IFINDEX), link([], [], true))
  assert op_names(planned.operations) == ["+addr 192.168.1.100", "+route 192.168.1.1"]
  assert planned.owned_after.addresses == [host(ADDRESS)] and planned.owned_after.routes == [default_via(ROUTER)]
  assert planned.conflicts.is_empty()
  let down = network.plan(lease(ADDRESS, ROUTER), METRIC, network.empty_owned(IFINDEX), link([], [], false))
  assert op_names(down.operations)[0] == "up"
}

test test_a_converged_interface_plans_nothing {
  let owned = owned_of([host(ADDRESS)], [default_via(ROUTER)])
  let observed = link([host(ADDRESS)], [connected(ADDRESS), default_via(ROUTER)], true)
  let planned = network.plan(lease(ADDRESS, ROUTER), METRIC, owned, observed)
  assert planned.operations.is_empty() and planned.conflicts.is_empty() and planned.owned_after == owned
}

test test_a_changed_lease_removes_old_routes_and_addresses_before_adding_new_ones {
  let owned = owned_of([host(ADDRESS)], [default_via(ROUTER)])
  let observed = link([host(ADDRESS)], [connected(ADDRESS), default_via(ROUTER)], true)
  let planned = network.plan(lease(NEW_ADDRESS, NEW_ROUTER), METRIC, owned, observed)
  assert op_names(planned.operations) == ["-route 192.168.1.1", "-addr 192.168.1.100", "+addr 192.168.1.101", "+route 192.168.1.2"]
  assert planned.owned_after.addresses == [host(NEW_ADDRESS)] and planned.owned_after.routes == [default_via(NEW_ROUTER)]
}

test test_withdrawal_removes_only_owned_state_and_leaves_foreign_state { 
  let foreign_address = {address: FOREIGN, prefix: 24, broadcast: FOREIGN + 255 - FOREIGN % 256}
  let owned = owned_of([host(ADDRESS)], [default_via(ROUTER)])
  let observed = link([foreign_address, host(ADDRESS)], [connected(ADDRESS), static_route(), default_via(ROUTER)], true)
  let planned = network.plan(null, METRIC, owned, observed)
  assert op_names(planned.operations) == ["-route 192.168.1.1", "-addr 192.168.1.100"]
  assert planned.owned_after == network.empty_owned(IFINDEX)
  for operation in planned.operations {
    if let .RemoveAddress(item) = operation { assert item != foreign_address }
    if let .RemoveRoute(item) = operation { assert item != static_route() }
  }
}

test test_owned_state_that_is_already_gone_is_forgotten_without_an_operation {
  let owned = owned_of([host(ADDRESS)], [default_via(ROUTER)])
  let planned = network.plan(null, METRIC, owned, link([], [], true))
  assert planned.operations.is_empty() and planned.owned_after == network.empty_owned(IFINDEX)
}

test test_foreign_state_in_the_way_is_reported_and_never_claimed_or_replaced {
  let occupied = link([host(ADDRESS)], [connected(ADDRESS), {...default_via(ROUTER), protocol: 4, gateway: NEW_ROUTER}], true)
  let planned = network.plan(lease(ADDRESS, ROUTER), METRIC, network.empty_owned(IFINDEX), occupied)
  assert planned.operations.is_empty()
  assert [conflict.kind for conflict in planned.conflicts] == [network.ForeignAddress, network.ForeignRoute]
  assert planned.owned_after == network.empty_owned(IFINDEX)
  let elsewhere = link([{address: ADDRESS, prefix: 16, broadcast: 0}], [], true)
  let moved = network.plan(lease(ADDRESS, ROUTER), METRIC, network.empty_owned(IFINDEX), elsewhere)
  assert [conflict.kind for conflict in moved.conflicts] == [network.AddressOtherPrefix]
}

test test_a_name_is_not_ownership_after_the_interface_is_recreated {
  let stale = {ifindex: 9, addresses: [host(ADDRESS)], routes: [default_via(ROUTER)], mtu: null}
  let observed = link([host(ADDRESS)], [connected(ADDRESS), default_via(ROUTER)], true)
  let planned = network.plan(lease(ADDRESS, ROUTER), METRIC, stale, observed)
  assert planned.operations.is_empty()
  assert [conflict.kind for conflict in planned.conflicts] == [network.ForeignAddress, network.ForeignRoute]
  let withdrawn = network.plan(null, METRIC, stale, observed)
  assert withdrawn.operations.is_empty()
}

test test_a_changed_prefix_on_the_same_address_replaces_the_owned_address {
  let owned = owned_of([host(ADDRESS)], [])
  let observed = link([host(ADDRESS)], [connected(ADDRESS)], true)
  let widened = {...lease(ADDRESS, ROUTER), prefix: 16}
  let planned = network.plan(widened, METRIC, owned, observed)
  assert op_names(planned.operations) == ["-addr 192.168.1.100", "+addr 192.168.1.100", "+route 192.168.1.1"]
  assert planned.conflicts.is_empty()
}

test test_a_lease_without_routers_asks_for_no_route {
  let routerless = {...lease(ADDRESS, ROUTER), routers: []}
  let planned = network.plan(routerless, METRIC, network.empty_owned(IFINDEX), link([], [], true))
  assert op_names(planned.operations) == ["+addr 192.168.1.100"]
}

test test_verification_names_each_discrepancy {
  let planned = network.plan(lease(ADDRESS, ROUTER), METRIC, network.empty_owned(IFINDEX), link([], [], false))
  assert network.verify(planned, link([host(ADDRESS)], [default_via(ROUTER)], true)).is_empty()
  let leftovers = network.verify(planned, link([], [], false))
  assert leftovers.len() == 3 and leftovers[0] == "link_down"
  let removal = network.plan(null, METRIC, owned_of([host(ADDRESS)], []), link([host(ADDRESS)], [], true))
  assert network.verify(removal, link([host(ADDRESS)], [], true)) == ["lingering_address 192.168.1.100/24"]
}

pure issue_free(links: List[LinuxNetworkLink], addresses: List[LinuxNetworkAddress], routes: List[LinuxNetworkRoute], state: Str) -> LinuxNetworkDump {
  {addresses: addresses, enumeration_succeeded: state == "complete", issues: [], links: links, routes: routes, rules: [], state: state}
}

pure kernel_link(index: Int, name: Str, flags: Int) -> LinuxNetworkLink {
  {
    address: MAC,
    attributes: [],
    broadcast: null,
    flags: flags,
    hardware_type: 1,
    ifindex: index,
    kind: null,
    lower_ifindex: null,
    master_ifindex: null,
    mtu: 1500,
    name: name,
    name_bytes: bytes.from_text(name),
    operstate: 6,
    rx_bytes: null,
    tx_bytes: null,
  }
}

pure kernel_address(index: Int, address: Str, prefix: Int) -> LinuxNetworkAddress {
  {
    address: address,
    attributes: [],
    broadcast: "192.168.1.255",
    family: "inet",
    flags: 0,
    ifindex: index,
    label: null,
    local: address,
    preferred_lifetime_seconds: null,
    prefix_length: prefix,
    scope: 0,
    valid_lifetime_seconds: null,
  }
}

pure kernel_route(output: Int?, destination: Str?, prefix: Int, gateway: Str?, protocol: Int, priority: Int?, tos: Int) -> LinuxNetworkRoute {
  {
    attributes: [],
    destination: destination,
    destination_prefix_length: prefix,
    family: "inet",
    flags: 0,
    gateway: gateway,
    input_ifindex: null,
    nexthops: [],
    output_ifindex: output,
    preferred_source: null,
    priority: priority,
    protocol: protocol,
    route_type: 1,
    scope: 0,
    source: null,
    source_prefix_length: 0,
    table: 254,
    tos: tos,
  }
}

test test_observation_projects_one_link_and_refuses_untrustworthy_dumps {
  let links = [kernel_link(1, "lo", 9), kernel_link(IFINDEX, "eth0", 65537), kernel_link(4, "wlan0", 1)]
  let addresses = [kernel_address(IFINDEX, "192.168.1.100", 24), kernel_address(4, "10.0.0.2", 24)]
  let routes = [
    kernel_route(IFINDEX, null, 0, "192.168.1.1", 16, 100, 0),
    kernel_route(4, null, 0, "10.0.0.1", 3, 50, 0),
    kernel_route(IFINDEX, "192.168.1.0", 24, null, 2, null, 0),
    kernel_route(IFINDEX, null, 0, "192.168.1.1", 16, 100, 8),
  ]
  let dump = issue_free(links, addresses, routes, "complete")
  let observed = network.observe_link(dump, "eth0")?
  assert observed.ifindex == IFINDEX and observed.up and observed.carrier and observed.mac == MAC and observed.mtu == LINK_MTU
  assert observed.addresses == [host(ADDRESS)]
  assert observed.routes.len() == 3
  assert observed.routes[0] == default_via(ROUTER)
  assert observed.routes[2].tos == 8 and observed.routes[0].tos == 0, "routes that differ only in tos stay distinct"
  assert observed.routes[1].destination == 3232235776 and observed.routes[1].protocol == 2

  assert network.observe_link(issue_free(links, addresses, routes, "truncated"), "eth0") is Err(_)
  assert network.observe_link(issue_free(links, addresses, routes, "interrupted"), "eth0") is Err(_)
  assert network.observe_link(dump, "eth9") is Err(_)
  let twice = issue_free([kernel_link(2, "eth0", 1), kernel_link(5, "eth0", 1)], [], [], "complete")
  assert network.observe_link(twice, "eth0") is Err(_)
  let unsized = issue_free([{...kernel_link(IFINDEX, "eth0", 65537), mtu: null}], [], [], "complete")
  assert network.observe_link(unsized, "eth0") is Err(_)
  let broken = issue_free(links, [kernel_address(IFINDEX, "not-an-address", 24)], [], "complete")
  assert network.observe_link(broken, "eth0") is Err(_)
}

test test_netlink_requests_encode_the_exact_kernel_messages {
  let add = network.address_request(host(ADDRESS), IFINDEX, true)?
  assert add.message_type == 20 and add.flags == 1 + 4 + 1024 + 512
  assert add.payload == b"\x02\x18\x00\x00\x03\x00\x00\x00\x08\x00\x02\x00\xc0\xa8\x01\x64\x08\x00\x01\x00\xc0\xa8\x01\x64\x08\x00\x04\x00\xc0\xa8\x01\xff"
  let remove = network.address_request(host(ADDRESS), IFINDEX, false)?
  assert remove.message_type == 21 and remove.flags == 1 + 4
  assert remove.payload == b"\x02\x18\x00\x00\x03\x00\x00\x00\x08\x00\x02\x00\xc0\xa8\x01\x64\x08\x00\x01\x00\xc0\xa8\x01\x64"

  let resize = network.mtu_request(IFINDEX, 1460)?
  assert resize.message_type == 16 and resize.flags == 1 + 4
  assert resize.payload == b"\x00\x00\x00\x00\x03\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x08\x00\x04\x00\xb4\x05\x00\x00"

  let route_add = network.route_request(default_via(ROUTER), IFINDEX, true)?
  assert route_add.message_type == 24 and route_add.flags == 1 + 4 + 1024 + 512
  assert route_add.payload == b"\x02\x00\x00\x00\xfe\x10\x00\x01\x00\x00\x00\x00\x08\x00\x05\x00\xc0\xa8\x01\x01\x08\x00\x04\x00\x03\x00\x00\x00\x08\x00\x06\x00\x64\x00\x00\x00"
  let route_del = network.route_request(default_via(ROUTER), IFINDEX, false)?
  assert route_del.message_type == 25 and route_del.flags == 1 + 4
  assert route_del.payload == b"\x02\x00\x00\x00\xfe\x10\xff\x00\x00\x00\x00\x00\x08\x00\x05\x00\xc0\xa8\x01\x01\x08\x00\x04\x00\x03\x00\x00\x00\x08\x00\x06\x00\x64\x00\x00\x00"
  let with_destination = network.route_request({destination: 167837696, prefix: 16, gateway: ROUTER, table: 254, tos: 8, priority: 7, protocol: 16}, IFINDEX, true)?
  assert with_destination.payload[..12] == b"\x02\x10\x00\x08\xfe\x10\x00\x01\x00\x00\x00\x00"
  assert with_destination.payload[12..20] == b"\x08\x00\x01\x00\x0a\x01\x00\x00"
}

test test_a_reconciliation_logs_intent_applies_confirms_and_records_ownership {
  let journal = kernel_model.play(lease(ADDRESS, ROUTER), METRIC, network.empty_owned(IFINDEX), kernel_model.Kernel(observed: link([], [], true), fail_at: -1, calls: 0), false)
  guard let outcome = journal.outcome else {
    assert false, "the reconciliation did not finish"
    return
  }
  assert outcome.settled == .Converged and outcome.conflicts.is_empty()
  assert journal.mutations == ["+addr 192.168.1.100", "+route 192.168.1.1"]
  assert journal.ledgers.len() == 2
  assert journal.ledgers[0].reconcile and journal.ledgers[0].owned.addresses == [host(ADDRESS)]
  assert ! journal.ledgers[1].reconcile and journal.ledgers[1].owned == outcome.owned
  assert outcome.owned.routes == [default_via(ROUTER)]
  assert journal.kernel.observed.addresses == [host(ADDRESS)]
  assert connected(ADDRESS) in journal.kernel.observed.routes, "the kernel connected route appears and is not tracked"
  assert connected(ADDRESS) not in outcome.owned.routes
}

test test_reapplying_a_converged_interface_mutates_nothing {
  let kernel = kernel_model.Kernel(observed: link([host(ADDRESS)], [connected(ADDRESS), default_via(ROUTER)], true), fail_at: -1, calls: 0)
  let journal = kernel_model.play(lease(ADDRESS, ROUTER), METRIC, owned_of([host(ADDRESS)], [default_via(ROUTER)]), kernel, false)
  assert journal.mutations.is_empty() and journal.ledgers.is_empty()
  assert journal.outcome?.settled == .Converged
}

test test_a_failed_operation_leaves_the_intent_recorded_and_the_next_run_converges {
  let start = kernel_model.Kernel(observed: link([], [], true), fail_at: 1, calls: 0)
  let first = kernel_model.play(lease(ADDRESS, ROUTER), METRIC, network.empty_owned(IFINDEX), start, false)
  guard let partial = first.outcome else {
    assert false, "the reconciliation did not finish"
    return
  }
  if let .Partial(reason) = partial.settled {
    assert "+route" in reason, reason
  } else {
    assert false, "a failed operation must end partial"
  }
  assert first.mutations == ["+addr 192.168.1.100"]
  assert first.ledgers.len() == 1 and first.ledgers[0].reconcile
  assert first.ledgers[0].owned.routes == [default_via(ROUTER)], "the intent names the route that was never added"
  assert partial.owned == first.ledgers[0].owned

  let resumed = kernel_model.play(lease(ADDRESS, ROUTER), METRIC, partial.owned, {...first.kernel, fail_at: -1}, false)
  assert resumed.mutations == ["+route 192.168.1.1"], "only the missing operation is repeated"
  assert resumed.outcome?.settled == .Converged
  assert resumed.kernel.observed.addresses == [host(ADDRESS)]
}

test test_a_stale_observation_replans_from_the_fresh_one {
  let kernel = kernel_model.Kernel(observed: link([], [], true), fail_at: -1, calls: 0)
  let journal = kernel_model.play(lease(ADDRESS, ROUTER), METRIC, network.empty_owned(IFINDEX), kernel, true)
  guard let outcome = journal.outcome else {
    assert false, "the reconciliation did not finish"
    return
  }
  assert outcome.settled == .Converged
  assert host(FOREIGN) in journal.kernel.observed.addresses, "the address that appeared meanwhile survives"
  assert host(FOREIGN) not in outcome.owned.addresses
  assert journal.mutations == ["+addr 192.168.1.100", "+route 192.168.1.1"]
}

test test_withdrawal_after_nak_keeps_foreign_state_through_the_whole_walk {
  let foreign = {address: FOREIGN, prefix: 24, broadcast: 0}
  let kernel = kernel_model.Kernel(observed: link([foreign, host(ADDRESS)], [connected(ADDRESS), static_route(), default_via(ROUTER)], true), fail_at: -1, calls: 0)
  let journal = kernel_model.play(null, METRIC, owned_of([host(ADDRESS)], [default_via(ROUTER)]), kernel, false)
  assert journal.mutations == ["-route 192.168.1.1", "-addr 192.168.1.100"]
  assert journal.kernel.observed.addresses == [foreign]
  assert static_route() in journal.kernel.observed.routes
  assert journal.outcome?.owned == network.empty_owned(IFINDEX)
}

test test_conflicts_end_the_walk_without_touching_the_occupant {
  let occupied = kernel_model.Kernel(observed: link([host(ADDRESS)], [connected(ADDRESS)], true), fail_at: -1, calls: 0)
  let journal = kernel_model.play(lease(ADDRESS, ROUTER), METRIC, network.empty_owned(IFINDEX), occupied, false)
  assert journal.outcome?.settled == .Conflicted
  assert journal.mutations.len() == 1 and journal.mutations[0] == "+route 192.168.1.1"
}

test test_feedback_that_does_not_fit_the_phase_ends_the_walk_as_partial {
  let started = network.begin_walk(lease(ADDRESS, ROUTER), METRIC, network.empty_owned(IFINDEX))
  let wrong = network.advance(started.walk, network.Mutated)
  if let .Finished(outcome) = wrong.action {
    match outcome.settled {
      network.Partial(_) => {}
      else => assert false, "unexpected feedback must be partial"
    }
  } else {
    assert false, "unexpected feedback must finish the walk"
  }
  let finished = network.advance(wrong.walk, network.Persisted)
  if let .Finished(_) = finished.action {} else { assert false, "a closed walk stays closed" }
}

pure routed(destination: Int, prefix: Int, gateway: Int) -> network.Route {
  {destination: destination, prefix: prefix, gateway: gateway, table: 254, tos: 0, priority: METRIC, protocol: 16}
}

pure classless_lease(routes: List[wire.ClasslessRoute]) -> machine.Lease {
  {...lease(ADDRESS, ROUTER), routers: [], classless: routes}
}

test test_classless_routes_are_asked_for_with_on_link_routes_first {
  let listed = [
    wire.ClasslessRoute(destination: 0, prefix: 0, gateway: 3221225985),
    wire.ClasslessRoute(destination: 167838208, prefix: 24, gateway: ROUTER),
    wire.ClasslessRoute(destination: 3221225985, prefix: 32, gateway: 0),
  ]
  assert network.desired_routes(classless_lease(listed), METRIC) == [routed(3221225985, 32, 0), routed(0, 0, 3221225985), routed(167838208, 24, ROUTER)]
  assert network.desired_routes({...lease(ADDRESS, ROUTER), classless: []}, METRIC) == [default_via(ROUTER)]
}

test test_classless_routes_are_owned_individually_and_withdrawn_without_touching_foreign_routes {
  let listed = [wire.ClasslessRoute(destination: 167838208, prefix: 24, gateway: ROUTER), wire.ClasslessRoute(destination: 0, prefix: 0, gateway: ROUTER)]
  let foreign = routed(167903232, 24, ROUTER)
  let observed = link([], [{...foreign, priority: 5, protocol: 4}], true)
  let planned = network.plan(classless_lease(listed), METRIC, network.empty_owned(IFINDEX), observed)
  assert planned.owned_after.routes == [routed(167838208, 24, ROUTER), routed(0, 0, ROUTER)]
  assert planned.conflicts.is_empty()
  let after = link([host(ADDRESS)], [{...foreign, priority: 5, protocol: 4}, routed(167838208, 24, ROUTER), routed(0, 0, ROUTER)], true)
  let narrower = network.plan(classless_lease([listed[0]]), METRIC, planned.owned_after, after)
  assert narrower.owned_after.routes == [routed(167838208, 24, ROUTER)]
  assert [kernel_model.operation_name(operation) for operation in narrower.operations] == ["-route 192.168.1.1"]
  let withdrawn = network.plan(null, METRIC, narrower.owned_after, link([host(ADDRESS)], [{...foreign, priority: 5, protocol: 4}, routed(167838208, 24, ROUTER)], true))
  assert withdrawn.operations.len() == 2 and withdrawn.owned_after.routes.is_empty()
}

test test_an_on_link_route_is_requested_with_link_scope_and_no_gateway {
  let item = routed(3221225993, 32, 0)
  let add = network.route_request(item, IFINDEX, true)?
  assert add.payload == b"\x02\x20\x00\x00\xfe\x10\xfd\x01\x00\x00\x00\x00\x08\x00\x01\x00\xc0\x00\x02\x09\x08\x00\x04\x00\x03\x00\x00\x00\x08\x00\x06\x00\x64\x00\x00\x00"
  let remove = network.route_request(item, IFINDEX, false)?
  assert remove.payload == b"\x02\x20\x00\x00\xfe\x10\xff\x00\x00\x00\x00\x00\x08\x00\x01\x00\xc0\x00\x02\x09\x08\x00\x04\x00\x03\x00\x00\x00\x08\x00\x06\x00\x64\x00\x00\x00"
}

pure sized(mtu: Int?) -> machine.Lease {
  {...lease(ADDRESS, ROUTER), mtu: mtu}
}

pure configured_link(mtu: Int) -> network.Observation {
  {...link([host(ADDRESS)], [connected(ADDRESS), default_via(ROUTER)], true), mtu: mtu}
}

pure claiming(original: Int, applied: List[Int]) -> network.Owned {
  {...owned_of([host(ADDRESS)], [default_via(ROUTER)]), mtu: network.MtuClaim(original:, applied:)}
}

test test_a_lease_mtu_is_set_before_the_address_and_claimed_with_the_value_to_restore {
  let planned = network.plan(sized(1460), METRIC, network.empty_owned(IFINDEX), link([], [], false))
  assert op_names(planned.operations) == ["up", "mtu 1460", "+addr 192.168.1.100", "+route 192.168.1.1"]
  assert planned.owned_after.mtu == network.MtuClaim(LINK_MTU, [1460])
  let already = network.plan(sized(LINK_MTU), METRIC, network.empty_owned(IFINDEX), link([], [], true))
  assert op_names(already.operations) == ["+addr 192.168.1.100", "+route 192.168.1.1"]
  assert already.owned_after.mtu == null, "an MTU the link already had is not claimed"
}

test test_a_renewal_changes_or_restores_a_claimed_mtu_and_remembers_the_first_value {
  let owned = claiming(LINK_MTU, [1460])
  let same = network.plan(sized(1460), METRIC, owned, configured_link(1460))
  assert same.operations.is_empty() and same.owned_after == owned
  let changed = network.plan(sized(1400), METRIC, owned, configured_link(1460))
  assert op_names(changed.operations) == ["mtu 1400"] and changed.owned_after == claiming(LINK_MTU, [1400])
  let omitted = network.plan(sized(null), METRIC, owned, configured_link(1460))
  assert op_names(omitted.operations) == ["mtu 1500"] and omitted.owned_after.mtu == null
  let released = network.plan(null, METRIC, owned, configured_link(1460))
  assert op_names(released.operations) == ["mtu 1500", "-route 192.168.1.1", "-addr 192.168.1.100"]
  assert released.owned_after == network.empty_owned(IFINDEX)
}

test test_an_mtu_someone_else_set_is_never_restored_over {
  let owned = claiming(LINK_MTU, [1460])
  let released = network.plan(null, METRIC, owned, configured_link(9000))
  assert op_names(released.operations) == ["-route 192.168.1.1", "-addr 192.168.1.100"]
  let recreated = network.plan(null, METRIC, {...owned, ifindex: 9}, configured_link(1460))
  assert recreated.operations.is_empty(), "a claim on another interface index is no claim on this one"
}

test test_a_crash_around_an_mtu_change_still_restores_the_first_value {
  let kernel = kernel_model.Kernel(observed: configured_link(1460), fail_at: -1, calls: 0)
  let journal = kernel_model.play(sized(1400), METRIC, claiming(LINK_MTU, [1460]), kernel, false)
  let intent = journal.ledgers[0].owned
  assert intent.mtu == network.MtuClaim(LINK_MTU, [1460, 1400])
  for reached in [1460, 1400] {
    let resumed = network.plan(null, METRIC, intent, configured_link(reached))
    assert op_names(resumed.operations)[0] == "mtu 1500"
  }
  assert journal.outcome?.owned?.mtu == network.MtuClaim(LINK_MTU, [1400])
}

test test_a_refused_mtu_is_reported_and_the_lease_still_applies {
  let start = kernel_model.Kernel(observed: link([], [], true), fail_at: 0, calls: 0)
  let journal = kernel_model.play(sized(9000), METRIC, network.empty_owned(IFINDEX), start, false)
  guard let outcome = journal.outcome else {
    assert false, "the reconciliation did not finish"
    return
  }
  assert journal.mutations == ["+addr 192.168.1.100", "+route 192.168.1.1"]
  assert outcome.settled == .Converged
  assert [conflict.kind for conflict in outcome.conflicts] == [network.MtuRefused]
  assert outcome.owned.mtu == null and outcome.owned.addresses == [host(ADDRESS)]

  let held = kernel_model.Kernel(observed: configured_link(1460), fail_at: 0, calls: 0)
  let kept = kernel_model.play(sized(9000), METRIC, claiming(LINK_MTU, [1460]), held, false)
  assert kept.outcome?.owned?.mtu == network.MtuClaim(LINK_MTU, [1460]), "the value still in place stays claimed"
}

test test_an_mtu_change_that_took_despite_a_failed_reply_stays_claimed {
  let before = link([], [], true)
  let wanted = sized(1460)
  var move = network.begin_walk(wanted, METRIC, network.empty_owned(IFINDEX))
  for feedback in [network.Observed(before), network.Persisted, network.Observed(before), network.MutationFailed("no reply"), network.Mutated, network.Mutated, network.Observed(configured_link(1460)), network.Persisted] {
    move = network.advance(move.walk, feedback)
  }
  if let network.Finished(outcome) = move.action {
    assert outcome.settled == .Converged and outcome.conflicts.is_empty()
    assert outcome.owned.mtu == network.MtuClaim(LINK_MTU, [1460])
  } else {
    assert false, "the reconciliation did not finish"
  }
}

test test_verification_notices_an_mtu_that_did_not_take {
  let planned = network.plan(sized(1460), METRIC, claiming(LINK_MTU, [LINK_MTU]), configured_link(LINK_MTU))
  assert network.verify(planned, configured_link(1460)).is_empty()
  assert network.verify(planned, configured_link(LINK_MTU)) == ["wrong_mtu 1500 not 1460"]
}

test test_a_host_prefix_reaches_its_router_through_an_on_link_route {
  let host_only = {...lease(ADDRESS, FOREIGN), prefix: 32, broadcast: ADDRESS}
  let expected = [routed(FOREIGN, 32, 0), routed(0, 0, FOREIGN)]
  assert network.desired_routes(host_only, METRIC) == expected
  assert network.desired_routes({...host_only, routers: []}, METRIC).is_empty()
  let kernel = kernel_model.Kernel(observed: link([], [], true), fail_at: -1, calls: 0)
  let journal = kernel_model.play(host_only, METRIC, network.empty_owned(IFINDEX), kernel, false)
  assert journal.outcome?.settled == .Converged and journal.kernel.observed.routes == expected
  let gone = kernel_model.play(null, METRIC, journal.outcome?.owned ?? network.empty_owned(IFINDEX), journal.kernel, false)
  assert gone.kernel.observed.routes.is_empty() and gone.kernel.observed.addresses.is_empty()
}
