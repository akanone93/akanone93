# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
"""Pages of the plugin agent-tools."""

from dsl import *

plugin('agent-tools')
sheet('register', 'Register a customer', 'تسجيل عميل',
      say('After sending, hand the phone to the customer. You will see only the state. Your daily limit applies.', 'بعد الإرسال سلم الهاتف للعميل. سترى الحالة فقط. ينطبق حدك اليومي.'),
      phone('phone', 'Customer phone', 'هاتف العميل'), soon('Take photos', 'التقط الصور', 'x-faceCapture'), soon('Signature', 'التوقيع'),
      main=do('Send', 'إرسال', 'onboarding.Start', {'phone': '$phone'}, main=True, keep=('nextStep',)))
