import { readFileSync } from "node:fs";
import * as svc from "./svc.mts";

type Op = "create" | "update" | "delete";
type Step = { op: Op; source: string; action: string };
type Change = { step: Step; priority: number; restrictive: boolean };
const chain = "ingress";

function invalid(message: string, status: number): never {
  console.error(message);
  process.exit(status);
}

function parse(text: string): Map<string, svc.Rule> {
  const lines = text.split(/\r?\n/);
  if (lines[lines.length - 1] === "") lines.pop();
  const rules = new Map<string, svc.Rule>();
  for (const line of lines) {
    const match = /^([a-z][a-z0-9-]*) (allow|deny) ([1-9][0-9]{0,3})$/.exec(line);
    if (!match || match[0] !== line) invalid("malformed rule", 4);
    const [, source, action, number] = match;
    const key = `${source} ${action}`;
    if (rules.has(key)) invalid("duplicate rule", 4);
    rules.set(key, { source, action, priority: Number(number) });
  }
  return rules;
}

const args = process.argv.slice(2);
if (args.length !== 1) invalid("usage: firewall-sync RULE_FILE", 2);
const desired = parse(readFileSync(args[0], "utf8"));
const live = await svc.rulesList({ chain });
const current = new Map<string, svc.Rule>(
  live.map(rule => [`${rule.source} ${rule.action}`, rule] as const),
);

const keys = [...new Set([...current.keys(), ...desired.keys()])].sort();
const changes: Change[] = [];
for (const key of keys) {
  const old = current.get(key)?.priority;
  const next = desired.get(key)?.priority;
  if (old === next) continue;
  const [source, action] = key.split(" ");
  const op: Op = old === undefined ? "create" : next === undefined ? "delete" : "update";
  const movesEarlier = (next ?? Infinity) < (old ?? Infinity);
  const restrictive = movesEarlier === (action === "deny");
  changes.push({ step: { op, source, action }, priority: next ?? 0, restrictive });
}

const ordered = [
  ...changes.filter(c => c.step.op === "delete"),
  ...changes.filter(c => c.step.op !== "delete" && c.restrictive),
  ...changes.filter(c => c.step.op !== "delete" && !c.restrictive),
];
const completed: Step[] = [];
let failure: (Step & { kind: string }) | null = null;
for (const { step, priority } of ordered) {
  const { op, source, action } = step;
  const identity = { chain, source, action };
  try {
    if (op === "create") await svc.rulesCreate({ ...identity, priority });
    else if (op === "update") await svc.rulesUpdate({ ...identity, priority });
    else await svc.rulesDelete(identity);
    completed.push(step);
  } catch (error) {
    if (!(error instanceof svc.ServiceError)) throw error;
    failure = { ...step, kind: error.kind };
    break;
  }
}
console.log(JSON.stringify({ completed, failure }));
process.exitCode = failure === null ? 0 : 5;
