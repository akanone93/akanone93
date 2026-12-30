# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
"""Words for the acts that pages can confirm."""

from book import t

for act, e, a in [('sign_in', 'Sign in', 'تسجيل الدخول'), ('view', 'Open the app', 'فتح التطبيق'), ('payer_code', 'Make a payment code', 'إنشاء رمز دفع'),
    ('phone_add', 'Add a phone', 'إضافة هاتف'), ('change:identity_recovery:code', 'Recover access', 'استعادة الوصول'),
    ('change:identity_phone:phone', 'Change your phone number', 'تغيير رقم هاتفك')]:
    t('confirm.' + act.replace('_', '-').replace(':', '.'), e, a)
