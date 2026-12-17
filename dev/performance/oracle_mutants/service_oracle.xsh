##! Benchmark scenario oracles and process-group handling.

## Status facts the service oracle reads; absent fields read as false or zero.
export type ServiceState = {pid: Int, wanted_down: Bool, running: Bool, ready: Bool}

## Read the oracle fields from a decoded xinit status document.
export pure service_state(value: Any) -> ServiceState {
  let desired = (json.get(value, ["desired"]) ?? "").require(Str) ?? ""
  let state = (json.get(value, ["state"]) ?? "").require(Str) ?? ""
  {
    pid: (json.get(value, ["pid"]) ?? 0).require(Int) ?? 0,
    wanted_down: desired == "down",
    running: state == "running",
    ready: (json.get(value, ["ready"]) ?? false).require(Bool) ?? false,
  }
}

## A stopped service became a running, ready service owned by the notifier.
export pure service_oracle(before: ServiceState, after: ServiceState, notified: Int) -> Bool {
  before.pid == 0 and before.wanted_down and after.pid > 0 and after.ready and after.running and after.pid == notified
}
