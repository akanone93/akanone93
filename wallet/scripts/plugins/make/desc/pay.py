# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
"""Pages of the plugin pay."""

from dsl import *

plugin('pay')
QUOTE = [('quote.amount', 'Amount', 'المبلغ', 'money'), ('quote.total', 'You pay in total', 'تدفع إجمالاً', 'money'), ('quote.expiresAt', 'Price holds until', 'السعر سار حتى', 'date')]


def wallet():
    return text('walletId', 'Pay from', 'الدفع من')


def submit():
    return after(do('Pay', 'ادفع', 'movement.Submit', {'quoteId': '$quoteId'}, main=True, to=('pay-result', {'movementId': 'movement.movementId'})), 'page.quoteId != ""')


sheet('home', 'Pay', 'دفع',
      listing('payment.ListPurchases', 'purchases', 'targetMasked', 'state', 'amount', to=('pay-result', {'movementId': 'movementId', 'purchaseId': 'purchaseId'})),
      go('Bills', 'الفواتير', 'pay-billers'), go('Saved billers', 'المفوترون المحفوظون', 'pay-saved'), go('Airtime and data', 'رصيد وبيانات', 'pay-airtime'),
      go('Automatic debits', 'الخصم التلقائي', 'pay-debits'), go('Show my code', 'أظهر رمزي', 'pay-mycode'),
      go('Pay with a card', 'ادفع ببطاقة', 'cards-list'),
      main=go('Scan', 'امسح', 'pay-scan', main=True))

sheet('billers', 'Billers', 'المفوترون',
      say('If a biller has a disturbance, a payment can take longer.', 'إذا كان لدى مفوتر عطل فقد تستغرق الدفعة وقتاً أطول.'),
      text('query', 'Search', 'بحث'), text('category', 'Category', 'الفئة'),
      listing('payment.ListBillers', 'billers', 'billerId', 'state', to=('pay-bill', {'billerId': 'billerId'}), send={'query': '$query', 'category': '$category'}))

sheet('bill', 'Bill', 'فاتورة',
      fetch('payment.GetBill', {'billerId': '@billerId', 'values[].key': '$fieldKey', 'values[].value': '$reference'},
            show_=[('bill.customerNameMasked', 'Name', 'الاسم'), ('bill.amountDue', 'Amount due', 'المبلغ المستحق', 'money'), ('bill.dueDate', 'Due', 'الاستحقاق'), ('bill.expiresAt', 'Valid until', 'صالح حتى', 'date')],
            hold=('bill.lookupId',), ask=('Check', 'تحقق')),
      pick('fieldKey', 'What do you have?', 'ماذا لديك؟', ('customer_number', 'Customer number', 'رقم العميل'), ('bill_number', 'Bill number', 'رقم الفاتورة'), ('student_number', 'Student number', 'رقم الطالب')),
      text('reference', 'Number', 'الرقم'),
      say('If the number is not known or nothing is due, nothing is paid. If the biller does not answer, try later.', 'إذا كان الرقم غير معروف أو لا شيء مستحق فلا يدفع شيء. إذا لم يجب المفوتر فحاول لاحقاً.'),
      amount('amount', 'Amount', 'المبلغ'),
      do('This is not my bill', 'هذه ليست فاتورتي', 'payment.ReportBillMismatch', {'lookupId': '$lookupId', 'wrong': 'PAYMENT_MISMATCH_NAME'}),
      main=after(go('Review', 'مراجعة', 'pay-review', {'lookupId': '$lookupId', 'amount': '$amount'}, main=True), 'page.lookupId != ""'),
      params=('billerId',))

sheet('review', 'Review', 'مراجعة',
      wallet(), agree('confirmed', 'The name on the bill is right.', 'الاسم على الفاتورة صحيح.'),
      fetch('payment.PrepareBill', {'lookupId': '@lookupId', 'source.walletId': '$walletId', 'amount': '@amount', 'nameConfirmed': '$confirmed'},
            show_=QUOTE, rows=[('quote.charges', 'code', 'payer', 'amount')], hold=('quote.quoteId', 'purchaseId'), texts=('quote.warnings',), ask=('Show price', 'أظهر السعر')),
      say('If this bill is already being paid, you see that payment and pay nothing twice.', 'إذا كانت هذه الفاتورة قيد الدفع ترى تلك الدفعة ولا تدفع مرتين.'),
      main=submit(), params=('lookupId', 'amount:$?'))

sheet('result', 'Result', 'النتيجة',
      fetch('movement.Get', {'movementId': '@movementId'}, show_=[('details.movement.state', 'State', 'الحالة'), ('details.movement.reference', 'Reference', 'المرجع')]),
      say('A payment that is waiting will be sent shortly. If it is refused, ask support and do not send it again.', 'الدفعة المنتظرة سترسل قريباً. إذا رفضت فاسأل الدعم ولا ترسلها مجدداً.'),
      say('While it says pending, nothing must be paid a second time. The answer can take a few minutes.', 'ما دامت الحالة معلقة فلا يجب دفع شيء مرة ثانية. قد يستغرق الرد بضع دقائق.'),
      fetch('payment.GetToken', {'purchaseId': '@purchaseId'}, show_=[('state', 'Meter code', 'رمز العداد'), ('token', 'Your code', 'رمزك'), ('units', 'Units', 'الوحدات')], rows=[('deductions', 'code', None, 'amount')], ask=('Show the meter code', 'أظهر رمز العداد')),
      do('Send the code as a message', 'أرسل الرمز كرسالة', 'payment.SendToken', {'purchaseId': '@purchaseId'}),
      go('Contact support', 'تواصل مع الدعم', 'inbox-help'),
      main=go('Home', 'الرئيسية', 'home', main=True), params=('movementId', 'purchaseId'), state_route='pay-home')

sheet('saved', 'Saved billers', 'المفوترون المحفوظون',
      listing('payment.ListSavedBillers', 'billers', 'nickname', 'referenceMasked', to=('pay-saved', {'savedId': 'savedId', 'runId': 'autoPay.nextRunId', 'day': 'autoPay.nextRunDate', 'state': 'autoPay.state'})),
      column(field('Automatic payment', 'الدفع التلقائي', 'params.state'), field('Next payment', 'الدفعة التالية', 'params.day'), visible=x('params.runId != ""')),
      do('Skip the next payment', 'تخط الدفعة التالية', 'payment.SkipAutoPay', {'runId': '@runId'}),
      do('Pause', 'أوقف مؤقتاً', 'payment.PauseAutoPay', {'savedId': '@savedId'}), do('Resume', 'استأنف', 'payment.ResumeAutoPay', {'savedId': '@savedId'}),
      do('End automatic payment', 'أنه الدفع التلقائي', 'payment.CancelAutoPay', {'savedId': '@savedId'}), do('Remove biller', 'أزل المفوتر', 'payment.RemoveBiller', {'savedId': '@savedId'}),
      wallet(), amount('amount', 'Pay at most', 'ادفع على الأكثر'),
      main=do('Pay automatically', 'ادفع تلقائياً', 'payment.SetAutoPay', {'savedId': '@savedId', 'source.walletId': '$walletId', 'amountLimit': '$amount'}, main=True),
      params=('savedId', 'runId', 'day', 'state'))

sheet('airtime', 'Airtime and data', 'رصيد وبيانات',
      wallet(), phone('phone', 'Phone number', 'رقم الهاتف'), amount('amount', 'Amount', 'المبلغ'), text('productId', 'Bundle', 'الباقة'),
      agree('confirmed', 'Airtime sent to a wrong number cannot be taken back.', 'الرصيد المرسل إلى رقم خاطئ لا يمكن استرداده.'),
      fetch('payment.PrepareAirtime', {'source.walletId': '$walletId', 'number': '$phone', 'amount': '$amount', 'productId': '$productId', 'irreversibleConfirmed': '$confirmed'},
            show_=[('operatorCode', 'Operator', 'المشغل'), *QUOTE], hold=('quote.quoteId', 'purchaseId'), texts=('quote.warnings',), ask=('Show price', 'أظهر السعر')),
      say('If no operator is found, check the number.', 'إذا لم يعثر على مشغل فتحقق من الرقم.'),
      main=submit())

sheet('scan', 'Pay a shop', 'الدفع لمتجر',
      scanner('code', 'Scan the code of the shop', 'امسح رمز المتجر'),
      text('till', 'Or type the number of the till', 'أو اكتب رقم الصندوق'), wallet(), amount('amount', 'Amount', 'المبلغ'), amount('tip', 'Tip', 'إكرامية'), text('note', 'Note', 'ملاحظة'),
      *[fetch('payment.PrepareMerchant', {'source.walletId': '$walletId', 'code': '$' + given, 'amount': '$amount', 'tip': '$tip', 'nameConfirmed': '$confirmed', 'note': '$note'},
              show_=[('merchantName', 'Shop', 'المتجر'), ('shopName', 'Branch', 'الفرع'), ('category', 'Category', 'الفئة'), ('verified', 'Checked by the bank', 'تحقق منه المصرف', 'bool'), *QUOTE],
              hold=('quote.quoteId', 'purchaseId'), texts=('quote.warnings', 'warnings'), ask=name) for given, name in
        (('code', ('Use the scanned code', 'استخدم الرمز الممسوح')), ('till', ('Use the number of the till', 'استخدم رقم الصندوق')))],
      agree('confirmed', 'This is the shop I want to pay.', 'هذا هو المتجر الذي أريد أن أدفع له.'),
      say('A code with a web address is never opened. The code of a person belongs to Send.', 'الرمز الذي يحوي عنوان موقع لا يفتح أبداً. رمز الشخص مكانه صفحة الإرسال.'),
      go('Send to a person', 'أرسل إلى شخص', 'send-receiver'),
      main=submit())

sheet('debits', 'Automatic debits', 'الخصم التلقائي',
      say('Only payees that you allow can charge your account. If this is off, all are refused.', 'فقط من تسمح لهم يمكنهم الخصم من حسابك. إذا كان هذا متوقفاً يرفض الجميع.'),
      listing('payment.ListDebits', 'payees', 'name', 'state', to=('pay-debits', {'payeeId': 'payeeId', 'mandateId': 'mandateId'})),
      fetch('payment.ListDebits', rows=[('debits', 'payeeName', 'day', 'amount', ('pay-debits', {'debitId': 'debitId'}))]),
      do('Block this payee', 'احظر هذا الجهة', 'payment.BlockDebits', {'payeeId': '@payeeId', 'mode': 'PAYMENT_DEBIT_MODE_OFF'}),
      do('Refuse the new payee', 'ارفض الجهة الجديدة', 'payment.AnswerDebitMandate', {'mandateId': '@mandateId', 'accept': False}),
      do('Accept the new payee', 'اقبل الجهة الجديدة', 'payment.AnswerDebitMandate', {'mandateId': '@mandateId', 'accept': True}),
      do('Take this debit back', 'استرد هذا الخصم', 'payment.ReclaimDebit', {'debitId': '@debitId'}),
      main=do('Allow this payee', 'اسمح لهذه الجهة', 'payment.AllowDebits', {'payeeId': '@payeeId', 'mode': 'PAYMENT_DEBIT_MODE_NAMED_ONLY'}, main=True),
      params=('payeeId', 'mandateId', 'debitId'))

sheet('mycode', 'My code', 'رمزي',
      say('The code is made online for one amount and is never kept. It disappears when its time is over or the phone is locked.', 'ينشأ الرمز عبر الاتصال لمبلغ واحد ولا يحفظ أبداً. يختفي عند انتهاء وقته أو قفل الهاتف.'),
      main=go('Make a code', 'أنشئ رمزاً', 'payer-code', main=True))
