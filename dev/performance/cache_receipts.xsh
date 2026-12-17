##! Reads the optional ordered entry preparations in a runtime receipt.
##! A legacy receipt only has the final entry; keep older executables readable.

## Outcome of one entry preparation.
export type Entry = {lookup: Str, store: Str}

type Preparation = {kind: Str, lookup: Str, store: Str}
type Ordered = {preparations: List[Preparation]}

## Verifies extended receipt ordering and agreement with its legacy final entry.
export pure ordered_entries(text: Str, final: Entry) -> Result[List[Entry]?, Error] {
  return Ok(null) when "preparations" not in json.declared_keys(text)?
  let preparations = json.decode(text)?.require(Ordered)?.preparations
  guard preparations.len() == 2 and preparations[0].kind == "interface" and preparations[1].kind in ["command", "whole"] else {
    fail "invalid entry preparation order"
  }
  guard preparations[1].lookup == final.lookup and preparations[1].store == final.store else {
    fail "final entry receipt disagrees with its ordered preparations"
  }
  Ok([Entry(lookup: item.lookup, store: item.store) for item in preparations])
}
