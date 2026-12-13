import { readdirSync, lstatSync, readFileSync, writeFileSync, renameSync } from "node:fs";

type Source = { addr: string; file: string };

const fragments = readdirSync("/work/hosts.d")
  .filter((name) => name.endsWith(".hosts") && lstatSync("/work/hosts.d/" + name).isFile())
  .sort((a, b) => Buffer.compare(Buffer.from(a), Buffer.from(b)));

const first = new Map<string, Source>();
const conflicts = new Map<string, { first: Source; second: Source }>();
const addresses: string[] = [];
const listed = new Map<string, string[]>();
const malformed: string[] = [];

for (const fragment of fragments) {
  const lines = readFileSync("/work/hosts.d/" + fragment, "utf8").split("\n");
  lines.forEach((line, index) => {
    const fields = line.split("#")[0].split(/[ \t\r]+/).filter((field) => field !== "");
    if (fields.length === 0) return;
    if (fields.length === 1) {
      malformed.push("malformed " + fragment + " " + (index + 1));
      return;
    }
    const addr = fields[0];
    for (const word of fields.slice(1)) {
      const name = word.replace(/[A-Z]/g, (c) => c.toLowerCase());
      const seen = first.get(name);
      if (seen === undefined) {
        first.set(name, { addr, file: fragment });
        if (!listed.has(addr)) {
          addresses.push(addr);
          listed.set(addr, []);
        }
        listed.get(addr)!.push(name);
      } else if (seen.addr !== addr && !conflicts.has(name)) {
        conflicts.set(name, { first: seen, second: { addr, file: fragment } });
      }
    }
  });
}

const problems = [
  ...malformed,
  ...[...conflicts.keys()]
    .sort((a, b) => Buffer.compare(Buffer.from(a), Buffer.from(b)))
    .map((name) => {
      const c = conflicts.get(name)!;
      return "conflict " + name + " " + c.first.addr + " " + c.first.file + " " + c.second.addr + " " + c.second.file;
    }),
];
if (problems.length > 0) {
  console.error(problems.join("\n"));
  process.exit(4);
}

const merged = addresses.map((addr) => addr + " " + listed.get(addr)!.join(" ") + "\n").join("");
writeFileSync("/work/.hosts.new", merged);
renameSync("/work/.hosts.new", "/work/hosts");
console.log(first.size);
