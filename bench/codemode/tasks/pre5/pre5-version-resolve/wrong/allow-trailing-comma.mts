import { readFileSync } from "node:fs";

const nameForm = /^[a-z][a-z0-9-]*$/;
const versionForm = /^(?:0|[1-9][0-9]{0,2})(?:\.(?:0|[1-9][0-9]{0,2})){2}$/;
const matches = (form: RegExp, text: string) => form.exec(text)?.[0] === text;
const rank = (text: string) => text.split(".").reduce((n, part) => n * 1000 + Number(part), 0);

type Check = (n: number) => boolean;
const available = new Map<string, string[]>();
const required = new Map<string, Check[]>();
const invalid: { file: string; line: number }[] = [];

function read(file: string, accept: (name: string, value: string) => boolean): void {
  readFileSync(`/work/${file}`, "utf8").split("\n").forEach((line, i) => {
    if (line === "") return;
    const fields = line.split("\t");
    if (fields.length !== 2 || !matches(nameForm, fields[0]) || !accept(fields[0], fields[1])) {
      invalid.push({ file, line: i + 1 });
    }
  });
}

if (process.argv.length !== 2) {
  console.error("usage: version-resolve (no arguments)");
  process.exit(2);
}

read("catalog.tsv", (name, value) => {
  if (!matches(versionForm, value)) return false;
  const versions = available.get(name) ?? [];
  versions.push(value);
  available.set(name, versions);
  return true;
});

read("requirements.tsv", (name, value) => {
  const checks: Check[] = [];
  for (const term of (value.endsWith(",") ? value.slice(0, -1) : value).split(",")) {
    const op = /^(>=|=|<)/.exec(term)?.[0];
    if (op === undefined) return false;
    const bound = term.slice(op.length);
    if (!matches(versionForm, bound)) return false;
    const limit = rank(bound);
    checks.push(n => op === ">=" ? n >= limit : op === "<" ? n < limit : n === limit);
  }
  required.set(name, [...(required.get(name) ?? []), ...checks]);
  return true;
});

if (invalid.length !== 0) {
  console.log(JSON.stringify({ invalid }));
  process.exitCode = 4;
} else {
  const results: { name: string; version: string | null }[] = [];
  for (const name of [...required.keys()].sort()) {
    const checks = required.get(name)!;
    let best: string | null = null;
    for (const version of available.get(name) ?? []) {
      if (checks.every(check => check(rank(version))) && (best === null || rank(version) > rank(best))) {
        best = version;
      }
    }
    results.push({ name, version: best });
  }
  console.log(JSON.stringify({ results }));
  process.exitCode = results.some(row => row.version === null) ? 5 : 0;
}
