"""Compare two evaluation exports: facet values, per-item values, questions, entity sets."""
import json,re,sys,collections
W,a,b=sys.argv[1:4]
norm=lambda s: re.sub(r'run-[\w-]+','',s)
def flat(d):
    out={}
    def walk(path,n):
        out[path]=(n.get('value'),(n.get('coverage') or {}).get('statement',''))
        for c in n.get('children') or []: walk(path+' / '+c['label'],c)
    for r in d['evaluation']['requirements']:
        walk(r['requirement']+' applicability',r['applicability'])
        for f,n in r['facets'].items(): walk(r['requirement']+' '+f,n)
    return out
for r in 'codu seanotes skateshop ecom chadnext'.split():
    try: x,y=(json.load(open(f'{W}/exp-{v}/{r}.json')) for v in(a,b))
    except FileNotFoundError: print(r,'missing'); continue
    fx,fy=flat(x),flat(y)
    ch=[(k,fx.get(k,('-',''))[0],fy.get(k,('-',''))[0]) for k in sorted({*fx,*fy}) if fx.get(k,('-',))[0]!=fy.get(k,('-',))[0]]
    st=[k for k in fx if k in fy and fx[k][0]==fy[k][0] and fx[k][1]!=fy[k][1]]
    q=lambda d:{(i['claim_type'],i['subject']) for i in d['evaluation']['questions']}
    ct=lambda d:collections.Counter((c.get('predicate') or c.get('type') or c.get('claim',{}).get('type') if not isinstance(c.get('type'),dict) else '?') for c in d['run']['claims'])
    cx,cy=ct(x),ct(y)
    print(f"## {r}: value changes {len(ch)}, statement-only changes {len(st)}, questions {len(q(x))}->{len(q(y))} (+{len(q(y)-q(x))} -{len(q(x)-q(y))}), claims {sum(cx.values())}->{sum(cy.values())}", {k:(cx[k],cy[k]) for k in {*cx,*cy} if cx[k]!=cy[k]})
    for c in ch[:22]: print('   ',*c,sep=' | ')
    for k in st[:6]:
        p,s=fx[k][1],fy[k][1]; i=next((i for i,(m,n) in enumerate(zip(p,s)) if m!=n),0)
        print('    ~',k,'\n       -',p[max(0,i-60):i+160].replace('\n',' '),'\n       +',s[max(0,i-60):i+160].replace('\n',' '))
