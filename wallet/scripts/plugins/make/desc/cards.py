# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
"""Pages of the plugin cards."""

from dsl import *

plugin('cards')
STATES = [('CARD_STATE_ACTIVE', 'Active', 'نشطة'), ('CARD_STATE_FROZEN', 'Frozen', 'مجمدة'),
          ('CARD_STATE_BLOCKED', 'Blocked', 'محظورة'), ('CARD_STATE_REQUESTED', 'Waiting for activation', 'بانتظار التفعيل')]

sheet('list', 'Cards', 'البطاقات',
      listing('card.List', 'entries', 'lastFour', 'state', to=('cards-card', {'cardId': 'id', 'lastFour': 'lastFour', 'state': 'state', 'etag': 'etag'})),
      main=go('Request a card', 'اطلب بطاقة', 'cards-request'))

sheet('card', 'Card', 'البطاقة',
      node('MaskedText', {'value': x('params.lastFour'), 'visibleDigits': 4}, semantics={'label': words('Last four digits', 'آخر أربعة أرقام')}),
      fetch('card.Get', {'cardId': '@cardId'}, show_=[('card.trackingState', 'Delivery', 'التوصيل'), ('card.blockReason', 'Reason', 'السبب')]),
      table('params.state', STATES),
      do('Unfreeze', 'إلغاء التجميد', 'card.Unfreeze', {'cardId': '@cardId', 'etag': '@etag'}),
      go('Details', 'التفاصيل', 'cards-details', {'cardId': '@cardId'}), go('Limits and switches', 'الحدود والمفاتيح', 'cards-controls', {'cardId': '@cardId', 'etag': '@etag'}),
      go('Activate', 'تفعيل', 'cards-activate', {'cardId': '@cardId', 'etag': '@etag'}), soon('Add to phone wallet', 'أضف إلى محفظة الهاتف'),
      do('Replace', 'استبدال', 'card.Replace', {'cardId': '@cardId', 'etag': '@etag', 'reason': '$reason'}),
      pick('reason', 'Why replace it?', 'لماذا الاستبدال؟', ('CARD_REPLACE_REASON_LOST', 'Lost', 'مفقودة'), ('CARD_REPLACE_REASON_STOLEN', 'Stolen', 'مسروقة')),
      do('Cancel card', 'إلغاء البطاقة', 'card.Cancel', {'cardId': '@cardId', 'etag': '@etag'}),
      main=do('Freeze', 'تجميد', 'card.Freeze', {'cardId': '@cardId', 'etag': '@etag'}, main=True),
      params=('cardId', 'lastFour', 'state', 'etag'))

sheet('controls', 'Limits and switches', 'الحدود والمفاتيح',
      say('Turning something on may need your approval and may wait. If the card service cannot be reached, nothing changes.',
          'قد يحتاج التشغيل إلى موافقتك وقد ينتظر. إذا تعذر الوصول إلى خدمة البطاقة فلن يتغير شيء.'),
      switch('online', 'Online payments', 'الدفع عبر الإنترنت'), switch('abroad', 'Abroad', 'خارج البلاد'),
      switch('contactless', 'Contactless', 'دون تلامس'), switch('cashMachine', 'Cash machines', 'أجهزة الصرف'),
      switch('magneticStripe', 'Magnetic stripe', 'الشريط المغناطيسي'),
      do('Save limits', 'حفظ الحدود', 'card.SetLimits', {'cardId': '@cardId', 'etag': '@etag', 'limitPayment': '$limitPayment', 'limitDay': '$limitDay', 'limitMonth': '$limitMonth'}),
      amount('limitPayment', 'One payment', 'دفعة واحدة'), amount('limitDay', 'One day', 'يوم واحد'), amount('limitMonth', 'One month', 'شهر واحد'),
      main=do('Save switches', 'حفظ المفاتيح', 'card.SetControls', {'cardId': '@cardId', 'etag': '@etag', 'online': '$online', 'abroad': '$abroad', 'contactless': '$contactless', 'cashMachine': '$cashMachine', 'magneticStripe': '$magneticStripe'}, main=True),
      params=('cardId', 'etag'))

sheet('request', 'Request a card', 'طلب بطاقة',
      pick('form', 'Kind of card', 'نوع البطاقة', ('CARD_FORM_VIRTUAL', 'On the phone only', 'على الهاتف فقط'), ('CARD_FORM_PHYSICAL', 'Plastic card', 'بطاقة بلاستيكية')),
      text('designCode', 'Design', 'التصميم'), text('nameForm', 'Name on the card', 'الاسم على البطاقة'),
      text('deliveryBranchCode', 'Branch for pickup', 'فرع الاستلام'),
      say('The fee is shown before you approve. A card that is not offered is refused.', 'تظهر الرسوم قبل موافقتك. البطاقة غير المتاحة ترفض.'),
      main=do('Request', 'إرسال الطلب', 'card.Request', {'form': '$form', 'designCode': '$designCode', 'nameForm': '$nameForm', 'deliveryBranchCode': '$deliveryBranchCode'}, main=True))

sheet('activate', 'Activate card', 'تفعيل البطاقة',
      say('Type the last four digits of the new card. After too many wrong tries, ask for help.', 'اكتب آخر أربعة أرقام من البطاقة الجديدة. بعد محاولات خاطئة كثيرة اطلب المساعدة.'),
      text('lastFour', 'Last four digits', 'آخر أربعة أرقام'),
      main=do('Activate', 'تفعيل', 'card.Activate', {'cardId': '@cardId', 'etag': '@etag', 'lastFour': '$lastFour'}, main=True),
      params=('cardId', 'etag'))

sheet('details', 'Details and PIN', 'التفاصيل والرقم السري',
      say('The card number and PIN open in the sealed view of the card service. If the session ends, start again.', 'يظهر رقم البطاقة ورقمها السري في العرض المغلق لخدمة البطاقة. إذا انتهت الجلسة فابدأ من جديد.'),
      do('Change PIN', 'تغيير الرقم السري', 'card.StartPinChange', {'cardId': '@cardId'}),
      main=do('Show details', 'إظهار التفاصيل', 'card.StartDetailsView', {'cardId': '@cardId'}, main=True),
      params=('cardId',))

sheet('online-approval', 'Approve a payment', 'الموافقة على دفعة',
      say('If you approve, you pay. If it expired or was answered, nothing happens.', 'إذا وافقت فإنك تدفع. إذا انتهت المهلة أو سبق الرد فلن يحدث شيء.'),
      field('Shop', 'المتجر', 'params.merchantRef'), field('Amount', 'المبلغ', 'params.amount', 'money'),
      do('Decline', 'رفض', 'card.AnswerOnlineApproval', {'approvalId': '@approvalId', 'merchantRef': '@merchantRef', 'amount': '@amount', 'decision': 'CARD_ONLINE_DECISION_DECLINE'}),
      do('This was not me', 'لم أكن أنا', 'card.AnswerOnlineApproval', {'approvalId': '@approvalId', 'merchantRef': '@merchantRef', 'amount': '@amount', 'decision': 'CARD_ONLINE_DECISION_NOT_ME'}),
      main=do('Approve and pay', 'وافق وادفع', 'card.AnswerOnlineApproval', {'approvalId': '@approvalId', 'merchantRef': '@merchantRef', 'amount': '@amount', 'decision': 'CARD_ONLINE_DECISION_APPROVE'}, main=True),
      params=('approvalId', 'merchantRef', 'amount:$'))

sheet('dispute', 'Question a payment', 'الاعتراض على دفعة',
      say('Choose what happened. If the time to object has passed, the request is refused; ask for help.', 'اختر ما حدث. إذا انتهت مهلة الاعتراض فسيرفض الطلب؛ اطلب المساعدة.'),
      pick('reason', 'What happened?', 'ماذا حدث؟', ('not_received', 'I did not receive it', 'لم أستلمه'), ('duplicate', 'Charged twice', 'خصم مرتين')),
      soon('Add a file', 'أضف ملفاً'),
      main=do('Send', 'إرسال', 'card.RaiseDispute', {'cardId': '@cardId', 'movementId': '@movementId', 'reason': '$reason'}, main=True),
      params=('cardId', 'movementId'))

sheet('topup', 'Top up from a card', 'تعبئة من بطاقة',
      amount('amount', 'Amount', 'المبلغ'),
      say('The fee is shown before you pay. A refused card changes nothing.', 'تظهر الرسوم قبل الدفع. البطاقة المرفوضة لا تغير شيئاً.'),
      main=do('Continue', 'متابعة', 'card.PrepareTopUp', {'walletId': '@walletId', 'amount': '$amount'}, main=True),
      params=('walletId',))
