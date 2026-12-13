import { readFileSync, renameSync, writeFileSync } from "node:fs";

type Test = { index: number; op: string; value: string; number: number | null };

const FORM = /^([^=!<>]*)(>=|<=|!=|>|<|=)(.*)$/s;
const DECIMAL = /^-?[0-9]+(\.[0-9]+)?$/;

function numberOf(text: string): number | null {
  return DECIMAL.test(text) ? Number(text) : null;
}

function parse(text: string): string[][] {
  const rows: string[][] = [];
  let row: string[] = [];
  let field = "";
  let quoted = false;
  for (let i = 0; i < text.length; i++) {
    const c = text[i];
    if (quoted) {
      if (c !== '"') field += c;
      else if (text[i + 1] === '"') {
        field += '"';
        i += 1;
      } else quoted = false;
    } else if (c === '"' && field === "") quoted = true;
    else if (c === ",") {
      row.push(field);
      field = "";
    } else if (c === "\n") {
      row.push(field);
      rows.push(row);
      row = [];
      field = "";
    } else field += c;
  }
  if (field !== "" || row.length > 0) {
    row.push(field);
    rows.push(row);
  }
  return rows;
}

function encode(field: string): string {
  return /[",\n]/.test(field) ? `"${field.replaceAll('"', '""')}"` : field;
}

function holds(test: Test, cell: string): boolean {
  if (test.op === "=") return cell === test.value;
  if (test.op === "!=") return cell !== test.value;
  const left = numberOf(cell);
  if (left === null || test.number === null) return false;
  if (test.op === ">=") return left >= test.number;
  if (test.op === "<=") return left <= test.number;
  return test.op === ">" ? left > test.number : left < test.number;
}

function usage(message: string): never {
  console.error(`usage: filter [COLUMN OP VALUE]...; ${message}`);
  process.exit(2);
}

const [header, ...records] = parse(readFileSync("/work/data.csv", "utf8"));
writeFileSync("/work/out.csv", header.map(encode).join(",") + "\n");
const tests: Test[] = [];
for (const argument of process.argv.slice(2)) {
  const parts = FORM.exec(argument);
  if (parts === null) usage(`cannot read ${argument}`);
  const [, column, op, value] = parts;
  const index = header.indexOf(column);
  if (index < 0) usage(`no column named ${column}`);
  const number = numberOf(value);
  if (op !== "=" && op !== "!=" && number === null) usage(`${argument} needs a number after ${op}`);
  tests.push({ index, op, value, number });
}

const kept = records.filter((row) => tests.every((test) => holds(test, row[test.index])));
const text = [header, ...kept].map((row) => row.map(encode).join(",") + "\n").join("");
const temporary = "/work/.out.csv.tmp";
writeFileSync(temporary, text);
renameSync(temporary, "/work/out.csv");
console.log(kept.length);
