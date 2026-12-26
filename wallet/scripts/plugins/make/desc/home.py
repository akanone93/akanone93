# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
"""Pages of the plugin home."""

from book import t, ta, x, T, TITLE
from pages import page, pages
from widgets import *

H = 'home'
T('home.send', 'Send', 'إرسال'); T('home.pay', 'Pay', 'دفع'); T('home.cash', 'Cash', 'نقد'); T('home.balance', 'Balance', 'الرصيد')
def totals():
    return node('ForEach', {'items': x('data.accounts.value?.totals ?? []')}, slots={'item': node('MoneyText', {'value': x('item')}, testId='total')})
def actions(extra=()):
    return [button(t('home.' + k), later(), money=True, test=k) for k in ('send', 'pay', 'cash')] + list(extra)
page(H, 'start', TITLE('home', 'Home', 'الرئيسية'), [
    text(t('home.balance'), header=True), totals(), gap(), *actions(), gap(),
    button(T('home.simple', 'Simple view', 'العرض المبسط'), nav('simple'), 'TextButton', test='simple'),
    text(T('home.latest', 'Latest movements', 'أحدث العمليات'), header=True),
    rows('movements', 'movements', 'item.reference', 'item.state', trailing='item.total')],
    src='accounts', as_of=True, islist='totals')
page(H, 'simple', TITLE('simple', 'Simple view', 'العرض المبسط'), [
    *actions([button(t('home.balance'), nav('home'), money=False, test='balance')]), gap(), totals(), gap(),
    button(T('home.standard', 'Back to the full view', 'العودة إلى العرض الكامل'), nav('home', mode='replace'), 'TextButton', test='standard')],
    src='accounts', as_of=True, islist='totals')
next(p for p in pages['home'] if p['key'] == 'start')['route'] = 'home'
