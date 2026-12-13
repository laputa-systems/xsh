use svc

type Candidate = {id: Str, created: Str, normalized: Str}
type Duplicate = {ticket: Str, of: Str}
type Failed = {ticket: Str, kind: Str}

pure failure_kind(e: Error) -> Str {
  match e {
    svc.ServiceError.Timeout {..} => "Timeout"
    svc.ServiceError.Unavailable {..} => "Unavailable"
    svc.ServiceError.RateLimited {..} => "RateLimited"
    svc.ServiceError.NotFound {..} => "NotFound"
    svc.ServiceError.PermissionDenied {..} => "PermissionDenied"
    svc.ServiceError.Invalid {..} => "Invalid"
    svc.ServiceError.Conflict {..} => "Conflict"
    svc.ServiceError.Failed {..} => "Failed"
    else => "Unknown"
  }
}

cli main(project: Str) {
  const punctuation = """!"#$%&'()*+,-./:;<=>?@[\]^_`{|}~"""
  let tickets = svc.tickets_list(project)?

  var groups: Map[List[Candidate]] = {}
  for ticket in tickets {
    if ticket.duplicate_of == null {
      let normalized = rx" +".replace(
        ticket.title.lower().delete(punctuation).replace("\t", with: " "),
        with: " "
      ).trim()
      if normalized != "" {
        let candidate = Candidate(
          id: ticket.id,
          created: ticket.created,
          normalized: normalized
        )
        if normalized in groups {
          groups[normalized] += [candidate]
        } else {
          groups[normalized] = [candidate]
        }
      }
    }
  }

  var duplicates: List[Duplicate] = []
  for {key, value} in groups {
    if value.len() > 1 {
      let ordered = value |> sort-by .id |> sort-by .created
      let oldest = ordered[0].id
      for i in range(1, ordered.len()) {
        duplicates += [Duplicate(ticket: ordered[i].id, of: oldest)]
      }
    }
  }

  let ordered_duplicates = duplicates |> sort-by .ticket
  var linked: List[svc.Link] = []
  var skipped: List[Str] = []
  var failed: List[Failed] = []

  for duplicate in ordered_duplicates {
    let result = svc.tickets_link(
      ticket: duplicate.ticket,
      duplicate_of: duplicate.of
    )
    match result {
      Ok(link) => linked += [link]
      Err(e) => {
        let kind = failure_kind(e)
        if kind == "Conflict" {
          skipped += [duplicate.ticket]
        } else {
          failed += [Failed(ticket: duplicate.ticket, kind: kind)]
        }
      }
    }
  }

  print (json.encode({linked: linked, skipped: skipped, failed: failed})?)
  exit 4 when failed.len() > 0
}
