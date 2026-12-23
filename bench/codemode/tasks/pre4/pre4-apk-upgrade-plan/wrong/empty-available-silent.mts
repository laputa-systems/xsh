import { readFileSync } from "node:fs";

type Version = { parts: number[]; revision: number };

function parseVersion(text: string): Version {
  const at = text.indexOf("-r");
  const base = at >= 0 ? text.slice(0, at) : text;
  const revision = at >= 0 ? Number(text.slice(at + 2)) : 0;
  return { parts: base.split(".").map(Number), revision };
}

function compare(left: string, right: string): number {
  const a = parseVersion(left);
  const b = parseVersion(right);
  const count = Math.max(a.parts.length, b.parts.length);
  for (let i = 0; i < count; i++) {
    const x = i < a.parts.length ? a.parts[i] : 0;
    const y = i < b.parts.length ? b.parts[i] : 0;
    if (x !== y) return x < y ? -1 : 1;
  }
  if (a.revision !== b.revision) return a.revision < b.revision ? -1 : 1;
  return 0;
}

function load(path: string): Map<string, string> {
  const records = new Map<string, string>();
  for (const line of readFileSync(path, "utf8").split("\n")) {
    const text = line.trim();
    if (text === "") continue;
    const fields = text.split(/\s+/);
    records.set(fields[0], fields[1]);
  }
  return records;
}

const installed = load("/work/installed");
const available = load("/work/available");
const names = [...new Set([...installed.keys(), ...available.keys()])].sort((a, b) =>
  a < b ? -1 : a > b ? 1 : 0,
);
const lines: string[] = [];
if (available.size > 0) {
  for (const name of names) {
    const old = installed.get(name);
    const now = available.get(name);
    if (old !== undefined && now !== undefined) {
      if (compare(now, old) > 0) lines.push(`upgrade ${name} ${old} -> ${now}`);
    } else if (old !== undefined) {
      lines.push(`vanished ${name} ${old}`);
    } else if (now !== undefined) {
      lines.push(`new ${name} ${now}`);
    }
  }
}
if (lines.length > 0) console.log(lines.join("\n"));
