##! Fleet status and text filtering.

## Match any selected group and search the folded name or the exact key.
export pure visible(selected: List[Str], group: Str, name: Str, key: Str, text: Str) -> Bool {
  (selected.len() == 0 or group in selected) and (text in name.lower() or text in key)
}
