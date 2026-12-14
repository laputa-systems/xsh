import { readFileSync } from "node:fs";

type Span = { name: string; protocol: string; lo: number; hi: number };
type Hit = { first: string; second: string; protocol: string; lo: number; hi: number };

function number(text: string): number | null {
  if (!/^[1-9][0-9]*$/.test(text)) return null;
  const value = Number(text);
  return value <= 65535 ? value : null;
}

function rangeOf(host: unknown): { lo: number; hi: number } | null {
  if (typeof host !== "string") return null;
  const parts = host.split("-");
  if (parts.length === 1) {
    const only = number(parts[0]);
    return only === null ? null : { lo: only, hi: only };
  }
  if (parts.length === 2) {
    const lo = number(parts[0]);
    const hi = number(parts[1]);
    return lo === null || hi === null || lo > hi ? null : { lo, hi };
  }
  return null;
}

function invalid(message: string): never {
  console.error("services.json is not valid: " + message);
  process.exit(2);
}

let raw: unknown;
try {
  raw = JSON.parse(readFileSync("/work/services.json", "utf8"));
} catch (error) {
  invalid(String(error));
}
if (!Array.isArray(raw)) invalid("not an array");

const spans: Span[] = [];
for (const service of raw as unknown[]) {
  const entry = service as { name?: unknown; ports?: unknown };
  if (typeof entry !== "object" || entry === null || typeof entry.name !== "string" || !Array.isArray(entry.ports)) {
    invalid("bad service");
  }
  for (const item of entry.ports as unknown[]) {
    const port = item as { host?: unknown; protocol?: unknown };
    if (typeof port !== "object" || port === null) invalid("bad port");
    const range = rangeOf(port.host);
    const protocol = port.protocol === undefined || port.protocol === null ? "tcp" : port.protocol;
    if (range === null || (protocol !== "tcp" && protocol !== "udp")) invalid(entry.name + " publishes " + String(port.host));
    spans.push({ name: entry.name, protocol, lo: range.lo, hi: range.hi });
  }
}

const hits = new Map<string, Hit>();
for (const a of spans) {
  for (const b of spans) {
    if (a.name < b.name && a.protocol === b.protocol) {
      const lo = Math.max(a.lo, b.lo);
      const hi = Math.min(a.hi, b.hi);
      if (lo <= hi) hits.set([a.name, b.name, a.protocol, lo, hi].join(" "), { first: a.name, second: b.name, protocol: a.protocol, lo, hi });
    }
  }
}

const compare = (x: string, y: string) => (x < y ? -1 : x > y ? 1 : 0);
const ordered = [...hits.values()].sort(
  (a, b) => compare(a.first, b.first) || compare(a.second, b.second) || compare(a.protocol, b.protocol) || compare(String(a.lo), String(b.lo)) || compare(String(a.hi), String(b.hi)),
);
for (const hit of ordered) {
  const shared = hit.lo === hit.hi ? String(hit.lo) : hit.lo + "-" + hit.hi;
  console.log(hit.first + " " + hit.second + " " + hit.protocol + " " + shared);
}
process.exit(ordered.length > 0 ? 4 : 0);
