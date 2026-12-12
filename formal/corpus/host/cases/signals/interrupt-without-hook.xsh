# host-trace {"section": "12.1", "model": {"inputs": ["arrive INT", "checkpoint"], "ending": "success", "stdout": ""}}
run sh -c r"kill -INT $PPID; exec sleep 1"
print "after"
