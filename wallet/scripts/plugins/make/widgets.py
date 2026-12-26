# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
"""Nodes, steps and the elements that every page description uses."""

from book import kid, nid, t, ta, x


def node(type_, props=None, **kw):
    d = {'id': nid(), 'type': type_}
    if props: d['props'] = props
    d.update({k: v for k, v in kw.items() if v is not None})
    return d
def text(msg, test=None, visible=None, style=None, header=False):
    return node('Text', {'data': msg}, testId=test, visible=visible,
                semantics={'header': True} if header else None)
def gap(): return node('SizedBox', {'height': 12.0})
def step(action, sid, inp=None, **kw):
    d = {'action': action, 'id': sid}
    if inp is not None: d['input'] = inp
    d.update(kw); return d
def nav(route, params=None, mode=None):
    i = {'route': route}
    if params: i['params'] = {k: x(v) for k, v in params.items()}
    if mode: i['mode'] = mode
    return [step('navigate', 'go', i)]
def later():
    return [step('showSnackbar', 'later', {'message': t('common.not-yet', 'This is not available yet.', 'هذا غير متاح بعد.')})]
def call(op, inp=None, then=None):
    first = step('setState', 'busy', {'path': 'page.busy', 'value': True}, next='clear')
    clear = step('setState', 'clear', {'path': 'page.failureCode', 'value': ''}, next='reset')
    reset = step('setState', 'reset', {'path': 'page.failureKind', 'value': ''}, next='call')
    mod_, rpc_ = op.split('.')
    i = {'operation': mod_ + '.' + rpc_[0].lower() + rpc_[1:]}
    if inp: i['input'] = inp
    c = step('apiCall', 'call', i, onSuccess='done', onError='failed')
    done = step('setState', 'done', {'path': 'page.busy', 'value': False}, next=then[0]['id'] if then else 'end')
    after = (then or [step('stop', 'end')]) + ([step('stop', 'halt')] if False else [])
    if then: then[-1]['next'] = 'finish'; after = then + [step('stop', 'finish')]
    failed = step('setState', 'failed', {'path': 'page.busy', 'value': False}, next='code')
    code = step('setState', 'code', {'path': 'page.failureCode', 'value': x('steps.call.error?.code ?? ""')}, next='kind')
    kind = step('setState', 'kind', {'path': 'page.failureKind', 'value': x('steps.call.error?.status == 403 ? "denied" : (steps.call.error?.kind == "network" || steps.call.error?.kind == "timeout" ? "unknown" : "refused")')})
    return [first, clear, reset, c, done, *after, failed, code, kind]
def button(label, steps, style='FilledButton', money=False, test=None, enabled=None, extra=None):
    props = {}
    if money:
        enabled = 'page.failureKind != "unknown"' if money is True else money
    if enabled: props['enabled'] = x(enabled)
    b = node(style, props or None, testId=test, events={'onPressed': {'steps': steps}},
             slots={'child': node('Text', {'data': label})})
    if money: b['x-movesMoney'] = True
    if extra: b.update(extra)
    return b
# ---- functions the platform lacks ----
def secret(purpose, label, test):
    b = button(label, later(), test=test)
    b['x-secretInput'] = {'function': 'secret-input', 'purpose': purpose}
    return b
def confirm(label, acts, test, steps=None, enabled=None, style='FilledButton', money=False):
    if enabled is None and any(s['action'] == 'apiCall' for s in steps or []):
        enabled = 'page.failureKind != "unknown"'
    b = button(label, steps or later(), style, money=money, test=test, enabled=enabled)
    b['x-confirm'] = {'function': 'confirmation', 'acts': acts, 'method': 'either', 'challenge': 'application', 'verify': 'application'}
    return b
T = lambda k, e, a: t(k, e, a)
def shared():
    T('state.loading', 'Loading', 'جارٍ التحميل')
    T('state.empty', 'Nothing to show', 'لا يوجد ما يُعرض')
    T('state.error', 'This did not work', 'لم ينجح ذلك')
    t('state.error-code', 'Error code {code}', 'رمز الخطأ {code}', ['code'])
    T('state.unknown', 'It is not known whether this was done. Check before you try again.', 'لا يُعرف إن تم ذلك. تحقق قبل المحاولة مرة أخرى.')
    T('state.retry', 'Try again', 'حاول مرة أخرى')
    T('state.offline', 'No connection.', 'لا يوجد اتصال.')
    t('state.offline-at', 'No connection. Shown as it was at {time}.', 'لا يوجد اتصال. المعروض كما كان في {time}.', ['time'])
    T('state.denied', 'Not allowed', 'غير مسموح')
    T('state.denied-text', 'You cannot use this here.', 'لا يمكنك استخدام هذا هنا.')
def rows(src, field, title, sub, trailing=None, on_tap=None):
    slots = {'title': node('Text', {'data': x(title)})}
    if sub: slots['subtitle'] = node('Text', {'data': x(sub)})
    if trailing: slots['trailing'] = node('MoneyText', {'value': x(trailing)})
    tile = node('ListTile', slots=slots, events={'onTap': {'steps': on_tap}} if on_tap else None)
    return node('ForEach', {'items': x('data.%s.value?.%s ?? []' % (src, field))}, slots={'item': tile})
