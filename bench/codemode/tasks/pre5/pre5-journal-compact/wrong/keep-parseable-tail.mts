import fs from "node:fs";

const journal = "/work/journal.log";
const staged = "/work/.journal-compact.tmp";

function fail(status: number, message: string): never {
  console.error(message);
  process.exit(status);
}

function byBytes(a: string, b: string): number {
  return Buffer.compare(Buffer.from(a, "utf8"), Buffer.from(b, "utf8"));
}

function main(): void {
  if (process.argv.length !== 2) {
    fail(2, "usage: journal-compact (no arguments)");
  }

  const lines = fs.readFileSync(journal, "utf8").split("\n");
  const tail = lines.pop() ?? "";
  const [tailOp, tailKey, ...tailValue] = tail.split("\t");
  const keepTail = Boolean(tailKey) &&
    ((tailOp === "S" && tailValue.length > 0) ||
     (tailOp === "D" && tailValue.length === 0));
  if (keepTail) lines.push(tail);
  const droppedTail = tail !== "" && !keepTail;
  const live = new Map<string, string>();

  for (const [index, line] of lines.entries()) {
    const [op, key, ...valueParts] = line.split("\t");
    if (key && op === "S" && valueParts.length > 0) {
      live.set(key, valueParts.join("\t"));
    } else if (key && op === "D" && valueParts.length === 0) {
      live.delete(key);
    } else {
      fail(4, `corrupt journal record at line ${index + 1}`);
    }
  }

  const keys = [...live.keys()].sort(byBytes);
  const output = keys.map(key => `S\t${key}\t${live.get(key)!}\n`).join("");
  fs.writeFileSync(staged, output, { encoding: "utf8", flag: "wx" });
  fs.renameSync(staged, journal);
  console.log(JSON.stringify({ live: live.size, dropped_tail: droppedTail }));
}

main();
