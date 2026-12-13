import { readFileSync, renameSync, writeFileSync } from "node:fs";

type Line = { kind: "blank" | "comment" | "header" | "setting" | "bad"; name: string; value: string; text: string };

const trim = (text: string) => text.replace(/^[ \t]+|[ \t]+$/g, "");

function classify(text: string): Line {
  const t = trim(text);
  const line = (kind: Line["kind"], name = "", value = ""): Line => ({ kind, name, value, text });
  if (t === "") return line("blank");
  if (t.startsWith("#") || t.startsWith(";")) return line("comment");
  if (t.startsWith("[") && t.endsWith("]")) {
    const inner = trim(t.slice(1, -1));
    return inner !== "" && !inner.includes("[") && !inner.includes("]") ? line("header", inner) : line("bad");
  }
  const eq = text.indexOf("=");
  if (eq >= 0) {
    const key = trim(text.slice(0, eq));
    if (key !== "" && !key.startsWith("[")) return line("setting", key, trim(text.slice(eq + 1)));
  }
  return line("bad");
}

function parse(file: string): Line[] {
  const text = readFileSync(`/work/${file}`, "utf8");
  const lines = (text === "" ? [] : text.slice(0, -1).split("\n")).map(classify);
  const sections = new Set<string>();
  let keys = new Set<string>();
  let current: string | null = null;
  for (const [index, line] of lines.entries()) {
    let ok = line.kind !== "bad";
    if (line.kind === "header") {
      ok = !sections.has(line.name);
      sections.add(line.name);
      keys = new Set();
      current = line.name;
    } else if (line.kind === "setting") {
      ok = current !== null && !keys.has(line.name);
      keys.add(line.name);
    }
    if (!ok) {
      console.error(`${file}:${index + 1}: malformed line`);
      process.exit(2);
    }
  }
  return lines;
}

const render = (key: string, value: string) => (value === "" ? `${key} =` : `${key} = ${value}`);

const override = parse("override.ini");
const base = parse("base.ini");
const baseSections = new Set(base.filter((l) => l.kind === "header").map((l) => l.name));
const merged = [...base];
let updated = 0;
let added = 0;
let appended = 0;
let current = "";

for (const line of override) {
  if (line.kind === "header") {
    current = line.name;
    if (!merged.some((l) => l.kind === "header" && l.name === current)) {
      if (merged.length > 0) merged.push({ kind: "blank", name: "", value: "", text: "" });
      merged.push({ kind: "header", name: current, value: "", text: `[${current}]` });
      appended += 1;
    }
  } else if (line.kind === "setting") {
    const start = merged.findIndex((l) => l.kind === "header" && l.name === current);
    let end = merged.findIndex((l, i) => i > start && l.kind === "header");
    if (end < 0) end = merged.length;
    const found = merged.findIndex((l, i) => i > start && i < end && l.kind === "setting" && l.name === line.name);
    const entry: Line = { kind: "setting", name: line.name, value: line.value, text: render(line.name, line.value) };
    if (found >= 0) {
      if (merged[found].value !== line.value) {
        merged[found] = entry;
        updated += 1;
      }
    } else {
      let last = start;
      for (let i = start + 1; i < end; i++) if (merged[i].kind !== "blank") last = i;
      merged.splice(last + 1, 0, entry);
      if (baseSections.has(current)) added += 1;
    }
  }
}

const text = merged.map((l) => `${l.text}\n`).join("");
const temporary = `/work/.merged.ini.${process.pid}`;
writeFileSync(temporary, text);
renameSync(temporary, "/work/merged.ini");
console.log(`updated=${updated} added=${added} sections=${appended}`);
