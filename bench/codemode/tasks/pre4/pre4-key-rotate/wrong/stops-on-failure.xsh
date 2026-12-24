use svc

type Row = {account: Str, outcome: Str, stage: Str?, kind: Str?}

pure kind_of(error: Error) -> Str {
  match error {
    svc.ServiceError.Timeout => "Timeout"
    svc.ServiceError.Unavailable => "Unavailable"
    svc.ServiceError.RateLimited => "RateLimited"
    svc.ServiceError.NotFound => "NotFound"
    svc.ServiceError.PermissionDenied => "PermissionDenied"
    svc.ServiceError.Invalid => "Invalid"
    svc.ServiceError.Conflict => "Conflict"
    else => "Failed"
  }
}

proc rotate(account: svc.Account) -> Row {
  let created = match svc.keys_create(account.name) {
    Ok(found) => found
    Err(error) => {
      return Row(account: account.name, outcome: "failed", stage: "create", kind: kind_of(error))
    }
  }

  match svc.keys_store(account.name, created.id, created.secret) {
    Ok(_) => {}
    Err(error) => {
      return Row(account: account.name, outcome: "failed", stage: "store", kind: kind_of(error))
    }
  }

  match svc.keys_verify(account.name, created.id) {
    Ok(_) => {}
    Err(error) => {
      return Row(account: account.name, outcome: "failed", stage: "verify", kind: kind_of(error))
    }
  }

  match svc.keys_revoke(account.name, account.current) {
    Ok(_) => Row(account: account.name, outcome: "rotated", stage: null, kind: null)
    Err(error) => Row(account: account.name, outcome: "failed", stage: "revoke", kind: kind_of(error))
  }
}

let accounts = svc.accounts_list(args[0])?
var results: List[Row] = []
for account in accounts |> sort-by .name {
  let row = rotate(account)
  results += [row]
  if row.outcome == "failed" {
    break
  }
}

print (json.encode({results: results})?)
if results |> any { .outcome == "failed" } {
  exit 5
}
