# Independent of both resolvers: read each ORM site's table from the source text and compare.
import json,re,sys,collections,glob
mode,path,repo,schema=sys.argv[1:5]; C='/Users/danielrispler/work/appintel-e12-corpus/'+repo+'/'
names={}
for p in glob.glob(C+schema):
    for m in re.finditer(r'export const (\w+) = (?:\w+\.table|pgTable)\(\s*"([^"]+)"',open(p).read()): names.setdefault(m[1],set()).add(m[2])
def chain_from(s):
    """first argument name of the `.from(` on the outer method chain starting at the call's `(`"""
    i=0
    while True:
        m=re.match(r'\s*(?:/\*.*?\*/|//[^\n]*\n|\s)*(?:\.(\w+)\s*(?:<[^()]*>)?\s*)?\(',s[i:],re.S)
        if not m: return None
        j=i+m.end(); 
        if m[1]=='from': return re.match(r'\s*(\w+)',s[j:])[1]
        d=1;q=None
        while d:
            c=s[j]
            if q:
                if c=='\\': j+=1
                elif c==q: q=None
            elif c in '"\'`': q=c
            elif c in '([{': d+=1
            elif c in ')]}': d-=1
            j+=1
        i=j
c=collections.Counter()
for l in open(path):
    f=json.loads(l)
    if f['class']!='orm_site': continue
    model=(f.get('changed') or {}).get('model') if mode=='fills' else f['key']['model']
    if not model or model=='unresolved': continue
    u=f['unit'];t=open(C+u['path'],'rb').read(); callee=t[u['start_byte']:u['end_byte']].decode(); rest=t[u['end_byte']:].decode()
    m=re.search(r'query\s*\.\s*(\w+)\s*\.\s*\w+$',callee)
    if m: n=m[1]
    elif re.search(r'\.\s*(insert|update|delete)$',callee): n=re.match(r'\(\s*(\w+)',rest)[1]
    elif re.search(r'\.\s*select\w*$',callee): n=chain_from(rest)
    else: n=None
    want=names.get(n)
    k='uncheckable' if want is None else 'agree' if want=={model} else 'DISAGREE'
    c[k]+=1
    if k!='agree' and c[k]<6: print(' ',k,u['path'],u['sl'],n,want,model)
print(repo,mode,dict(c))
