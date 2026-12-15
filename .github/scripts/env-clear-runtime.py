from pathlib import Path
import subprocess
import tempfile

fixture = Path("tests/xsh/stdlib/process_command_env.xsh").read_text()
start = fixture.index("test test_command_argv_can_replace_or_empty_the_environment")
program = fixture[start:].split('r"""', 1)[1].split('"""', 1)[0]
with tempfile.TemporaryDirectory() as tmp:
    path = Path(tmp) / "clean-environment.xsh"
    path.write_text(program)
    result = subprocess.run(
        ["target/debug/xsh", str(path)],
        check=True, capture_output=True, text=True,
    )
    assert sorted(result.stdout.splitlines()) == [
        "ONLY=value", "PATH=/usr/bin:/bin", "parent|new",
    ], result
    print("Managed env_clear verified: default overlay, absent PATH, empty environment, custom PATH and exact bytes")
