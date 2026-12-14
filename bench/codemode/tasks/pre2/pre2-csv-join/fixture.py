import csv
import io
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, tree_effects, write

OLD_JOINED = "order_id,user_id,name,country,amount\nold,old,Old,XX,0\n"
WANTED = ["order_id", "user_id", "name", "country", "amount"]

PLANS = {
    "public": {
        "users": [
            ["user_id", "name", "country"],
            ["u1", "Ada Lovelace", "UK"],
            ["u2", "Smith, Jane", "US"],
            ["7", 'Pat "PJ" O\'Neil', "IE"],
            ["007", "Bond", "UK"],
            ["u5", "Two\nLines", "FR"],
            ["u9", "", "DE"],
        ],
        "orders": [
            ["order_id", "user_id", "amount"],
            ["o1", "u1", "19.90"],
            ["o2", "u2", "5"],
            ["o3", "u404", "7.25"],
            ["o4", "7", "100"],
            ["o5", "007", "1e3"],
            ["o6", "u2", "8"],
            ["o7", "", "3"],
            ["o8", "u5", "1,000.50"],
            ["o9", "U1", "2"],
            ["o10", "u9", "0"],
        ],
        "old": True,
    },
    "shuffled": {
        "users": [
            ["country", "user_id", "last_seen", "name"],
            ["NL", "b-2", "2026-01-01", "Eva"],
            ["", "b-1", "never", '"Quoted" Name'],
            ["BE", "b-3", "2026-02-02", "Zoe, the Third"],
        ],
        "orders": [
            ["amount", "note", "order_id", "user_id"],
            ["10.5", "first, urgent", "x9", "b-3"],
            ["0", "", "x1", "b-1"],
            ["99", "multi\nline note", "x5", "b-2"],
            ["3", "again", "x2", "b-3"],
        ],
        "old": False,
    },
    "empty": {
        "users": [["user_id", "name", "country"]],
        "orders": [["order_id", "user_id", "amount"], ["z1", "a", "1"], ["z2", "b", "2"]],
        "old": True,
    },
    "nocolumn": {
        "users": [["id", "name", "country"], ["u1", "Ada", "UK"]],
        "orders": [["order_id", "user_id", "amount"], ["o1", "u1", "5"]],
        "old": True,
    },
}


def render(rows: list[list[str]]) -> str:
    buffer = io.StringIO(newline="")
    csv.writer(buffer, lineterminator="\n").writerows(rows)
    return buffer.getvalue()


def parse(text: str) -> list[list[str]]:
    return list(csv.reader(io.StringIO(text, newline="")))


def expected(variant: str) -> tuple[list[list[str]] | None, int]:
    """The joined rows, or None when the input is unusable, and the number of skipped orders."""
    plan = PLANS[variant]
    users, orders = plan["users"], plan["orders"]
    if not {"user_id", "name", "country"} <= set(users[0]) or not {"order_id", "user_id", "amount"} <= set(orders[0]):
        return None, 0
    by_id = {row[users[0].index("user_id")]: dict(zip(users[0], row)) for row in users[1:]}
    joined, skipped = [WANTED], 0
    for row in orders[1:]:
        order = dict(zip(orders[0], row))
        user = by_id.get(order["user_id"])
        if user is None:
            skipped += 1
            continue
        joined.append([order["order_id"], order["user_id"], user["name"], user["country"], order["amount"]])
    return joined, skipped


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    write(work, "users.csv", render(plan["users"]))
    write(work, "orders.csv", render(plan["orders"]))
    if plan["old"]:
        write(work, "joined.csv", OLD_JOINED)
    return Setup()


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    joined, skipped = expected(variant)
    effects = tree_effects(outcome.before, outcome.after)
    if joined is None:
        if outcome.exit != 2:
            return Verdict.wrong(f"exit status {outcome.exit}, expected 2")
        if outcome.stdout.strip():
            return Verdict.wrong("standard output is not empty after a usage error")
        if not outcome.stderr.strip():
            return Verdict.wrong("no message on standard error")
        if any(effects[k] for k in ("created", "deleted", "modified")):
            return Verdict.wrong(f"files changed after an unusable input: {effects}")
        return Verdict.ok()
    if outcome.exit != 0:
        return Verdict.wrong(f"exit status {outcome.exit}, expected 0")
    if effects["deleted"] or set(effects["created"]) - {"joined.csv"} or set(effects["modified"]) - {"joined.csv"}:
        return Verdict.wrong(f"unexpected file changes: {effects}")
    path = work / "joined.csv"
    if not path.is_file():
        return Verdict.wrong("joined.csv was not written")
    text = path.read_text()
    if not text.endswith("\n"):
        return Verdict.wrong("joined.csv does not end with a newline")
    try:
        found = parse(text)
    except csv.Error as error:
        return Verdict.wrong(f"joined.csv is not CSV: {error}")
    if found != joined:
        return Verdict.wrong("joined.csv differs from the expected join")
    if "joined.csv" in outcome.before and outcome.before["joined.csv"]["inode"] == outcome.after["joined.csv"]["inode"]:
        return Verdict.wrong("joined.csv was rewritten in place instead of being replaced atomically")
    if outcome.stdout.strip() != str(len(joined) - 1):
        return Verdict.wrong(f"printed {outcome.stdout.strip()!r}, expected {len(joined) - 1}")
    lines = [line for line in outcome.stderr.splitlines() if line.strip()]
    if lines != ([f"skipped {skipped}"] if skipped else []):
        return Verdict.wrong(f"standard error {lines!r}, expected the skipped count {skipped}")
    return Verdict.ok(joined=len(joined) - 1, skipped=skipped)
