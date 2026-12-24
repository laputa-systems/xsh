import fs from "node:fs";

function safePath(text: string): boolean {
  if (text === "") return false;
  return text.split("/").every((part) => part !== "" && part !== "." && part !== "..");
}

function isDir(path: string): boolean {
  try {
    return fs.lstatSync(path).isDirectory();
  } catch {
    return false;
  }
}

function isFile(path: string): boolean {
  try {
    return fs.lstatSync(path).isFile();
  } catch {
    return false;
  }
}

function exists(path: string): boolean {
  try {
    fs.lstatSync(path);
    return true;
  } catch {
    return false;
  }
}

function parentsOk(path: string): boolean {
  const parts = path.split("/");
  let prefix = "";
  for (let index = 0; index < parts.length - 1; index++) {
    prefix = prefix === "" ? parts[index] : `${prefix}/${parts[index]}`;
    if (!isDir(`/work/dest/${prefix}`)) return false;
  }
  return true;
}

let failed = false;
for (const raw of fs.readFileSync("/work/manifest.txt", "utf8").split("\n")) {
  if (raw === "" || raw.startsWith("#")) continue;
  const parts = raw.split(" ");
  const kind = parts[0];
  const rel = parts[1];
  const target = `/work/dest/${rel}`;
  if (!safePath(rel)) {
    console.log(`refused ${rel} bad-path`);
    failed = true;
  } else if (exists(target)) {
    console.log(`refused ${rel} exists`);
    failed = true;
  } else if (!parentsOk(rel)) {
    console.log(`refused ${rel} parent`);
    failed = true;
  } else if (kind === "dir") {
    fs.mkdirSync(target);
    fs.chmodSync(target, Number.parseInt(parts[2], 8));
    console.log(`installed dir ${rel}`);
  } else if (kind === "file") {
    const source = parts[2];
    const src = `/work/src/${source}`;
    if (!safePath(source) || !isFile(src)) {
      console.log(`refused ${rel} source`);
      failed = true;
    } else {
      const data = fs.readFileSync(src);
      fs.writeFileSync(target, data);
      fs.chmodSync(target, Number.parseInt(parts[3], 8));
      console.log(`installed file ${rel}`);
    }
  } else if (kind === "link") {
    fs.symlinkSync(parts[2], target);
    console.log(`installed link ${rel}`);
  }
  if (failed) process.exit(4);
}
process.exitCode = failed ? 4 : 0;
