# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
"""Pages of the plugin send."""

from dsl import *

plugin('send')
RESULTS = [('TRANSFER_NAME_RESULT_MATCH', 'The name matches.', 'الاسم مطابق.'),
           ('TRANSFER_NAME_RESULT_CLOSE_MATCH', 'The name is close but not the same.', 'الاسم قريب لكنه غير مطابق.'),
           ('TRANSFER_NAME_RESULT_NO_MATCH', 'The name does not match.', 'الاسم غير مطابق.'),
           ('TRANSFER_NAME_RESULT_NOT_POSSIBLE', 'The name cannot be checked at this bank.', 'لا يمكن التحقق من الاسم في هذا المصرف.'),
           ('TRANSFER_NAME_RESULT_TIMEOUT', 'The name could not be checked now.', 'تعذر التحقق من الاسم الآن.')]
SOURCE = {'source.walletId': '$walletId'}


def wallet():
    return text('walletId', 'Pay from', 'الدفع من')


sheet('home', 'Send', 'إرسال',
      listing('transfer.ListPayees', 'payees', 'nickname', 'masked', to=('send-amount', {'payeeId': 'id', 'masked': 'masked'})),
      say('No payee yet? Send to a phone number, a wallet or a bank account.', 'لا يوجد مستفيد بعد؟ أرسل إلى رقم هاتف أو محفظة أو حساب مصرفي.'),
      go('Requests', 'الطلبات', 'send-requests'), go('Schedules', 'الجداول', 'send-schedules'),
      go('Send abroad', 'أرسل إلى الخارج', 'send-abroad'), go('Ask for money back', 'اطلب استرداد مال', 'send-recall'),
      main=go('New receiver', 'مستلم جديد', 'send-receiver', main=True))

sheet('receiver', 'Find a receiver', 'البحث عن مستلم',
      listing('transfer.ListPayees', 'payees', 'nickname', 'masked', to=('send-amount', {'payeeId': 'id', 'masked': 'masked'})),
      phone('phone', 'Phone number', 'رقم الهاتف'),
      do('Find by phone', 'ابحث بالهاتف', 'transfer.ResolveReceiver', {'receiver.phone': '$phone'}, keep=('masked', 'nameMasked')),
      text('walletNumber', 'Wallet number', 'رقم المحفظة'),
      do('Find a wallet', 'ابحث عن محفظة', 'transfer.ResolveReceiver', {'receiver.walletNumber': '$walletNumber'}, keep=('masked', 'nameMasked')),
      text('bankCode', 'Bank', 'المصرف'), text('accountNumber', 'Account number', 'رقم الحساب'),
      do('Find an account', 'ابحث عن حساب', 'transfer.ResolveReceiver', {'receiver.bankAccount.bankCode': '$bankCode', 'receiver.bankAccount.number': '$accountNumber'}, keep=('masked', 'nameMasked')),
      scanner('code', 'Scan the code of the receiver', 'امسح رمز المستلم'),
      do('Use the scanned code', 'استخدم الرمز الممسوح', 'transfer.ResolveReceiver', {'receiver.code': '$code'}, keep=('masked', 'nameMasked')),
      column(head('Receiver', 'المستلم'), show('page.nameMasked'), show('page.masked'), visible=x('page.masked != ""')),
      say('If the number cannot be reached, send a link with which the money can be claimed.', 'إذا تعذر الوصول إلى الرقم فأرسل رابطاً يمكن به استلام المال.'),
      say('To pick from your contacts, allow it under consents first. Without it nothing of your contacts is read.', 'للاختيار من جهات الاتصال اسمح بذلك في الموافقات أولاً. من دون ذلك لا يقرأ شيء منها.'),
      go('Consents', 'الموافقات', 'security-data-consents'),
      main=after(go('Continue', 'متابعة', 'send-amount', {'phone': '$phone', 'walletNumber': '$walletNumber', 'bankCode': '$bankCode', 'accountNumber': '$accountNumber', 'code': '$code', 'masked': '$masked'}, main=True), 'page.masked != ""'))

GIVEN = ('payeeId', 'phone', 'walletNumber', 'bankCode', 'accountNumber', 'code', 'masked')
ONWARD = {k: '@' + k for k in GIVEN}

sheet('amount', 'Amount', 'المبلغ',
      field('To', 'إلى', 'params.masked'), wallet(), amount('amount', 'Amount', 'المبلغ'), text('note', 'Note', 'ملاحظة'),
      say('If the balance or a limit is too low, the next page says what is still possible.', 'إذا كان الرصيد أو الحد أقل من اللازم تبين الصفحة التالية ما يزال ممكناً.'),
      go('Later or again and again', 'لاحقاً أو بشكل متكرر', 'send-schedules', {'payeeId': '@payeeId'}),
      main=after(go('Review', 'مراجعة', 'send-review', {**ONWARD, 'walletId': '$walletId', 'amount': '$amount', 'note': '$note'}, main=True), 'page.amount != null'),
      params=GIVEN)


def prepare(shown, name, visible, receiver):
    """The check of the server for one way to name the receiver."""
    send = {'source.walletId': '@walletId', 'amount': '@amount', 'name': '$receiverName', 'acceptedCheckId': '$checkId', **receiver}
    return fetch('transfer.Prepare', send, show_=shown, rows=[('quote.charges', 'code', 'payer', 'amount')], hold=('quote.quoteId', 'check.checkId', 'check.result'),
                 texts=('quote.warnings',), ask=name, visible=visible)


SHOWN = [('check.correctName', 'The right name', 'الاسم الصحيح'), ('quote.amount', 'You send', 'ترسل', 'money'), ('quote.total', 'You pay in total', 'تدفع إجمالاً', 'money'),
         ('quote.received', 'The receiver gets', 'يستلم المستلم', 'money'), ('quote.rate.value', 'Rate', 'السعر'), ('quote.route', 'Way', 'المسار'),
         ('quote.arrivesTo', 'Arrives by', 'يصل قبل', 'date'), ('quote.expiresAt', 'Price holds until', 'السعر سار حتى', 'date')]

sheet('review', 'Review', 'مراجعة',
      field('To', 'إلى', 'params.masked'), text('receiverName', 'Name of the receiver', 'اسم المستلم'),
      prepare(SHOWN, ('Check a saved payee', 'تحقق من مستفيد محفوظ'), 'params.payeeId != ""', {'receiver.payeeId': '@payeeId'}),
      prepare(SHOWN, ('Check the phone number', 'تحقق من رقم الهاتف'), 'params.payeeId == "" && params.phone != ""', {'receiver.phone': '@phone'}),
      prepare(SHOWN, ('Check the wallet', 'تحقق من المحفظة'), 'params.payeeId == "" && params.walletNumber != ""', {'receiver.walletNumber': '@walletNumber'}),
      prepare(SHOWN, ('Check the bank account', 'تحقق من الحساب المصرفي'), 'params.payeeId == "" && params.accountNumber != ""', {'receiver.bankAccount.bankCode': '@bankCode', 'receiver.bankAccount.number': '@accountNumber'}),
      prepare(SHOWN, ('Check the scanned code', 'تحقق من الرمز الممسوح'), 'params.payeeId == "" && params.code != ""', {'receiver.code': '@code'}),
      column(table('page.result', RESULTS), visible=x('page.result != ""')),
      say('If money in another currency returns, the rate of that day applies.', 'إذا عاد مال بعملة أخرى يطبق سعر ذلك اليوم.'),
      agree('accepted', 'I have checked the receiver and accept the difference.', 'تحققت من المستلم وأقبل الاختلاف.'),
      say('If the price runs out, check again. Nothing you entered is lost.', 'إذا انتهت صلاحية السعر فتحقق مجدداً. لا يضيع شيء مما أدخلته.'),
      main=after(do('Send', 'أرسل', 'movement.Submit', {'quoteId': '$quoteId'}, main=True, to=('send-result', {'movementId': 'movement.movementId'})),
                 'page.quoteId != "" && (page.result == "TRANSFER_NAME_RESULT_MATCH" || page.accepted)'),
      params=(*GIVEN, 'walletId', 'amount:$?', 'note'))

sheet('result', 'Result', 'النتيجة',
      fetch('movement.Get', {'movementId': '@movementId'}, show_=[('details.movement.state', 'State', 'الحالة'), ('details.movement.reference', 'Reference', 'المرجع')]),
      say('A payment that is waiting will be sent shortly. If it is refused, ask support and do not send it again.', 'الدفعة المنتظرة سترسل قريباً. إذا رفضت فاسأل الدعم ولا ترسلها مجدداً.'),
      go('Contact support', 'تواصل مع الدعم', 'inbox-help'),
      main=go('Home', 'الرئيسية', 'home', main=True), params=('movementId',))

sheet('abroad', 'Send abroad', 'الإرسال إلى الخارج',
      listing('transfer.ListCorridors', 'corridors', 'country'),
      say('A country that is not in the list is closed at the moment.', 'البلد غير الموجود في القائمة مغلق حالياً.'),
      wallet(), text('country', 'Country', 'البلد'), text('method', 'Way to receive', 'طريقة الاستلام'), text('payeeId', 'Saved receiver', 'مستلم محفوظ'),
      text('receiverName', 'Name of the receiver', 'اسم المستلم'), text('purposeCode', 'Purpose', 'الغرض'), text('relationCode', 'Your relation', 'صلتك'),
      amount('amount', 'Amount', 'المبلغ'),
      fetch('transfer.Prepare', {'source.walletId': '$walletId', 'receiver.payeeId': '$payeeId', 'amount': '$amount', 'name': '$receiverName', 'abroad.country': '$country',
                                 'abroad.method': '$method', 'abroad.purposeCode': '$purposeCode', 'abroad.relationCode': '$relationCode'},
            show_=[s for s in SHOWN if s[0] != 'check.correctName'], rows=[('quote.charges', 'code', 'payer', 'amount')], hold=('quote.quoteId',), texts=('quote.warnings',),
            ask=('Show price and rate', 'أظهر السعر')),
      main=after(do('Send', 'أرسل', 'movement.Submit', {'quoteId': '$quoteId'}, main=True, to=('send-result', {'movementId': 'movement.movementId'})), 'page.quoteId != ""'))

sheet('schedules', 'Schedules', 'الجداول',
      listing('transfer.ListSchedules', 'schedules', 'nextDate', 'state', 'amount', to=('send-schedules', {'scheduleId': 'id', 'payeeId': 'payeeId', 'pauseReason': 'pauseReason'})),
      column(head('Why it is paused', 'سبب الإيقاف المؤقت'), show('params.pauseReason'), visible=x('params.pauseReason != ""')),
      do('Pause', 'أوقف مؤقتاً', 'transfer.PauseSchedule', {'scheduleId': '@scheduleId'}),
      do('Resume', 'استأنف', 'transfer.ResumeSchedule', {'scheduleId': '@scheduleId'}),
      do('End schedule', 'أنه الجدول', 'transfer.CancelSchedule', {'scheduleId': '@scheduleId'}),
      head('New schedule', 'جدول جديد'), wallet(), amount('amount', 'Amount', 'المبلغ'),
      pick('frequency', 'How often?', 'كم مرة؟', ('TRANSFER_FREQUENCY_ONCE', 'Once', 'مرة واحدة'), ('TRANSFER_FREQUENCY_WEEKLY', 'Every week', 'كل أسبوع'), ('TRANSFER_FREQUENCY_MONTHLY', 'Every month', 'كل شهر'), ('TRANSFER_FREQUENCY_YEARLY', 'Every year', 'كل سنة')),
      date('startDate', 'First day', 'اليوم الأول'), date('endDate', 'Last day', 'اليوم الأخير'),
      pick('nonBusinessDay', 'If the bank is closed that day', 'إذا كان المصرف مغلقاً ذلك اليوم', ('TRANSFER_DAY_RULE_BEFORE', 'The day before', 'اليوم السابق'), ('TRANSFER_DAY_RULE_AFTER', 'The day after', 'اليوم التالي')),
      main=do('Create schedule', 'أنشئ الجدول', 'transfer.CreateSchedule', {'source.walletId': '$walletId', 'payeeId': '@payeeId', 'amount': '$amount', 'frequency': '$frequency', 'startDate': '$startDate', 'endDate': '$endDate', 'nonBusinessDay': '$nonBusinessDay'}, main=True),
      params=('scheduleId', 'payeeId', 'pauseReason'))

sheet('requests', 'Requests', 'الطلبات',
      listing('transfer.ListRequests', 'requests', 'note', 'state', 'amount', to=('send-requests', {'requestId': 'id', 'note': 'note', 'dueDate': 'dueDate'}), send={'received': True}),
      field('Note', 'ملاحظة', 'params.note'), field('Due', 'الاستحقاق', 'params.dueDate'),
      say('Links and numbers in a note are only text here. Do not follow them if you do not know the sender.', 'الروابط والأرقام في الملاحظة نص فقط هنا. لا تتبعها إذا كنت لا تعرف المرسل.'),
      wallet(),
      fetch('transfer.AnswerRequest', {'requestId': '@requestId', 'answer': 'TRANSFER_ANSWER_PAY', 'source.walletId': '$walletId'},
            show_=[('quote.total', 'You pay in total', 'تدفع إجمالاً', 'money'), ('quote.expiresAt', 'Price holds until', 'السعر سار حتى', 'date')], hold=('quote.quoteId',), texts=('quote.warnings',),
            ask=('Look at the payment', 'اطلع على الدفعة')),
      do('Decline', 'ارفض', 'transfer.AnswerRequest', {'requestId': '@requestId', 'answer': 'TRANSFER_ANSWER_DECLINE'}),
      do('Decline and block sender', 'ارفض واحظر المرسل', 'transfer.AnswerRequest', {'requestId': '@requestId', 'answer': 'TRANSFER_ANSWER_DECLINE_AND_BLOCK'}),
      do('Remind', 'ذكر', 'transfer.RemindRequest', {'requestId': '@requestId'}), do('Take back my request', 'اسحب طلبي', 'transfer.CancelRequest', {'requestId': '@requestId'}),
      head('Ask for money', 'اطلب مالاً'), phone('phone', 'Phone number', 'رقم الهاتف'), amount('amount', 'Amount', 'المبلغ'), date('dueDate', 'Pay by', 'ادفع قبل'),
      do('Send request', 'أرسل الطلب', 'transfer.CreateRequest', {'walletId': '$walletId', 'payer.phone': '$phone', 'amount': '$amount', 'dueDate': '$dueDate'}),
      main=after(do('Pay', 'ادفع', 'movement.Submit', {'quoteId': '$quoteId'}, main=True, to=('send-result', {'movementId': 'movement.movementId'})), 'page.quoteId != ""'),
      params=('requestId', 'note', 'dueDate'))

sheet('recall', 'Ask for money back', 'طلب استرداد المال',
      say('Only the receiver or the other bank can agree. If they refuse or do not answer, open a case.', 'المستلم أو المصرف الآخر وحده يمكنه الموافقة. إذا رفض أو لم يجب فافتح حالة.'),
      listing('transfer.ListRecalls', 'recalls', 'answerDueAt', 'state', to=('send-recall', {'recallId': 'id', 'movementId': 'movementId'})),
      pick('reason', 'What happened?', 'ماذا حدث؟', ('wrong_receiver', 'Wrong receiver', 'مستلم خاطئ'), ('wrong_amount', 'Wrong amount', 'مبلغ خاطئ'), ('tricked', 'I was tricked', 'تعرضت للخداع')),
      do('Open a case', 'افتح حالة', 'transfer.EscalateRecall', {'recallId': '@recallId'}),
      main=do('Ask for it back', 'اطلب الاسترداد', 'transfer.RequestRecall', {'movementId': '@movementId', 'reason': '$reason'}, main=True),
      params=('recallId', 'movementId'))
