# usage: t3.py <package>... : builds the tests once, keeps hard links of them, then runs each test
# program side by side from its own folder, so that later edits of the sources do not reach them.
import json,os,subprocess,sys,shutil,concurrent.futures as cf,time
S='/tmp/claude-0/s/641123488817/scratchpad'; W='/home/user/akanone93/wallet/backend'
pk=sys.argv[1:]; t=time.time()
args=['cargo','test','--offline','--no-run','--message-format=json']+[x for p in pk for x in('-p',p)]
E={**os.environ,'CARGO_TARGET_DIR':S+'/target-b'}
assert shutil.disk_usage(S).free>4e9,'disk'
r=subprocess.run(args,cwd=W,env=E,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True)
L=[json.loads(l) for l in r.stdout.splitlines() if l.startswith('{')]
if r.returncode:
    for m in L:
        if m.get('reason')=='compiler-message' and m['message']['level']=='error': print(m['message']['rendered'][:1500])
    print(r.stderr[-800:]); print('BUILD FAILED',int(time.time()-t)); sys.exit(1)
d=f'{S}/bins'; shutil.rmtree(d,ignore_errors=True); os.makedirs(d)
runs=[]
for m in L:
    if m.get('reason')=='compiler-artifact' and m.get('executable') and m['profile']['test']:
        n=m['manifest_path'].split('/')[-2]+'-'+m['target']['name']+'-'+m['target']['kind'][0]
        os.link(m['executable'],f'{d}/{n}'); runs.append((n,os.path.dirname(m['manifest_path'])))
print('built',len(runs),int(time.time()-t),'s',flush=True)
def one(x):
    n,c=x; a=time.time()
    with open(f'{S}/r-{n}.log','w') as f:
        k=subprocess.run([f'{d}/{n}','-q'],cwd=c,stdout=f,stderr=subprocess.STDOUT,env={**os.environ,'CARGO_MANIFEST_DIR':c})
    return n,k.returncode,int(time.time()-a)
bad=0
slow=[r for r in runs if r[0]=='service-faults-test']; runs=[r for r in runs if r not in slow]
with cf.ThreadPoolExecutor(4) as ex:
    for n,c,s in ex.map(one,runs):
        if c: bad+=1
        print('ok ' if c==0 else 'BAD',n,s,'s',flush=True)
for r in slow:
    n,c,x=one(r); bad+=bool(c); print('ok ' if c==0 else 'BAD',n,x,'s',flush=True)
print('DONE bad',bad,int(time.time()-t),'s')
