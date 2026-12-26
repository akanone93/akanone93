# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
"""The documents of the project, written from the pages of the descriptions."""

import json

from book import ar, en, keys, nid
from contract import build, flat, operation, path
from pages import pages
from reads import OUT, READS


def walk(o):
    if isinstance(o, dict):
        yield o
        for v in o.values(): yield from walk(v)
    elif isinstance(o, list):
        for v in o: yield from walk(v)
def input_paths(v, prefix=''):
    if isinstance(v, dict) and v and '$expr' not in v:
        return [p for k, s in v.items() for p in input_paths(s, prefix + k + '.')]
    return [prefix[:-1]]
def source(pid, name, config, typ, mock):
    return {'id': nid(), 'name': name, 'kind': 'rest', 'type': typ, 'mock': mock, 'route': 'plux', 'requiresAssurance': 'AL2',
            'x-transport': {'function': 'sealed-calls', 'transport': 'sealed'}, 'config': config}
def plugin(root, key, name):
    types, sources = [], []
    for sname, op in READS[key].items():
        mod, rpc = op.split('.')
        tname = key.title() + sname.title()
        mock = build(types, tname, operation(op).response, OUT[op].split())
        cfg = {'auth': True, 'baseUrl': 'cellUrl', 'path': path(op),
               'cache': {'policy': 'staleWhileRevalidate', 'ttlSeconds': 60, 'encrypted': True}}
        sources.append(source(key, sname, cfg, tname, mock))
    calls, always = {}, {}
    for d in walk(pages.get(key, [])):
        if d.get('action') == 'apiCall':
            i = d['input']
            sent = set(input_paths(i['input'], '')) if i.get('input') else set()
            parts = i['operation'].split('.')
            i_op = parts[0] + '.' + parts[1][0].upper() + parts[1][1:]
            calls.setdefault(i_op, set()).update(sent)
            always[i_op] = always.get(i_op, sent) & sent
    mods = {}
    for op in sorted(calls):
        mod, rpc = op.split('.')
        req, resp = operation(op).request, operation(op).response
        base = key.title() + mod.title() + rpc
        build(types, base + 'In', req, sorted(p for p in calls[op] if p))
        for ty in types:
            if ty['name'].startswith(base + 'In'):
                for f in ty['fields']:
                    if not f['type'].endswith('?'): f['type'] += '?'
        mock = build(types, base + 'Out', resp, OUT.get(op, '').split())
        mods.setdefault(mod, {})[rpc[0].lower() + rpc[1:]] = ({'auth': True, 'input': base + 'In', 'output': base + 'Out', 'method': 'POST', 'path': path(op)}, base + 'Out', mock)
    for mod, ops in mods.items():
        first = next(iter(ops.values()))
        cfg = {'auth': True, 'baseUrl': 'cellUrl', 'path': first[0]['path'], 'operations': {k: v[0] for k, v in ops.items()}}
        sources.append(source(key, mod, cfg, first[1], first[2]))
    ps = pages[key]
    extra = {k: ps[-1].pop(k) for k in ('x-noContract',) if k in ps[-1]}
    for p in ps:
        if 'x-noContract' in p: extra['x-noContract'] = p.pop('x-noContract')
    pl = {'schemaVersion': '1.0.0', 'kind': 'plugin', 'id': nid(), 'key': key, 'name': name, 'team': 'wallet',
          'icon': {'monogram': {'text': name[:2].upper(), 'background': '#1F3A5F'}},
          'entryPage': next(p['id'] for p in ps if p['key'] in ('start', 'devices', 'fees')),
          'pages': [p['id'] for p in ps], 'x-interfaceVersion': '1.0', **extra}
    if sources:
        pl['dataSources'] = sources
        pl['types'] = types
        pl['capabilities'] = {'networkDomains': ['cell.invalid']}
    if key == 'access':
        pl.setdefault('capabilities', {})['deviceApis'] = ['camera']
    base = root / 'plugins' / key
    write(base / 'plugin.json', pl)
    for p in ps: write(base / 'pages' / (p['key'] + '.page.json'), p)
def write(path_, doc):
    path_.parent.mkdir(parents=True, exist_ok=True)
    path_.write_text(json.dumps(doc, indent=2, ensure_ascii=False) + '\n')


def emit(root):
    """Writes everything but platform/, which is written by hand."""
    for k, nm in (('access', 'Access'), ('security', 'Security'), ('starter', 'Starter'), ('home', 'Home')):
        plugin(root, k, nm)
    theme = nid()
    write(root / 'app.json', {
        'schemaVersion': '1.0.0', 'kind': 'app', 'id': nid(), 'key': 'wallet', 'name': 'Wallet',
        'icon': {'monogram': {'text': 'W', 'background': '#1F3A5F'}},
        'defaultLocale': 'en', 'supportedLocales': ['en', 'ar'], 'theme': theme, 'entryRoute': 'start',
        'plugins': ['access', 'security', 'starter', 'home'], 'securityProfile': 'maximum', 'minRuntimeVersion': '0.6.0',
        'requiredFeatures': 'raise', 'sync': {'activation': 'atSafePoint', 'startup': {'mode': 'useCacheThenSync'}},
        'capabilities': {'deviceApis': ['camera'], 'networkDomains': ['cell.invalid']},
        'security': {'settings': {'allowDirectDataSources': False, 'raspRootHookingResponse': 'block'}},
        'variables': [{'name': 'cellUrl', 'type': 'string'}],
        'environments': [{'key': k, 'name': k.title(), 'values': {'cellUrl': 'https://cell.invalid'}} for k in ('test', 'live')]})
    def color(light, dark): return {'$value': light, '$extensions': {'dev.plux.dark': dark}}
    write(root / 'theme.json', {'schemaVersion': '1.0.0', 'kind': 'theme', 'id': theme, 'key': 'brand', 'name': 'Brand',
        'tokens': {'color': {'$type': 'color', 'primary': color('#1F3A5F', '#A9C7F5')}}})
    write(root / 'translations' / 'keys.json', {'schemaVersion': '1.0.0', 'kind': 'translationKeys', 'id': nid(), 'keys': keys})
    for loc, m, st in (('en', en, 'approved'), ('ar', ar, 'translated')):
        write(root / 'translations' / (loc + '.json'), {'schemaVersion': '1.0.0', 'kind': 'translations', 'id': nid(), 'locale': loc,
              'messages': m, 'states': {k: st for k in m}})
