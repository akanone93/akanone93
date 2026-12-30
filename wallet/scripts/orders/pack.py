#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
"""pack.py <doc.md> --sec 2,4.1 --req LED-030..037,LED-050 [--ops ledger.PlaceHold,...]: prints only what a step needs."""
import re,sys,pathlib,argparse
a=argparse.ArgumentParser(); a.add_argument('doc'); a.add_argument('--sec',default=''); a.add_argument('--req',default=''); a.add_argument('--ops',default='')
o=a.parse_args(); base=pathlib.Path(__file__).resolve().parents[2]/'docs'; t=(base/o.doc).read_text().split('\n')
out=[]
def section(n):
    lvl=None; keep=[]
    for l in t:
        m=re.match(r'^(#+) ([\d.]+?)\.? ',l)
        if m and m.group(2)==n: lvl=len(m.group(1)); keep=[l]; continue
        if lvl and re.match(r'^#+ ',l) and len(l.split(' ')[0])<=lvl: break
        if lvl: keep.append(l)
    return keep
for s in filter(None,o.sec.split(',')): out+=section(s)
ids=set()
for r in filter(None,o.req.split(',')):
    m=re.match(r'([A-Z]{3})-(\d+)\.\.(\d+)$',r)
    ids|= {f'{m[1]}-{i:03d}' for i in range(int(m[2]),int(m[3])+1)} if m else {r}
def pick(title,f):
    rows=[l for l in t if l.startswith('|') and f(l)]
    if rows: out.append(f'\n#### {title}'); out.extend(rows)
first=lambda l: re.match(r'^\| `([^`]+)`',l)
pick('Requirements',lambda l:(m:=first(l)) and m[1] in ids)
pick('Examples',lambda l:(m:=first(l)) and '/' in m[1] and m[1].split('/')[0] in ids)
ops=set(filter(None,o.ops.split(',')))
pick('Operations',lambda l:(m:=first(l)) and m[1] in ops)
body='\n'.join(out); codes=set(re.findall(r'WLT-\d{4}',body))
pick('Errors',lambda l:(m:=first(l)) and (m[1] in codes or m[1].startswith('WLT-') and any(i in l for i in ids)))
keys=set(re.findall(r'`([a-z]+\.[a-zA-Z]+)`',body))
pick('Settings and events',lambda l:(m:=first(l)) and m[1] in keys and m[1] not in ops)
print('\n'.join(out))
