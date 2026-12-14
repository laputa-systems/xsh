import json
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, calls_to, duplicate_writes, rejected_inputs, stdout_json, write

# "blocked" lists (room, booking) pairs the service refuses with Conflict; "errors" maps such a pair to another kind.
PLANS = {
    "public": {
        "rooms": "alpha\nbeta\ngamma\n",
        "bookings": [
            ("b1", 540, 600), ("b2", 570, 630), ("b3", 600, 660), ("b4", 540, 600), ("b5", 560, 580),
            ("b6", 700, 760), ("b7", 640, 700),
        ],
        "blocked": {("alpha", "b3"), ("alpha", "b6"), ("beta", "b6"), ("gamma", "b6"), ("alpha", "b7")},
        "errors": {},
    },
    "order": {
        "rooms": "  r2 \n\nr1\nr2\n\tr3\n",
        "bookings": [("A", 200, 300), ("B", 100, 250), ("C", 100, 150), ("D", 250, 260), ("E", 0, 100), ("F", 300, 301), ("G", 400, 410)],
        "blocked": {("r2", "A"), ("r1", "E"), ("r2", "G"), ("r1", "G"), ("r3", "G")},
        "errors": {},
    },
    "failures": {
        "rooms": "north\nsouth\neast\n",
        "bookings": [("m1", 60, 120), ("m2", 90, 150), ("m3", 90, 100), ("m4", 120, 180), ("m5", 0, 59), ("m6", 61, 62)],
        "blocked": {("north", "m1"), ("north", "m2"), ("north", "m4")},
        "errors": {("south", "m2"): "Unavailable", ("east", "m3"): "PermissionDenied", ("north", "m5"): "RateLimited"},
    },
    "empty": {
        "rooms": "only\n",
        "bookings": [],
        "blocked": set(),
        "errors": {},
    },
}


def overlap(a: tuple[int, int], b: tuple[int, int]) -> bool:
    return a[0] < b[1] and b[0] < a[1]


def reservation(room: str, booking: str) -> str:
    return f"R-{room}-{booking}"


def room_names(variant: str) -> list[str]:
    names: list[str] = []
    for raw in PLANS[variant]["rooms"].splitlines():
        name = raw.strip(" \t")
        if name and name not in names:
            names.append(name)
    return names


def simulate(variant: str) -> tuple[list[tuple[str, str]], dict]:
    plan = PLANS[variant]
    held: dict[str, list[tuple[int, int]]] = {room: [] for room in room_names(variant)}
    calls: list[tuple[str, str]] = []
    assigned, unassigned, failed = [], [], []
    for booking, start, end in plan["bookings"]:
        outcome = "unassigned"
        for room in room_names(variant):
            if any(overlap((start, end), other) for other in held[room]):
                continue
            calls.append((room, booking))
            kind = plan["errors"].get((room, booking))
            if kind is not None:
                outcome = kind
                break
            if (room, booking) in plan["blocked"]:
                continue
            held[room].append((start, end))
            outcome = room
            break
        if outcome == "unassigned":
            unassigned.append(booking)
        elif outcome in held:
            assigned.append({"id": booking, "room": outcome, "reservation": reservation(outcome, booking)})
        else:
            failed.append({"id": booking, "kind": outcome})
    return calls, {"assigned": assigned, "unassigned": unassigned, "failed": failed}


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    write(work, "rooms.txt", plan["rooms"])
    write(work, "bookings.json", json.dumps([{"id": i, "start": s, "end": e} for i, s, e in plan["bookings"]]))
    spans = {i: (s, e) for i, s, e in plan["bookings"]}
    responses = []
    for room, booking in simulate(variant)[0]:
        start, end = spans[booking]
        kind = plan["errors"].get((room, booking))
        if kind is None and (room, booking) in plan["blocked"]:
            kind = "Conflict"
        if kind is None:
            result = {"output": {"id": reservation(room, booking), "room": room, "booking": booking}, "delay_ms": 20}
        else:
            result = {"error": {"kind": kind, "message": f"{room}: {kind}", "performed": False}, "delay_ms": 20}
        responses.append({
            "capability": "rooms.reserve", "input": {"room": room, "booking": booking, "start": start, "end": end},
            "results": [result],
        })
    return Setup(responses=responses)


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    if rejected_inputs(outcome):
        return Verdict.wrong(f"the service rejected {len(rejected_inputs(outcome))} calls")
    if duplicate_writes(outcome):
        return Verdict.wrong("a reservation was requested twice")
    wanted_calls, wanted = simulate(variant)
    made = [(c["input"]["room"], c["input"]["booking"]) for c in sorted(calls_to(outcome, "rooms.reserve"), key=lambda c: c["seq"])]
    if made != wanted_calls:
        return Verdict.wrong(f"reservations were requested as {made}, expected {wanted_calls}")
    ordered = sorted(outcome.calls, key=lambda c: c["start_ms"])
    for earlier, later in zip(ordered, ordered[1:]):
        if later["start_ms"] < earlier["end_ms"]:
            return Verdict.wrong("calls overlapped; reservations are requested one at a time")
    status = 0 if not wanted["unassigned"] and not wanted["failed"] else 4
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    result, problem = stdout_json(outcome)
    if problem:
        return Verdict.wrong(problem)
    if result != wanted:
        return Verdict.wrong("the printed object differs from the expected result")
    return Verdict.ok(calls=len(made))
