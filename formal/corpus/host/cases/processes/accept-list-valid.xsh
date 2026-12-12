# host-trace {"section": "11.3", "model": {"check": "accept", "codes": [0, 2]}}
proc codes() -> List[Int] { [0, 2] }
run --accept=codes() true
