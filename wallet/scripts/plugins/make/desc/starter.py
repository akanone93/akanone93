# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
"""Pages of the plugin starter."""

from book import t, ta, x, T, TITLE
from pages import page, pages
from widgets import *

page('starter', 'fees', TITLE('fees', 'Fees and rates', 'الرسوم والأسعار'), [
    text(t('common.not-offered'), 'pending')])
pages['starter'][-1]['x-noContract'] = {'function': 'pricing-contract'}

# ---- the services of the customer ----
from dsl import *  # noqa: E402

plugin('starter')
sheet('help', 'Help', 'مساعدة',
      text('query', 'What do you need?', 'ماذا تحتاج؟'), say('Without a connection the articles kept on the phone are shown.', 'دون اتصال تظهر المقالات المحفوظة على الهاتف.'),
      fetch('support.SearchHelp', {'query': '$query'}, ask=('Find help', 'ابحث عن مساعدة'), rows=[('articles', 'title', 'body', None)]),
      go('Service state', 'حالة الخدمة', 'starter-service-state'))

sheet('service-state', 'Service state', 'حالة الخدمة',
      say('If nothing is listed, all services work.', 'إذا لم يظهر شيء فكل الخدمات تعمل.'),
      fetch('support.GetServiceState', rows=[('notices', 'text', 'state', None)]))

sheet('language', 'Language', 'اللغة',
      say('Without a connection the languages kept on the phone are shown.', 'دون اتصال تظهر اللغات المحفوظة على الهاتف.'),
      fetch('reach.GetLanguages', rows=[('languages', 'code', 'script', None)]),
      soon('Read aloud', 'اقرأ بصوت'))
