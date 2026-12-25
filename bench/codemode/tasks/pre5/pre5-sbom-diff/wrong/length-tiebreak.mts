import { Buffer } from "node:buffer";
import { readFileSync } from "node:fs";

type Package = { name: string; version: string };
type Change = { name: string; from: string; to: string };

function readInventory(path: string): Map<string, string> {
  const rows = JSON.parse(readFileSync(path, "utf8")) as [string, string][];
  const inventory = new Map<string, string>();
  for (const [name, version] of rows) {
    if (version.split(".").some(part => part === "" || /[^0-9]/.test(part))) {
      throw new Error("invalid version");
    }
    if (inventory.has(name)) throw new Error("duplicate name");
    inventory.set(name, version);
  }
  return inventory;
}

function compareVersion(a: string, b: string): number {
  const left = a.split(".").map(part => BigInt(part));
  const right = b.split(".").map(part => BigInt(part));
  const zero = BigInt(0);
  for (let i = 0; i < Math.max(left.length, right.length); i++) {
    const x = left[i] ?? zero;
    const y = right[i] ?? zero;
    if (x !== y) return x < y ? -1 : 1;
  }
  return left.length - right.length;
}

function main(args: string[]): number {
  if (args.length !== 0) {
    console.error("usage: sbom-diff");
    return 2;
  }

  let before: Map<string, string>;
  let after: Map<string, string>;
  try {
    before = readInventory("/work/before.json");
    after = readInventory("/work/after.json");
  } catch {
    console.error("invalid package inventory");
    return 4;
  }

  const added: Package[] = [];
  const removed: Package[] = [];
  const upgraded: Change[] = [];
  const downgraded: Change[] = [];
  const names = [...new Set([...before.keys(), ...after.keys()])];
  names.sort((a, b) => Buffer.compare(Buffer.from(a, "utf8"), Buffer.from(b, "utf8")));

  for (const name of names) {
    const oldVersion = before.get(name);
    const newVersion = after.get(name);
    if (oldVersion === undefined && newVersion !== undefined) {
      added.push({ name, version: newVersion });
    } else if (newVersion === undefined && oldVersion !== undefined) {
      removed.push({ name, version: oldVersion });
    } else if (oldVersion !== undefined && newVersion !== undefined) {
      const order = compareVersion(oldVersion, newVersion);
      const change = { name, from: oldVersion, to: newVersion };
      if (order < 0) upgraded.push(change);
      if (order > 0) downgraded.push(change);
    }
  }
  console.log(JSON.stringify({ added, removed, upgraded, downgraded }));
  return 0;
}

process.exitCode = main(process.argv.slice(2));
