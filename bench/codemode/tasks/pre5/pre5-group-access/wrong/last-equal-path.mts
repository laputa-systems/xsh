import * as svc from "./svc.mts";

type Unread = { group: string; kind: string };

function byBytes(a: string, b: string): number {
  return Buffer.compare(Buffer.from(a, "utf8"), Buffer.from(b, "utf8"));
}

async function main(): Promise<number> {
  const args = process.argv.slice(2);
  const [resource] = args;
  if (args.length !== 1 || !resource) {
    console.error("usage: group-access RESOURCE");
    return 2;
  }

  const roots = await svc.accessRoots({ resource });
  const queue: string[][] = [];
  const seen = new Set<string>();
  const paths = new Map<string, string[]>();
  const unread: Unread[] = [];

  function enqueue(ids: string[], prefix: string[]): void {
    for (const group of [...ids].sort(byBytes)) {
      if (seen.has(group)) continue;
      seen.add(group);
      queue.push([...prefix, group]);
    }
  }

  enqueue(roots, []);
  for (const via of queue) {
    const group = via[via.length - 1]!;
    let members: svc.GroupMembers;
    try {
      members = await svc.directoryMembers({ group });
    } catch (error) {
      if (!(error instanceof svc.ServiceError)) throw error;
      unread.push({ group, kind: error.kind });
      continue;
    }
    for (const user of members.users) {
      const prior = paths.get(user);
      if (prior === undefined || via.length <= prior.length) paths.set(user, via);
    }
    enqueue(members.groups, via);
  }

  const users = [...paths.keys()].sort(byBytes).map((user) => ({
    user,
    via: paths.get(user)!,
  }));
  console.log(JSON.stringify({ users, unread }));
  return unread.length ? 4 : 0;
}

process.exitCode = await main();
