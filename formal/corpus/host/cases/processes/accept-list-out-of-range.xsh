# host-trace {"section": "11.3", "model": {"check": "accept", "codes": [0, 300]}}
proc codes() -> List[Int] { [0, 300] }
run --accept=codes() true
