# host-trace {"section": "11.3", "model": {"check": "accept", "codes": [0, -1]}}
proc codes() -> List[Int] { [0, -1] }
run --accept=codes() true
