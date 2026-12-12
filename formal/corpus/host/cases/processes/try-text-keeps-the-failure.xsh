# host-trace {"section": "11.1", "model": {"check": "outcome", "form": "text", "position": "value", "caught": true}}
let described = try run.text sh -c "exit 3"
let label = if let Ok(text) = described { text.trim() } else { "unknown" }
