use svc

type Plan = {flag: Str, waves: List[Int], max_errors: Int}

let plan = json.read(p"/work/rollout.json")?.require(Plan)?

let start = match svc.flag_get(plan.flag) {
  Ok(flag) => flag.percent
  Err(error) => {
    eprint f"rollout: cannot read {plan.flag}: {error.message}"
    exit 4
  }
}

var current = start
var previous = start
var complete = true

for wave in plan.waves {
  match svc.flag_set(plan.flag, wave) {
    Ok(_) => current = wave
    Err(_) => {
      complete = false
      break
    }
  }

  let healthy = match svc.health_check(plan.flag, wave) {
    Ok(health) => health.errors <= plan.max_errors
    Err(_) => false
  }

  if ! healthy {
    complete = false
    match svc.flag_set(plan.flag, previous) {
      Ok(_) => current = previous
      Err(_) => {}
    }

    break
  }

  previous = wave
}

print f"{current}"
if ! complete {
  exit 4
}
