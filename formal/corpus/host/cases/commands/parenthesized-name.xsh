# host-trace {"section": "10.2", "model": {"target": {"single": {"str": "true"}}, "typed": true, "args": [{"typed": {"str": "v"}}, {"word": [{"interp": {"str": "v"}}]}, {"typed": {"str": "w"}}, {"word": [{"interp": {"str": "w"}}]}, {"word": [{"text": "record.field"}]}]}}
let name = "v"
let record = {field: "w"}
run true (name) $name (record.field) $record.field record.field
