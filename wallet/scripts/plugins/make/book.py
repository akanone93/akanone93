# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
"""Ids and translation keys, in the order in which the descriptions ask for them."""

from pathlib import Path

WALLET = Path(__file__).resolve().parents[3]

n = [0x1000]
def nid():
    n[0] += 1
    return '01d0c450-6c00-7000-9000-%012x' % n[0]
keys, en, ar = [], {}, {}
kid = {}
def t(key, e=None, a=None, args=None):
    if key not in kid:
        assert e and a, key
        i = nid(); kid[key] = i
        k = {'id': i, 'key': key, 'description': e}
        if args: k['args'] = [{'name': x, 'type': 'string'} for x in args]
        keys.append(k); en[i] = e; ar[i] = a
    return {'$t': kid[key]}
def ta(key, exprs):
    return {'$t': kid[key], 'args': {k: {'$expr': v} for k, v in exprs.items()}}
def x(e): return {'$expr': e}


T = lambda k, e, a: t(k, e, a)


def TITLE(k, e, a):
    return t('title.' + k, e, a)


def shared():
    """The words of the states that every page has."""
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
