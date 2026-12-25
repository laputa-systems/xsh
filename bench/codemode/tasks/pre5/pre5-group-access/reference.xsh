use svc

type Visit = {group: Str, via: List[Str]}
type UserRow = {user: Str, via: List[Str]}
type UnreadRow = {group: Str, kind: Str}

let resource = args.get(0) ?? ""
if args.len() != 1 or resource == "" {
  eprint "expected exactly one nonempty resource ID"
  exit 2
}

let roots = svc.access_roots(resource)?
var queued: Map[Bool] = {}
var queue: List[Visit] = []
var user_paths: Map[List[Str]] = {}
var unread: List[UnreadRow] = []

for group in roots |> sort() {
  if !(queued.get(group) ?? false) {
    queued[group] = true
    queue += [Visit(group: group, via: [group])]
  }
}

# Sorted roots and sorted children put equal-length paths in lexical order.
var head = 0
while head < queue.len() {
  let visit = queue[head]
  head += 1
  match svc.directory_members(visit.group) {
    Ok(members) => {
      for user in members.users {
        if user_paths.get(user) is Err(_) {
          user_paths[user] = visit.via
        }
      }
      for group in members.groups |> sort() {
        if !(queued.get(group) ?? false) {
          queued[group] = true
          queue += [Visit(group: group, via: visit.via + [group])]
        }
      }
    }
    Err(error) => {
      let kind = match error {
        svc.ServiceError.Timeout {..} => "Timeout"
        svc.ServiceError.Unavailable {..} => "Unavailable"
        svc.ServiceError.RateLimited {..} => "RateLimited"
        svc.ServiceError.NotFound {..} => "NotFound"
        svc.ServiceError.PermissionDenied {..} => "PermissionDenied"
        svc.ServiceError.Invalid {..} => "Invalid"
        svc.ServiceError.Conflict {..} => "Conflict"
        else => "Failed"
      }
      unread += [UnreadRow(group: visit.group, kind: kind)]
    }
  }
}

var users: List[UserRow] = []
for {key, value} in user_paths {
  users += [UserRow(user: key, via: value)]
}

print (json.encode({users, unread})?)
exit 4 unless unread.is_empty()
exit 0
