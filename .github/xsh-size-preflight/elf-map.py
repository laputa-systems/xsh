import argparse, collections, hashlib, json, pathlib, re, subprocess

def command(*args):
    return subprocess.check_output([str(x) for x in args], text=True, errors='replace')

def sections(path):
    rows={}
    for line in command('readelf','-W','-S',path).splitlines():
        if (m:=re.match(r'\s*\[\s*\d+\]\s+(\S+)\s+(\S+)\s+([0-9A-Fa-f]+)\s+([0-9A-Fa-f]+)\s+([0-9A-Fa-f]+)\s+[0-9A-Fa-f]+\s*([A-Z]*)',line)):
            name,kind,addr,off,size,flags=m.groups()
            if not name.startswith('.'): continue
            rows[name]={'address':int(addr,16),'offset':int(off,16),'size':int(size,16),'kind':kind,'flags':flags}
    return rows

def sha(path):
    h=hashlib.sha256()
    with path.open('rb') as f:
        for b in iter(lambda:f.read(1024*1024),b''): h.update(b)
    return h.hexdigest()

def elf(path):
    sec=sections(path)
    names=list(sec)
    summary={
      'sha256':sha(path),'file_bytes':path.stat().st_size,
      'text':sec['.text']['size'],
      'executable_total':sum(v['size'] for v in sec.values() if 'X' in v['flags']),
      'rodata_total':sum(v['size'] for k,v in sec.items() if k.startswith('.rodata')),
      'unwind_total':sum(v['size'] for k,v in sec.items() if k.startswith(('.eh_frame','.gcc_except_table'))),
      'dwarf_total':sum(v['size'] for k,v in sec.items() if k.startswith(('.debug','.zdebug'))),
      'symbols_total':sum(v['size'] for k,v in sec.items() if k in ['.symtab','.strtab']),
      'has_pt_interp':re.search(r'^\s*INTERP\s',command('readelf','-W','-l',path),re.M) is not None,
      'needed':re.findall(r'NEEDED.*?\[(.+?)\]',command('readelf','-W','-d',path)),
      'build_id':re.findall(r'Build ID: ([0-9a-f]+)',command('readelf','-W','-n',path)),
      'text_sha256':None,
      'sections':sec
    }
    with path.open('rb') as f:
        f.seek(sec['.text']['offset'])
        summary['text_sha256']=hashlib.sha256(f.read(sec['.text']['size'])).hexdigest()
    return summary

def group(name):
    stripped=name.lstrip('<')
    names=['xsh','xsht','xsh_registry','xsh_allocator','xsh_syntax','xsh_codec','xsh_exec',
           'core','alloc','std','graviola','rustls','rustls_graviola','deser','deser_json','deser_yaml',
           'deser_msgpack','deser_toml','regex','regex_automata','regex_syntax','aho_corasick','rusqlite',
           'libsqlite3_sys','h12tiny','serde','zstd','libz_sys','rustix','smolith']
    first=re.match(r'([a-zA-Z][a-zA-Z0-9_]*)::',stripped)
    if first:
        return first[1] if first[1] in names else 'other Rust:'+first[1]
    if name.startswith(('sqlite3','fts5','sqlite_','sqlcipher')):
        return 'SQLite C names'
    return 'unattributed leading owner'

def owners(path, sec):
    intervals=collections.defaultdict(set)
    start=sec['address']; finish=start+sec['size']
    for line in command('nm','-S','--defined-only','-C',path).splitlines():
        if not (m:=re.match(r'^([0-9a-fA-F]+)\s+([0-9a-fA-F]+)\s+[tTwW]\s+(.+)',line)): continue
        addr,size=(int(m[i],16) for i in (1,2))
        if size and start<=addr and addr+size<=finish:
            intervals[addr,addr+size].add(m[3])
    totals=collections.Counter()
    ambiguous=collections.Counter()
    cursor=start
    top=[]
    for (lo,hi),names in sorted(intervals.items(),key=lambda v:(v[0][0],-v[0][1])):
        if hi<=cursor: continue
        count=hi-max(lo,cursor)
        gs={group(n) for n in names}
        g=next(iter(gs)) if len(gs)==1 else 'mixed aliases'
        totals[g]+=count
        if len(gs)>1:
            ambiguous["/".join(sorted(gs))]+=count
        cursor=hi
        top.append((count,g,sorted(names)[0]))
    totals['no sized text symbol']=sec['size']-sum(totals.values())
    return {'owner_bytes':totals.most_common(),'largest':sorted(top,reverse=True)[:35],
            'mixed_alias_bytes':ambiguous.most_common()}

p=argparse.ArgumentParser()
p.add_argument('--symbols',action='store_true')
p.add_argument('elf',type=pathlib.Path,nargs='+')
args=p.parse_args()
d={}
for f in args.elf:
    s=elf(f)
    if args.symbols: s['code_owners']=owners(f,s['sections']['.text'])
    d[str(f)]=s
print(json.dumps(d,indent=2))
