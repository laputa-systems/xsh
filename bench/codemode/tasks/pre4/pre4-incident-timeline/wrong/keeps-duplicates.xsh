use svc

if args.is_empty() {
  eprint "usage: incident-timeline SOURCE..."
  exit 2
}

let sources = args |> sort-by { |name| name }
var kept: List[svc.Event] = []
var unavailable: List[Str] = []
var duplicates = 0

for source in sources {
  var offset = 0
  var more = true
  while more {
    match svc.events_page(source, offset, 3) {
      Ok(page) => {
        for event in page {
          kept += [event]
        }
        if page.len() < 3 {
          more = false
        } else {
          offset += 3
        }
      }
      Err(_) => {
        unavailable += [source]
        more = false
      }
    }
  }
}

let timeline = kept |> sort-by { |event| event.at + " " + event.id }
print (json.encode({events: timeline, unavailable: unavailable, duplicates: duplicates})?)
if ! unavailable.is_empty() {
  exit 4
}
