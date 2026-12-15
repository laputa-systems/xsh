from base64 import b64encode
from pathlib import Path
import re
import sys

connected = "formal/Xsh/Conformance/Connected/RawRecordDocuments.lean"
if len(sys.argv) > 1:
    path = Path(connected)
    source = path.read_text()
    log = Path(sys.argv[1]).read_text()
    pattern = r"^def (recordRaw(?:Instruction|Function)Codes) : List Nat :=\n  \[[\d,\s]+\]"
    found = list(re.finditer(pattern, log, re.M))
    if not found or len({m.group(1) for m in found}) != len(found):
        sys.exit("Expected distinct generated connected-record definitions")
    for match in found:
        name = match.group(1)
        source, count = re.subn(
            pattern.replace("(recordRaw(?:Instruction|Function)Codes)", name),
            lambda _: match.group(0),
            source,
            flags=re.M,
        )
        if count != 1:
            sys.exit(f"Expected unique canonical definition: {name}")
    path.write_text(source)
else:
    for path in [
        "formal/Xsh/IR/Raw/Schema.lean",
        "formal/Xsh/IR/Raw/Exported.lean",
        "formal/Xsh/IR/Raw/ExportedFeatures.lean",
        connected,
    ]:
        data = b64encode(Path(path).read_bytes()).decode()
        for offset in range(0, len(data), 16384):
            print(f"GENERATED {path} {offset} {data[offset:offset + 16384]}")

