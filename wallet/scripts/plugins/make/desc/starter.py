# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
"""Pages of the plugin starter."""

from book import t, ta, x, T, TITLE
from pages import page, pages
from widgets import *

page('starter', 'fees', TITLE('fees', 'Fees and rates', 'الرسوم والأسعار'), [
    text(t('common.not-offered'), 'pending')], secure=False)
pages['starter'][-1]['x-noContract'] = {'function': 'pricing-contract'}
