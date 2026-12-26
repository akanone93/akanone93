# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
"""Pages of the plugin security."""

from book import t, ta, x, T, TITLE
from pages import page, pages
from widgets import *

S = 'security'
T('security.sign-out-others', 'Sign out on other phones', 'تسجيل الخروج من الهواتف الأخرى')
page(S, 'devices', TITLE('devices', 'Phones and sessions', 'الهواتف والجلسات'), [
    node('ForEach', {'items': x('data.devices.value?.devices ?? []')}, slots={'item': node('ListTile', slots={
        'title': node('Text', {'data': x('item.name')}), 'subtitle': node('Text', {'data': x('string(item.lastUsedAt)')}),
        'trailing': button(T('security.remove', 'Remove', 'إزالة'), call('identity.RemoveDevice', {'deviceId': x('item.id')}), 'TextButton')})}),
    button(t('security.sign-out-others'), call('identity.EndSession', {'choice': {'others': {}}}), 'OutlinedButton', test='others'), gap(),
    text(T('security.history', 'Sign-in history', 'سجل تسجيل الدخول'), 'history', header=True),
    rows('events', 'events', 'item.kind', 'string(item.at)')],
    src='devices', as_of=True, islist='devices', also=['events'])
page(S, 'sign-in-methods', TITLE('methods', 'Ways to sign in', 'طرق تسجيل الدخول'), [
    text(x('data.devices.value?.access?.pinState ?? ""'), 'pin-state'),
    button(T('security.change-pin', 'Change PIN', 'تغيير الرقم السري'), nav('pin-choice'), test='change-pin'), gap(),
    node('ForEach', {'items': x('data.devices.value?.passkeys ?? []')}, slots={'item': node('ListTile', slots={
        'title': node('Text', {'data': x('item.name')}),
        'trailing': button(T('security.remove-passkey', 'Remove passkey', 'إزالة مفتاح المرور'), call('identity.RemovePasskey', {'credentialId': x('item.credentialId')}), 'TextButton')})})],
    src='devices', as_of=True)
page(S, 'limits', TITLE('limits', 'Limits', 'الحدود'), [
    text(T('common.not-offered', 'The cell does not offer this yet.', 'الخدمة غير متاحة بعد.'), 'pending')])
pages['security'][-1]['x-noContract'] = {'function': 'pricing-contract'}
page(S, 'safety', TITLE('safety', 'Protection after changes', 'الحماية بعد التغييرات'), [
    text(T('security.quiet', 'After a new phone, key or PIN, payments are limited for a short time. A visit to a branch can shorten it.', 'بعد هاتف أو مفتاح أو رقم سري جديد تُقيَّد المدفوعات لفترة قصيرة. يمكن لزيارة الفرع تقصيرها.'), 'why'),
    rows('points', 'points', 'item.code', 'string(item.since)')], src='points', islist='points')
