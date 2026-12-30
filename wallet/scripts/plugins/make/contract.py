# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
"""Types and mocks of the answers, read from wallet/proto."""

import re

import sources
from book import WALLET
from calls import module_of

MESSAGES, OPERATIONS = sources.read_proto(WALLET)
SERVICE = {module_of(s).replace('accounts', 'account').replace('parties', 'party'): s for s, _ in OPERATIONS}
MARKED = {name for fields in MESSAGES.values() for name, f in fields.items() if f.personal}
PERSONAL = re.compile(r'(?i)(balance|amount|total|ceiling|phone|smscode|webnumber|digits|^scan$|name|place|browser|number|sessionid|toref|actingfor|credentialid|reference)')


def operation(op):
    """The request and response of `module.Rpc`."""
    mod, rpc = op.split('.')
    return OPERATIONS[(SERVICE[mod], rpc)]


def path(op):
    mod, rpc = op.split('.')
    return '/wallet.v1.%s/%s' % (SERVICE[mod], rpc)


def camel(key):
    return ''.join(w.title() for w in key.split('-'))


def instant(name):
    return name.endswith('At') or name in ('asOf', 'since', 'at', 'waitUntil', 'arrivesTo')


def build(types, tname, msg, paths):
    tree = {}
    for p in paths:
        cur = tree
        for part in p.split('.'): cur = cur.setdefault(part, {})
    have = MESSAGES[msg]
    decl, mock = [], {}
    for name, sub in tree.items():
        assert name in have, '%s has no field %s; it has %s' % (msg, name, ' '.join(have))
        proto, many, personal = have[name].type, have[name].repeated, have[name].personal
        if proto == 'Money': typ, val = 'money', {'amount': '0.00', 'currency': 'EUR'}
        elif proto in MESSAGES:
            typ = tname + name[0].upper() + name[1:]
            val = build(types, typ, proto, ['.'.join([k] + ([] if not v else [next(iter(v))])) for k, v in sub.items()] and flat(sub))
        elif proto in ('uint32', 'int32'): typ, val = 'int', 1
        elif proto == 'bool': typ, val = 'bool', False
        else: typ, val = 'string', '2026-01-01T00:00:00Z' if instant(name) else 'mock'
        if typ == 'string' and instant(name): typ = 'dateTime'
        if many: typ, val = 'list<%s>' % typ, [val]
        f = {'name': name, 'type': typ}
        if proto == 'Money' or ((personal or PERSONAL.search(name) or name in MARKED) and proto not in MESSAGES): f['sensitive'] = True
        decl.append(f); mock[name] = val
    if not decl:
        decl, mock = [{'name': 'none', 'type': 'bool?'}], {}
    types.append({'name': tname, 'fields': decl})
    return mock
def flat(tree):
    out = []
    for k, v in tree.items():
        out += [k] if not v else [k + '.' + s for s in flat(v)]
    return out
