import json, os, pathlib, resource, statistics, subprocess
here = pathlib.Path.cwd()
common = '''type Row = {id: Int, kind: Int, label: Str, value: Int}
pure twice(n: Int) -> Int { n * 2 }
let limit = env.int("XSH_COLLECTION_ROWS", 2000)?
let halfway = limit / 2
let outer_env = env.get_or("XSH_COLLECTION_SCOPE", "absent")?
let outer_cwd = fs.cwd()?
var rows: List[Row] = []
var snapshot: List[Row] = []
var i = 0
'''
body = '''while i < limit {
  let kind = i % 2
  let label = LABEL
  let row = {id: i, kind: kind, label: label, value: twice(i) + kind}
  match kind {
    0 => { rows = rows.push(row) }
    else => { rows += [row] }
  }
  i += 1
  if i == halfway { snapshot = rows }
}
'''
end = '''assert env.get_or("XSH_COLLECTION_SCOPE", "absent")? == outer_env
assert fs.cwd()? == outer_cwd
assert rows.len() == limit
assert snapshot.len() == halfway
var digest = 0
for j in range(limit) {
  let row = rows[j]
  assert row.id == j
  assert row.kind == j % 2
  assert row.label == f"row {j}"
  assert row.value == j * 2 + row.kind
  if j < halfway { assert snapshot[j] == row }
  digest += row.value + row.id + row.kind + row.label.byte_len()
}
print f"{rows.len()} {snapshot.len()} {digest}"
'''
scope = {
  'plain': ('',''),
  'env': ('env ({XSH_COLLECTION_SCOPE: "inner"}) {\n  assert env.get_or("XSH_COLLECTION_SCOPE", "absent")? == "inner"\n','\n}\n'),
  'cd': ('cd (p"tests") {\n  assert fs.cwd()? != outer_cwd\n','\n}\n'),
  'within': ('within 1h {\n','\n}\n'),
}
def cpu():
  a = resource.getrusage(resource.RUSAGE_CHILDREN)
  return a.ru_utime + a.ru_stime
for name, trim in [('plain',False),('plain',True),('env',False),('env',True),('cd',True),('within',True)]:
  path=here / f'{name}-{trim}.xsh'
  op,cl=scope[name]
  label='f"  row {i}  ".trim()' if trim else 'f"row {i}"'
  path.write_text(common+op+body.replace('LABEL',label)+cl+end)
  sizes=(128,) if os.environ.get('SYNTAX_ONLY') else (2000,4000,8000)
  for n in sizes:
    env=dict(os.environ,XSH_COLLECTION_ROWS=str(n),XSH_PREPARED_CACHE='off')
    expected=f'{n} {n//2} {sum(i*3+2*(i%2)+len(f"row {i}") for i in range(n))}\n'
    times=[]
    for _ in range(3 if os.environ.get('SYNTAX_ONLY') else 5):
      start=cpu()
      a=subprocess.run([here/'xsh',path],capture_output=True,text=True,env=env,timeout=30)
      times.append(1000*(cpu()-start))
      assert (a.returncode,a.stdout,a.stderr)==(0,expected,''),a
    a=subprocess.run([here/'xsht','runtime-stats','--json','stats.json',path],capture_output=True,text=True,env=env,timeout=30)
    assert (a.returncode,a.stdout,a.stderr)==(0,expected,''),a
    stat=json.loads((here/'stats.json').read_text())
    print(name, 'view' if trim else 'owned', n, round(statistics.median(times),3), stat['execution']['alloc_bytes'], expected.strip(),flush=True)

if os.environ.get('OWNED_SYNTAX_ONLY'):
  prefix = common[:common.index('var rows:')]
  locals = common[len(prefix):]
  transform = body.replace('LABEL','f"  row {i}  ".trim()')
  outtype = 'type Inventory = {rows: List[Row], snapshot: List[Row]}\n'
  ordinary = locals + transform + '{rows: rows, snapshot: snapshot}\n'
  variants={
   'owned-proc': prefix + outtype + 'proc build(limit: Int) [] -> Inventory {\nlet halfway = limit / 2\n'+ordinary+'}\nlet result = build(limit)\nlet rows = result.rows\nlet snapshot = result.snapshot\n',
   'owned-callback': prefix + 'let inventory = [limit] |> map { |count|\nlet limit = count\nlet halfway = limit / 2\n'+ordinary+'}\nlet rows = inventory[0].rows\nlet snapshot = inventory[0].snapshot\n',
   'owned-stream': prefix + 'stream build(limit: Int) [] -> Stream[List[Row]] {\nlet halfway = limit / 2\n'+locals+transform.replace('snapshot = rows','snapshot = rows; yield snapshot')+'yield rows\n}\nlet inventory = build(limit).collect()?\nassert inventory.len() == 2\nlet snapshot = inventory[0]\nlet rows = inventory[1]\n'
  }
  for name,src in variants.items():
   path=here/(name+'.xsh')
   path.write_text(src+end)
   env=dict(os.environ,XSH_COLLECTION_ROWS='128',XSH_PREPARED_CACHE='off')
   a=subprocess.run([here/'xsh',path],capture_output=True,text=True,env=env,timeout=30)
   print(name, a.returncode, a.stdout.strip(),a.stderr,flush=True)
