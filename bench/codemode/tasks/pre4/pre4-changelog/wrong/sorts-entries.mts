import { readFileSync } from "node:fs";

type Commit = { kind: string; scope: string | null; breaking: boolean; text: string };

const SCOPED_BANG = /^([a-z]+)\(([A-Za-z0-9_./-]+)\)!: (.+)$/;
const SCOPED = /^([a-z]+)\(([A-Za-z0-9_./-]+)\): (.+)$/;
const PLAIN_BANG = /^([a-z]+)!: (.+)$/;
const PLAIN = /^([a-z]+): (.+)$/;
const KINDS = new Set(["feat", "fix", "perf", "docs", "refactor", "chore", "test", "build", "ci", "style", "revert"]);
const SECTIONS = ["Breaking Changes", "Features", "Fixes", "Performance", "Documentation", "Other"];
const TYPE_SECTION: Record<string, string> = {
  feat: "Features",
  fix: "Fixes",
  perf: "Performance",
  docs: "Documentation",
};

function parseCommit(text: string): Commit | null {
  let found = SCOPED_BANG.exec(text);
  if (found) {
    return KINDS.has(found[1]) ? { kind: found[1], scope: found[2], breaking: true, text: found[3] } : null;
  }
  found = SCOPED.exec(text);
  if (found) {
    return KINDS.has(found[1]) ? { kind: found[1], scope: found[2], breaking: false, text: found[3] } : null;
  }
  found = PLAIN_BANG.exec(text);
  if (found) {
    return KINDS.has(found[1]) ? { kind: found[1], scope: null, breaking: true, text: found[2] } : null;
  }
  found = PLAIN.exec(text);
  if (found) {
    return KINDS.has(found[1]) ? { kind: found[1], scope: null, breaking: false, text: found[2] } : null;
  }
  return null;
}

const args = process.argv.slice(2);
if (args.length !== 0) {
  console.error("usage: changelog");
  process.exit(2);
}

const parsed: Commit[] = [];
const bad: string[] = [];
for (const raw of readFileSync("/work/commits.txt", "utf8").split("\n")) {
  const subject = raw.trim();
  if (subject === "") continue;
  const found = parseCommit(subject);
  if (found === null) bad.push(subject);
  else parsed.push(found);
}

const blocks: string[] = [];
for (const section of SECTIONS) {
  const lines: string[] = [];
  for (const commit of parsed) {
    const chosen = commit.breaking ? "Breaking Changes" : (TYPE_SECTION[commit.kind] ?? "Other");
    if (chosen !== section) continue;
    lines.push(commit.scope === null ? `- ${commit.text}` : `- [${commit.scope}] ${commit.text}`);
  }
  lines.sort();
  if (lines.length > 0) blocks.push(`### ${section}\n` + lines.join("\n"));
}

if (blocks.length > 0) console.log(blocks.join("\n\n"));
for (const subject of bad) console.error(`unparsed: ${subject}`);
process.exitCode = bad.length > 0 ? 4 : 0;
