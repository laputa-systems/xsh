"""Non-billable Luna smoke on the real boundary.

A replay author stands in for the model: it returns a fixed program for each call and claims
the registered Luna route with `fixture` evidence, so every record is synthetic and
`luna-report` never scores it. Everything after the author is the real path: extraction, the
pinned checker and images, fixture services, judges and repair feedback.
"""

import json
from dataclasses import dataclass
from pathlib import Path

import model
import prompts
import trial
from config import LUNA_ROUTE
from tasks import Task

NOT_A_PROGRAM = "this reply is not a program"


@dataclass(frozen=True, slots=True)
class Case:
    name: str
    task: Task
    condition: str
    sample: int
    replies: tuple[str, ...]
    expected: tuple[str, ...]
    control: str


def fenced(arm: str, code: str) -> str:
    return f"```{prompts.TAGS[arm][0]}\n{code.rstrip()}\n```\n"


def cases(selected: list[Task], xsh: str) -> list[Case]:
    found = []
    for task in selected:
        for condition, spec in prompts.luna_conditions(xsh).items():
            arm = spec.arm
            reference = task.reference(arm)
            found.append(Case("known-good", task, condition, 0, (reference,), ("correct",), "the reference is correct"))
            found.append(Case(
                "public-repair", task, condition, 1, (NOT_A_PROGRAM, reference), ("rejected", "correct"),
                "checker feedback allows a repair",
            ))
            wrong = [(name, code) for name, program_arm, code in task.wrong_programs() if program_arm == arm]
            for offset, (name, code) in enumerate(wrong):
                found.append(Case(
                    f"wrong:{name}", task, condition, 2 + offset, (code,) * 3, ("wrong",),
                    "a completed wrong program ends the trial without judge feedback",
                ))
    return found


def replay_author(arm: str, replies: tuple[str, ...]) -> trial.LunaAuthor:
    calls: list[str] = []
    provider, model_id, effort = LUNA_ROUTE

    def author(prompt: str, room: Path, events_path: Path) -> tuple[model.Reply, str]:
        if any(room.iterdir()):
            raise AssertionError("the author room is not empty")
        text = replies[len(calls)]
        calls.append(prompt)
        reply = model.Reply(
            fenced(arm, text), model.Usage(input=0, output=0, cache_read=0, cache_write=0, reasoning=0, total=0),
            "stop", None, False, model_id, provider, effort, None, 0.0, 0, ["text"],
        )
        return reply, "fixture"

    return author


def run_case(case: Case, out: Path, plan: dict) -> dict:
    condition = prompts.luna_condition(case.condition)
    record = trial.run_trial(
        case.task, condition, case.sample, out, model.Backoff(0), plan["contexts"][case.condition]["sha256"],
        luna_author=replay_author(condition.arm, case.replies), synthetic=True,
    )
    observed = tuple(a.status for a in record.attempts)
    leaked = [
        a.index for a in record.attempts
        if a.status == "wrong" and a.feedback is not None
    ]
    passed = observed == case.expected and not leaked and record.state == "done"
    return {
        "case": case.name, "task": case.task.id, "condition": case.condition, "sample": case.sample,
        "control": case.control, "expected": list(case.expected), "observed": list(observed),
        "state": record.state, "judge_feedback_leaked": leaked, "passed": passed,
        "detail": record.attempts[-1].detail if record.attempts else "",
    }


def write(out: Path, rows: list[dict]) -> None:
    (out / "smoke.json").write_text(json.dumps(rows, indent=2) + "\n")
