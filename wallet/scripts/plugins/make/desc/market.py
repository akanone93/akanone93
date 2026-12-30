# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
"""Pages of the plugin market (marketplace.md)."""

from dsl import *

plugin('market')
sheet('home', 'Market', 'السوق',
      say('Paid places are marked. A service of a partner is not a service of the bank.', 'المواضع المدفوعة معلمة. خدمة الشريك ليست خدمة البنك.'),
      listing('market.ListMiniApps', 'miniApps', 'partnerName', to=('market-mini-app', {'miniAppId': 'miniAppId', 'partnerName': 'partnerName'}), mark=('paid', 'Paid place', 'موضع مدفوع')),
      go('Offers', 'العروض', 'market-offers'), go('Points', 'النقاط', 'market-points'), go('Partner access', 'وصول الشركاء', 'market-partner-access'),
      main=go('Invite a friend', 'ادع صديقاً', 'market-refer', main=True))

sheet('mini-app', 'Partner service', 'خدمة الشريك',
      field('Partner', 'الشريك', 'params.partnerName'),
      say('This service cannot run here yet. Never give a partner your PIN or a code.', 'لا تعمل هذه الخدمة هنا بعد. لا تعط الشريك رقمك السري أو رمزاً.'),
      go('See partner access', 'اعرض وصول الشركاء', 'market-partner-access'),
      params=('miniAppId', 'partnerName'))

sheet('offers', 'Offers', 'العروض',
      listing('market.ListOffers', 'offers', 'partnerId', 'state'))

sheet('points', 'Points', 'النقاط',
      fetch('market.GetPoints', show_=[('open', 'Your points', 'نقاطك'), ('pending', 'Waiting', 'قيد الانتظار')], rows=[('entries', 'kind', 'at', None)]),
      text('points', 'Points to use', 'النقاط المستخدمة'), pick('target', 'Use them for', 'استخدمها لأجل', ('MARKET_REDEEM_TARGET_WALLET', 'My wallet', 'محفظتي')),
      main=do('Use points', 'استخدم النقاط', 'market.RedeemPoints', {'points': '$points', 'target': '$target'}, main=True))

sheet('partner-access', 'Partner access', 'وصول الشركاء',
      text('mandateId', 'Permission to charge', 'إذن الخصم'),
      fetch('market.ListAccess', rows=[('access', 'partnerId', 'since', None)]),
      text('reasonCode', 'Reason', 'السبب'),
      main=do('Stop the permission', 'أوقف الإذن', 'market.EndMandate', {'mandateId': '$mandateId', 'reasonCode': '$reasonCode'}, main=True))

sheet('refer', 'Invite a friend', 'ادع صديقاً',
      say('A reward comes only after the friend meets the rules. It is not certain.', 'المكافأة تأتي بعد استيفاء صديقك للشروط. وهي غير مضمونة.'),
      main=do('Make a link', 'أنشئ رابطاً', 'market.CreateReferral', main=True, keep=('linkCode',)))
