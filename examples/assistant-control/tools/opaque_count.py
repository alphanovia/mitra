# Makes each model body of examples/assistant opaque in turn and reruns mitra check.
# Usage: cargo build --release --bin mitra; python3 opaque_count.py WORKDIR [Part::fn ...]
import re,sys,glob,json,subprocess,shutil,os
ROOT=os.path.abspath(os.path.join(os.path.dirname(__file__),'../../assistant'))
MITRA=os.path.abspath(os.path.join(os.path.dirname(__file__),'../../../target/release/mitra'))
W=sys.argv[1]
def blank(src):
    # replace // comments and string contents? keep strings; only comments, same length
    out=[];i=0;n=len(src);instr=False
    while i<n:
        c=src[i]
        if instr:
            out.append(c)
            if c=='\\': out.append(src[i+1]); i+=2; continue
            if c=='"': instr=False
            i+=1; continue
        if c=='"': instr=True; out.append(c); i+=1; continue
        if src.startswith('//',i):
            j=src.find('\n',i); j=n if j<0 else j
            out.append(' '*(j-i)); i=j; continue
        out.append(c); i+=1
    return ''.join(out)
def block(s,k):
    d=0
    for x in range(k,len(s)):
        if s[x]=='{': d+=1
        elif s[x]=='}':
            d-=1
            if d==0: return x+1
fns=[]
for f in sorted(glob.glob(ROOT+'/src/**/*.mitra',recursive=True)):
    src=open(f).read(); s=blank(src)
    for m in re.finditer(r'\bfn\s+(\w+)\s*\(',s):
        i=m.end(); d=1
        while d: d+=(s[i]=='(')-(s[i]==')'); i+=1
        j=i
        while s[j] not in ';{': j+=1
        if s[j]==';' or s[i:j].strip().endswith('where'): continue
        e=block(s,j)
        pm=list(re.finditer(r'\b(?:subject|environment)\s+(?:record\s+|enum\s+)?(\w+)',s[:m.start()]))
        fns.append((f,m.group(1),pm[-1].group(1) if pm else '?',j,e))
def run(d):
    p=subprocess.run([MITRA,'check','src/system.mitra'],cwd=d,capture_output=True,text=True,timeout=900)
    return p.returncode,p.stdout+p.stderr
def summary(out):
    m=re.search(r'agree: (\d+) comparisons, (\d+) hold, (\d+) findings',out)
    heads=sorted(set(l for l in out.splitlines() if re.match(r'(finding|error|warning)\[',l)))
    return (m.groups() if m else None), heads
base=summary(run(ROOT)[1])
res={'base':base,'fns':[]}
only=sys.argv[2:] 
for (f,name,part,j,e) in fns:
    if only and f'{part}::{name}' not in only: continue
    if os.path.exists(W): shutil.rmtree(W)
    shutil.copytree(ROOT,W,ignore=shutil.ignore_patterns('target'))
    rel=os.path.relpath(f,ROOT); src=open(f).read()
    rest=src[e:]
    if re.match(r'\s*where\s*\{',rest): new=src[:j].rstrip()+' '+rest.lstrip()
    else: new=src[:j].rstrip()+';'+rest
    open(os.path.join(W,rel),'w').write(new)
    rc,out=run(W)
    sm=summary(out)
    added=[h for h in sm[1] if h not in base[1]]; gone=[h for h in base[1] if h not in sm[1]]
    r=dict(fn=f'{part}::{name}',file=rel,counts=sm[0],added=added,gone=gone,rc=rc,tail=out[-600:] if sm[0] is None else '')
    res['fns'].append(r); print(r['fn'],sm[0],len(added),len(gone),flush=True)
    json.dump(res,open(sys.argv[0]+'.json','w'),indent=1)
