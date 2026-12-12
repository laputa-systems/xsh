# host-trace {"section": "13.5", "model": {"kind": "batch", "count": 2, "items": [1, 2, 3, 4, 5]}}
print f"{json.encode([1, 2, 3, 4, 5] |> batch(count: 2))?}"
