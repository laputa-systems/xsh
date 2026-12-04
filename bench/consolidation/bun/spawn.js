for (let index = 0; index < 128; index++) {
  const child = Bun.spawnSync({
    cmd: ["/usr/bin/printf", "probe %s\n", String(index)],
    stdout: "inherit",
    stderr: "inherit",
  });
  if (child.exitCode !== 0) throw new Error(`printf exited ${child.exitCode}`);
}
