#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
"""mk.py <order> <worktree> <module> <migrations> <sections> <step>... : writes wallet/areas/orders/o-<order>.md from the plan; sections `auto` takes 2.x to 4. Extra lines come from stdin."""
import re,sys,glob
import pathlib
R=str(pathlib.Path(__file__).resolve().parents[2])+'/'; D=R+'docs/'
order,wt,mod,mig,sec,*steps=sys.argv[1:]
extra=sys.stdin.read().strip()
if sec=='auto': sec=','.join(re.findall(r'^### ((?:2|3|4)\.\d+)',open(D+f'modules/{mod}.md').read(),re.M))+',4'
text=''.join(open(f).read() for f in sorted(glob.glob(D+'waves/w*.md')))
reqs,ops,do=[],[],[]
for n,s in enumerate(steps,1):
    m=re.search(r'^### '+re.escape(s)+r' (.*?)\n(.*?)(?=^##)',text,re.S|re.M)
    b=m.group(2); r=re.search(r'\*\*Requirements:\*\* (.*?) —',b); o=re.search(r'\*\*Operations:\*\* (.*)',b)
    ids=[x.replace('…','..') for x in re.findall(r'`([^`]+)`',r.group(1))] if r else []
    reqs+=ids; ops+=re.findall(r'`([^`]+)`',o.group(1)) if o else []
    do.append(f"{n}. {m.group(1)} ({', '.join(ids)}).")
prefix=re.search(r'^\| `([A-Z]{3})-\d+`',open(D+f'modules/{mod}.md').read(),re.M).group(1)
own=[r for r in reqs if r.startswith(prefix)]
out=f"""@w /home/user/wt/{wt}
# ORDER: {mod}: {'; '.join(re.sub(r' [(].*','',d[3:]) for d in do)} ({', '.join(steps)}). Side A
Worktree /home/user/wt/{wt}, branch work/{wt}, workspace folder wallet/backend.
OWNS: wallet/proto/wallet/v1/{mod}*.proto, wallet/backend/modules/{mod}, wallet/backend/fakes/{mod}-fake, registers and samples of this module, migrations {mig}, wallet/docs/modules/{mod}.md (status, "Decisions taken here"), wallet/notes/{wt}.md.
DO all, one commit each:
"""+'\n'.join(do)+'\n'+extra+f"""
@pack modules/{mod}.md --sec {sec} --req {','.join(own)}"""+(f" --ops {','.join(ops)}" if ops else '')+'\n'
open(R+f'areas/orders/o-{order}.md','w').write(out); print(order,'rows',len(reqs),reqs)
