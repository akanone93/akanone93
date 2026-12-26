# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
"""A page: its states, its frame and its parameters."""

from book import nid, t, ta, x
from widgets import gap, node, step


def states(src, as_of, islist):
    if src:
        d = 'data.%s' % src
        loading = '%s.loading && %s.value == null' % (d, d)
        empty = '!%s.loading && %s.error == null && %s.value == null' % (d, d, d)
        if islist == '*':
            empty = '!%s.loading && %s.error == null && size(%s.value ?? []) == 0' % (d, d, d)
        elif islist:
            empty = '!%s.loading && %s.error == null && size(%s.value?.%s ?? []) == 0' % (d, d, d, islist)
        off = '%s.error != null && %s.error.kind == "network"' % (d, d)
        err = '(%s.error != null && %s.error.kind != "network" && %s.error.status != 403) || page.failureKind == "refused"' % (d, d, d)
        den = '%s.error?.status == 403 || page.failureKind == "denied"' % d
        off = '%s' % off
        code = 'page.failureCode != "" ? page.failureCode : (%s.error?.code ?? "")' % d
        retry = [step('refreshData', 'again', {'source': src})]
    else:
        loading, empty = 'page.busy', 'false'
        off = 'page.failureKind == "unknown"'
        err = 'page.failureKind == "refused"'
        den = 'page.failureKind == "denied"'
        code = 'page.failureCode'
        retry = [step('setState', 'again', {'path': 'page.failureKind', 'value': ''})]
    banners = [node('OfflineBanner', {'message': t('state.offline'), 'visible': x(off)}, testId='state-offline')]
    if src and as_of:
        has = 'data.%s.value?.asOf != null' % src
        banners = [node('OfflineBanner', {'message': t('state.offline'), 'visible': x('(%s) && !(%s)' % (off, has))}, testId='state-offline'),
            node('OfflineBanner', {'message': ta('state.offline-at', {'time': '%s ? string(data.%s.value?.asOf) : ""' % (has, src)}), 'visible': x('(%s) && %s' % (off, has))}, testId='state-offline-at')]
    return banners + [
        node('Text', {'data': t('state.unknown')}, testId='state-unknown', visible=x('page.failureKind == "unknown"')),
        node('SkeletonLoader', {'lines': 3}, testId='state-loading', visible=x(loading),
             semantics={'label': t('state.loading')}),
        node('EmptyState', {'title': t('state.empty')}, testId='state-empty', visible=x(empty)),
        node('ErrorState', {'title': t('state.error'), 'message': ta('state.error-code', {'code': code}),
             'retryLabel': t('state.retry')}, testId='state-error', visible=x(err),
             events={'onRetry': {'steps': retry}}),
        node('EmptyState', {'title': t('state.denied'), 'message': t('state.denied-text')},
             testId='state-denied', visible=x(den)),
    ]
pages = {}
def page(plugin, key, title, body, src=None, as_of=False, islist=None, secure=True, params=None, state=None, init=None, also=(), main=None):
    st = [{'id': nid(), 'name': 'busy', 'type': 'bool', 'default': False},
          {'id': nid(), 'name': 'failureCode', 'type': 'string', 'default': ''},
          {'id': nid(), 'name': 'failureKind', 'type': 'string', 'default': ''}]
    for name, typ, default, sens in state or []:
        e = {'id': nid(), 'name': name, 'type': typ, 'default': default}
        if sens: e['sensitive'] = True
        st.append(e)
    col = node('Column', {'crossAxisAlignment': 'stretch'})
    extra = []
    for other in also:
        has = 'data.%s.value?.asOf != null' % other
        extra.append(node('OfflineBanner', {'message': ta('state.offline-at', {'time': '%s ? string(data.%s.value?.asOf) : ""' % (has, other)}),
            'visible': x('data.%s.error != null && data.%s.error.kind == "network" && %s' % (other, other, has))}, testId='state-offline-at-' + other))
    col['children'] = states(src, as_of, islist) + extra + [gap()] + body
    root = node('Scaffold', slots={
        'appBar': node('AppBar', slots={'title': node('Text', {'data': title})}),
        'body': node('SingleChildScrollView', slots={'child': node('Padding', {'padding': {'all': 16.0}}, slots={'child': col})})})
    if main:
        root['slots']['bottomNavigationBar'] = node('SafeArea', slots={'child': node('Padding', {'padding': {'all': 16.0}}, slots={'child': main})})
    d = {'schemaVersion': '1.0.0', 'kind': 'page', 'id': nid(), 'key': key, 'route': key,
         'pageKind': 'screen', 'title': title, 'state': st, 'root': root}
    if params:
        d['params'] = [dict({'name': p, 'type': ty, 'required': False, 'mock': m, 'default': m if ty != 'string' else ''}, **({'sensitive': True} if s else {})) for p, ty, m, s in params]
    if secure: d['security'] = {'secure': True}
    if init: d['lifecycle'] = {'onInit': {'steps': init}}
    pages.setdefault(plugin, []).append(d)
