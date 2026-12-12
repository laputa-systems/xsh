# host-trace {"section": "11.5", "model": {"check": "limit", "form": "text", "sizes": [16777216]}}
let captured = run.text head -c 16777216 /dev/zero
print ${captured.byte_len()}
