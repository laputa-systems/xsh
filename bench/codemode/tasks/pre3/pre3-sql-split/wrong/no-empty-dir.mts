import { mkdirSync, readFileSync, renameSync, writeFileSync } from "node:fs";

const dump = readFileSync("/work/dump.sql", "utf8");
const statements: string[] = [];
let begin = -1;
let inString = false;
for (let i = 0; i < dump.length; i++) {
  const ch = dump[i];
  if (begin < 0 && !/\s/.test(ch)) begin = i;
  if (ch === "'") inString = !inString;
  else if (ch === ";" && !inString) {
    statements.push(dump.slice(begin, i + 1));
    begin = -1;
  }
}
if (inString || begin >= 0) {
  console.error(inString ? "dump.sql: the dump ends inside a string" : "dump.sql: text after the last semicolon");
  process.exit(2);
}

function tableOf(statement: string): string | null {
  const created = /^create\s+table\s+(?:if\s+not\s+exists\s+)?([A-Za-z0-9_]+)/i.exec(statement);
  if (created) return created[1];
  const inserted = /^insert\s+into\s+([A-Za-z0-9_]+)/i.exec(statement);
  return inserted ? inserted[1] : null;
}

const tables = new Map<string, string[]>();
let skipped = 0;
let kept = 0;
for (const statement of statements) {
  const name = tableOf(statement);
  if (name === null) {
    skipped += 1;
    continue;
  }
  tables.set(name, [...(tables.get(name) ?? []), statement]);
  kept += 1;
}

if (tables.size > 0) mkdirSync("/work/tables", { recursive: true });
for (const [name, list] of tables) {
  const temporary = `/work/tables/.${name}.sql.${process.pid}.tmp`;
  writeFileSync(temporary, list.map((statement) => `${statement}\n`).join(""));
  renameSync(temporary, `/work/tables/${name}.sql`);
}
console.log(`tables=${tables.size} statements=${kept} skipped=${skipped}`);
