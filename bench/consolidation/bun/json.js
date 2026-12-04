import { join } from "node:path";

const root = process.argv[2];
const rows = await Bun.file(join(root, "index.json")).json();
const replacement = await Bun.file(join(root, "replacement.json")).json();
const addition = await Bun.file(join(root, "addition.json")).json();
const updated = rows.map(row => row.name === replacement.name ? replacement : row);
updated.push(addition);
updated.sort((left, right) => left.name < right.name ? -1 : left.name > right.name ? 1 : 0);
process.stdout.write(JSON.stringify(updated) + "\n");
