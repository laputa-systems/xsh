import { readFileSync } from "node:fs";
import * as svc from "./svc.mts";

type Wanted = { name: string; email: string };
type Failure = { name: string; action: string; kind: string };

const byteOrder = (a: string, b: string) => Buffer.compare(Buffer.from(a), Buffer.from(b));

const wanted = JSON.parse(readFileSync("/work/users.json", "utf8")) as Wanted[];
const listed = new Map<string, boolean>();
const all: [string, boolean][] = [];
let cursor: string | null = null;
for (let read = 0; read < 20; read++) {
  const page = await svc.usersPage({ cursor });
  for (const user of page.users) {
    all.push([user.name, user.enabled]);
    listed.set(user.name, user.enabled);
  }
  if (page.next === null) break;
  cursor = page.next;
}

const created: string[] = [];
const enabled: string[] = [];
const disabled: string[] = [];
const failed: Failure[] = [];
let touched = 0;

async function change(name: string, action: string, run: () => Promise<unknown>, done: string[]): Promise<void> {
  try {
    await run();
    done.push(name);
  } catch (error) {
    if (!(error instanceof svc.ServiceError)) throw error;
    failed.push({ name, action, kind: error.kind });
  }
}

for (const user of wanted) {
  const current = listed.get(user.name);
  if (current === undefined) {
    await change(user.name, "create", () => svc.usersCreate({ name: user.name, email: user.email }), created);
  } else if (!current) {
    touched += 1;
    await change(user.name, "enable", () => svc.usersEnable({ name: user.name }), enabled);
  }
}

const desired = new Set(wanted.map((user) => user.name));
for (const [name, on] of all) {
  if (on && !desired.has(name)) {
    touched += 1;
    await change(name, "disable", () => svc.usersDisable({ name }), disabled);
  }
}

console.log(JSON.stringify({
  created: created.sort(byteOrder),
  enabled: enabled.sort(byteOrder),
  disabled: disabled.sort(byteOrder),
  failed: failed.sort((a, b) => byteOrder(a.name, b.name)),
  unchanged: listed.size - touched,
}));
process.exitCode = failed.length > 0 ? 4 : 0;
