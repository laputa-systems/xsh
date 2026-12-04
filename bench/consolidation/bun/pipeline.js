import { join } from "node:path";

const source = await Bun.file(join(process.argv[2], "capability.h")).text();
const pattern = /^#define[ \t]+(CAP_[A-Z0-9_]+)[ \t]+([0-9]+)[ \t]*$/;
const output = [];
for (const line of source.split("\n")) {
  const match = pattern.exec(line);
  if (match) output.push(`{"${match[1].toLowerCase()}",${match[2]}},\n`);
}
process.stdout.write(output.join(""));
