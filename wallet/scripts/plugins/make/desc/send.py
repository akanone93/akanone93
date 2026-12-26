# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
"""Pages of the plugin send."""

from dsl import *

plugin('send')
sheet('result', 'Result', 'النتيجة',
      fetch('movement.Get', {'movementId': '@movementId'}, show_=[('details.movement.state', 'State', 'الحالة'), ('details.movement.reference', 'Reference', 'المرجع')]),
      say('A payment that is waiting will be sent shortly. If it is refused, ask support and do not send it again.', 'الدفعة المنتظرة سترسل قريباً. إذا رفضت فاسأل الدعم ولا ترسلها مجدداً.'),
      go('Contact support', 'تواصل مع الدعم', 'inbox-help'),
      main=go('Home', 'الرئيسية', 'home', main=True), params=('movementId',))
