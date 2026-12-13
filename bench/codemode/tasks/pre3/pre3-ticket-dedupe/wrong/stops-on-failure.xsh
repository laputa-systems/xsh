use svc

type Link = {ticket: Str, of: Str}

type Failure = {ticket: Str, kind: Str}

const punctuation = rx"[!-/:-@\[-`{-~]"

pure kind_of(error: Error) -> Str {
  match error {
    svc.ServiceError.Timeout {..} => "Timeout"
    svc.ServiceError.Unavailable {..} => "Unavailable"
    svc.ServiceError.RateLimited {..} => "RateLimited"
    svc.ServiceError.NotFound {..} => "NotFound"
    svc.ServiceError.PermissionDenied {..} => "PermissionDenied"
    svc.ServiceError.Invalid {..} => "Invalid"
    svc.ServiceError.Conflict {..} => "Conflict"
    else => "Failed"
  }
}

pure normalize(title: Str) -> Str {
  punctuation.replace(title.lower(), with: "").fields().join(" ")
}

cli main(project: Str) {
  var groups: Map[List[svc.Ticket]] = {}
  for ticket in svc.tickets_list(project)? {
    let key = normalize(ticket.title)
    if ticket.duplicate_of == null and key != "" {
      groups = groups.set(key, (groups.get(key) ?? []) + [ticket])
    }
  }

  var links: List[Link] = []
  for key in groups.keys() {
    let members = groups.get(key) ?? []
    var first = members[0]
    for member in members {
      if member.created < first.created or (member.created == first.created and member.id < first.id) {
        first = member
      }
    }

    for member in members {
      if member.id != first.id {
        links += [Link(ticket: member.id, of: first.id)]
      }
    }
  }

  var linked: List[Link] = []
  var skipped: List[Str] = []
  var failed: List[Failure] = []
  for link in links |> sort-by .ticket {
    match svc.tickets_link(link.ticket, link.of) {
      Ok(_) => linked += [link]
      Err(error) => {
        let kind = kind_of(error)
        if kind == "Conflict" {
          skipped += [link.ticket]
        } else {
          failed += [Failure(ticket: link.ticket, kind:)]
          break
        }
      }
    }
  }

  print (json.encode({linked: linked, skipped: skipped, failed: failed})?)
  if ! failed.is_empty() {
    exit 4
  }
}
