import * as fs from "node:fs";

type Status = "inserted" | "refreshed" | "unchanged" | "missing" | "malformed";

function firstLine(text: string): [string, string] {
  const lf = text.indexOf("\n");
  return lf < 0 ? [text, ""] : [text.slice(0, lf), text.slice(lf + 1)];
}

function stamp(name: string): Status {
  const path = `/work/${name}`;
  if (!fs.existsSync(path)) return "missing";
  const source = fs.readFileSync(path, "utf8");
  const prefix = name.endsWith(".sh") ? "#" : name.endsWith(".js") ? "//" : "--";
  const marker = `${prefix} SPDX-License-Identifier:`;
  let head = "";
  let body = source;
  if (source.startsWith("#!")) {
    const [line, rest] = firstLine(source);
    head = line + "\n";
    body = rest;
  }

  const [line, rest] = firstLine(body);
  const old = line.startsWith(marker);
  if (old) {
    const value = line.slice(marker.length);
    if (value.length <= 1 || value[0] !== " " || /[^A-Za-z0-9.-]/.test(value.slice(1))) {
      return "malformed";
    }
  }
  const updated = head + marker + " MIT\n" + (old ? rest : body);
  if (updated === source) return "unchanged";
  fs.writeFileSync(path, updated, "utf8");
  fs.chmodSync(path, 0o644);
  return old ? "refreshed" : "inserted";
}

function main(): number {
  if (process.argv.length !== 2) {
    console.error("usage: header-stamp");
    return 2;
  }

  const names = fs.readFileSync("/work/files.txt", "utf8").split("\n").filter(Boolean);
  names.sort((a, b) => Buffer.compare(Buffer.from(a), Buffer.from(b)));
  const results: { file: string; status: Status }[] = [];
  let code = 0;
  for (const name of names) {
    const status = stamp(name);
    results.push({ file: name, status });
    if (status === "missing" || status === "malformed") {
      console.error(`${name}: ${status}`);
      code = 4;
      break;
    }
  }
  console.log(JSON.stringify(results));
  return code;
}

process.exitCode = main();
