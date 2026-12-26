##! Interpreter check of the exact inventory reader.

use inventory

test test_an_empty_inventory_is_read {
  let data = inventory.parse_repository({repository: "a", tags: [], inputs: [], inputs_fingerprint: "b"})?
  assert data.repository == "a"
  assert data.edges == []
}
