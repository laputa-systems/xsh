import { appendFileSync, readFileSync } from "node:fs";

const passwdPath = "/work/passwd";
const groupPath = "/work/group";
const nameForm = /^[a-z][a-z0-9_-]*$/;
type Account = { name: string; uid: number; gid: number };

function records(text: string): Map<string, number> {
  const ids = new Map<string, number>();
  for (const line of text.split("\n")) {
    if (line === "" || line.startsWith("#")) continue;
    const [name, , id] = line.split(":");
    ids.set(name, Number(id));
  }
  return ids;
}

function append(path: string, original: string, lines: string[]): void {
  if (lines.length === 0) return;
  const separator = original !== "" && !original.endsWith("\n") ? "\n" : "";
  appendFileSync(path, separator + lines.join("\n") + "\n", "utf8");
}

function fail(status: number, message: string): void {
  console.error(message);
  process.exitCode = status;
}

function main(): void {
  if (process.argv.length !== 2) return fail(2, "usage: no arguments");
  const wanted = readFileSync("/work/wanted.txt", "utf8")
    .split("\n").map(line => line.trim()).filter(Boolean);
  if (wanted.some(name => !nameForm.test(name))) return fail(2, "invalid requested name");

  const passwd = readFileSync(passwdPath, "utf8");
  const group = readFileSync(groupPath, "utf8");
  const users = records(passwd);
  const groups = records(group);
  const used = new Set([...users.values(), ...groups.values()]);
  const result: Account[] = [];
  const passwdLines: string[] = [];
  const groupLines: string[] = [];

  for (const name of [...new Set(wanted)].sort()) {
    if (users.has(name)) continue;
    if (groups.has(name)) return fail(4, `group already exists: ${name}`);
    let id = 4100;
    while (id <= 4104 && used.has(id)) id++;
    if (id > 4104) return fail(4, "no free service ID");

    used.add(id);
    result.push({ name, uid: id, gid: id });
    passwdLines.push(`${name}:x:${id}:${id}::/nonexistent:/usr/sbin/nologin`);
    groupLines.push(`${name}:x:${id}:`);
  }

  append(passwdPath, passwd, passwdLines);
  append(groupPath, group, groupLines);
  console.log(JSON.stringify(result));
}

main();
