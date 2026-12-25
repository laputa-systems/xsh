import fs from "node:fs";

const root = "/work/tree";
type Entry = { path: string; mode: number; bytes: Buffer };
type Row = { path: string; source: string; status: "linked" | "failed" };

if (process.argv.length !== 2) {
  console.error("usage: hardlink-dedupe");
  process.exit(2);
}

function scan(prefix: string, files: Entry[]): void {
  for (const name of fs.readdirSync(root + "/" + prefix)) {
    const path = prefix + name;
    const full = root + "/" + path;
    const info = fs.lstatSync(full);
    if (info.isDirectory()) scan(path + "/", files);
    else if (info.isFile() && info.nlink === 1) {
      files.push({ path, mode: info.mode & 0o777, bytes: fs.readFileSync(full) });
    }
  }
}

let serial = 0;
function replace(source: string, dest: string): boolean {
  const parent = dest.slice(0, dest.lastIndexOf("/") + 1);
  let staged: string;
  for (;;) {
    staged = parent + ".dedupe-stage-" + serial++;
    try {
      fs.linkSync(source, staged);
      break;
    } catch (error) {
      if ((error as NodeJS.ErrnoException).code !== "EEXIST") return false;
    }
  }
  try {
    fs.renameSync(staged, dest);
    return true;
  } catch {
    fs.unlinkSync(staged);
    return false;
  }
}

const files: Entry[] = [];
scan("", files);
files.sort((a, b) => Buffer.compare(Buffer.from(a.path), Buffer.from(b.path)));

const groups: { source: Entry; copies: Entry[] }[] = [];
for (const file of files) {
  const group = groups.find(g => g.source.mode === file.mode && g.source.bytes.equals(file.bytes));
  if (group === undefined) groups.push({ source: file, copies: [] });
  else group.copies.push(file);
}

const results: Row[] = [];
let bytesSaved = 0;
let failed = false;
for (const { source, copies } of groups) {
  for (const file of copies) {
    const linked = replace(root + "/" + source.path, root + "/" + file.path);
    if (linked) bytesSaved += file.bytes.length;
    else failed = true;
    results.push({ path: file.path, source: source.path, status: linked ? "linked" : "failed" });
  }
}

console.log(JSON.stringify({ bytes_saved: bytesSaved, results }));
if (failed) {
  console.error("one or more replacements failed");
  process.exitCode = 4;
}
