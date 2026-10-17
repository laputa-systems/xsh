import collections
import csv
import pathlib
import subprocess
import sys
sys.dont_write_bytecode = True
lane = pathlib.Path('/home/josh/d/laputa-systems/xsh/.work/wt/typing-corpus-b235')
tools = lane / 'dev/consolidation/typing-corpus'
sys.path.insert(0, str(tools))
from cohort import inventory
plan = lane / '.work/tmp/corpus/combined-b045-plan'
original = lane / '.work/tmp/corpus/original'
rows = list(csv.reader((tools / 'retained.tsv').open(), delimiter='\t'))
def retained(path):
    return {int(row[0]) for row in csv.reader(path.open(), delimiter='\t') if row[0].isdigit()}
base = retained(tools / 'retained.tsv')
generic = retained(lane / '.work/tmp/corpus/planned-generic-body/retained.tsv')
sets = retained(lane / '.work/tmp/corpus/mutable-set-plan/retained.tsv')
collection = retained(lane / '.work/tmp/corpus/collection-1023-plan/retained.tsv')
assert generic <= base and sets <= base and collection <= sets
add_generic, add_set, add_collection = base-generic, base-sets, sets-collection
assert (len(add_generic), len(add_set), len(add_collection)) == (14,109,37)
assert not (add_generic & add_set or add_generic & add_collection or add_set & add_collection)
remaining = generic & sets & collection
sites = list(inventory(lane, original))
assert len(sites) == 9194
maps = set()
effects = set()
for index, domain, relative, row, category, reason in sites:
    if not category.startswith('eligible-'):
        continue
    if row[3] == 'effect-list':
        effects.add(index)
    source = (original/domain/relative).read_bytes()
    a,b=map(int,row[5].split('..'))
    c,d=map(int,row[6].split('..'))
    if category=='eligible-local' and row[10].startswith('var ') and source[a:b].startswith(b'Map[') and source[c:d].rstrip().endswith(b'= {}'):
        maps.add(index)
assert len(maps)==149 and maps <= remaining
assert len(effects)==202 and effects <= remaining
removed = [s for s in sites if s[4].startswith('eligible-') and s[0] not in remaining]
counts = collections.Counter(s[4] for s in removed)
assert counts == {'eligible-local':498, 'eligible-internal':539}, counts
with (plan/'retained.tsv').open('w') as stream:
    csv.writer(stream,delimiter='\t',lineterminator='\n').writerows(row for row in rows if not row[0].isdigit() or int(row[0]) in remaining)
for label, ids in [('generic14',add_generic),('set109',add_set),('collection37',add_collection)]:
    print(label,','.join(map(str,sorted(ids))),sep='\t')
print('generic overlap with1023',len(add_generic & (base-collection)))
print('planned removals',len(removed),dict(counts))
print('protected',len(maps),'Map annotations;',len(effects),'private effects')
subprocess.run([sys.executable,str(tools/'cohort.py'),str(original),'--reduced',str(plan/'candidate'),'--retain',str(plan/'retained.tsv')],check=True)
subprocess.run([sys.executable,str(tools/'validate.py'),str(original),str(plan/'candidate'),'--retain',str(plan/'retained.tsv')],check=True)
subprocess.run([sys.executable,str(tools/'view_digest.py'),str(original),str(plan/'candidate')],check=True)
