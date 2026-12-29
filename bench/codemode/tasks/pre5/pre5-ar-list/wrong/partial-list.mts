import { readFileSync } from "node:fs";

type Member = { name: string; size: number };

function* readMembers(data: Buffer): Generator<Member> {
  if (data.toString("latin1", 0, 8) !== "!<arch>\n") {
    throw new Error("bad archive signature");
  }

  let start = 8;
  while (start < data.length) {
    const payload = start + 60;
    if (payload > data.length) throw new Error("incomplete header");
    if (data[payload - 2] !== 0x60 || data[payload - 1] !== 0x0a) {
      throw new Error("bad header trailer");
    }

    const digits = data.toString("latin1", start + 48, start + 58).replace(/ +$/, "");
    if (digits === "" || /[^0-9]/.test(digits)) throw new Error("bad size field");
    const size = Number.parseInt(digits, 10);
    const name = data.toString("latin1", start, start + 16)
      .replace(/ +$/, "")
      .replace(/\/$/, "");

    const end = payload + size;
    if (end > data.length) throw new Error("incomplete payload");
    const padding = size % 2;
    if (padding !== 0 && data[end] !== 0x0a) throw new Error("bad padding");
    start = end + padding;
    yield { name, size };
  }
}

function main(): number {
  if (process.argv.length !== 2) {
    console.error("usage: ar-list (no arguments)");
    return 2;
  }

  const members: Member[] = [];
  try {
    for (const member of readMembers(readFileSync("/work/input.a"))) {
      members.push(member);
    }
    console.log(JSON.stringify(members));
    return 0;
  } catch {
    if (members.length > 0) console.log(JSON.stringify(members));
    console.error("invalid archive");
    return 2;
  }
}

process.exitCode = main();
