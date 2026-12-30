# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
"""Pages of the plugin merchant-tools."""

from dsl import *

plugin('merchant-tools')
GIVEN = ('merchantId', 'shopId', 'tillId', 'etag')


def m(**more):
    return {'merchantId': '@merchantId', **more}



sheet('accept', 'Take a payment', 'استلام دفعة',
      amount('amount', 'Amount', 'المبلغ'),
      node('QrCodeView', {'data': x('page.content'), 'semanticLabel': words('Code for the customer to scan', 'رمز ليمسحه العميل')}, testId='qr', visible=x('page.content != ""')),
      fetch('merchant.CreateDynamicCode', m(tillId='@tillId', amount='$amount'), show_=[('code.reference', 'Reference', 'المرجع'), ('code.expiresAt', 'Valid until', 'صالح حتى', 'date')], hold=('code.content',), ask=('Show a code', 'أظهر رمزاً')),
      code('payerCode', 'Code of the customer', 'رمز العميل'),
      do('Take the code of the customer', 'استخدم رمز العميل', 'merchant.RequestByCustomerCode', m(tillId='@tillId', payerCode='$payerCode', amount='$amount'), to=('merchant-tools-payments', {'paymentId': 'payment.id'})),
      do('Take a card', 'استلم ببطاقة', 'merchant.StartCardPayment', m(tillId='@tillId', amount='$amount'), to=('merchant-tools-payments', {'paymentId': 'payment.id'})),
      say('Not yet received. Hand over the goods only when the payment shows as received.', 'لم يستلم بعد. سلم البضاعة فقط عندما تظهر الدفعة كمستلمة.'),
      do('Open the shift', 'افتح الوردية', 'merchant.OpenShift', m(tillId='@tillId'), keep=('shift.id',)),
      count('cashEntered', 'Cash in the till', 'النقد في الصندوق'),
      after(do('Close the shift', 'أغلق الوردية', 'merchant.CloseShift', m(shiftId='$id', cashEntered='$cashEntered')), 'page.cashEnteredTyped && page.id != ""'),
      main=go('Payments', 'الدفعات', 'merchant-tools-payments', {'merchantId': '@merchantId'}), params=GIVEN)

sheet('payments', 'Payments', 'الدفعات',
      listing('merchant.ListPayments', 'payments', 'reference', 'state', 'amount', to=('merchant-tools-payments', {'merchantId': '@merchantId', 'paymentId': 'id'}), send=m()),
      fetch('merchant.GetPayment', m(paymentId='@paymentId'), show_=[('payment.state', 'State', 'الحالة'), ('payment.amount', 'Amount', 'المبلغ', 'money'), ('payment.fee', 'Fee', 'الرسوم', 'money'),
            ('payment.net', 'You receive', 'تستلم', 'money'), ('payment.refundedTotal', 'Given back', 'أعيد', 'money'), ('payment.finalAt', 'Paid at', 'وقت الدفع', 'date')]),
      text('receiptCode', 'Code on the receipt', 'الرمز على الإيصال'),
      do('Check a receipt', 'تحقق من إيصال', 'merchant.CheckReceipt', m(receiptCode='$receiptCode'), keep=('state',)),
      column(head('The receipt says', 'يقول الإيصال'), show('page.state'), visible=x('page.state != ""')),
      main=go('Refund', 'أعد المال', 'merchant-tools-refund', {'merchantId': '@merchantId', 'paymentId': '@paymentId'}, main=True), params=('merchantId', 'paymentId'))

sheet('refund', 'Refund', 'إعادة المال',
      amount('amount', 'Amount to give back', 'المبلغ المعاد'),
      pick('reasonCode', 'Why?', 'لماذا؟', ('returned', 'Goods came back', 'أعيدت البضاعة'), ('wrong_amount', 'Wrong amount', 'مبلغ خاطئ'), ('twice', 'Paid twice', 'دفع مرتين')),
      fetch('merchant.PrepareRefund', m(paymentId='@paymentId', amount='$amount', reasonCode='$reasonCode'),
            show_=[('refund.left', 'Can still be given back', 'يمكن إعادته', 'money'), ('refund.fromUnsettled', 'From open payments', 'من الدفعات المفتوحة', 'money'), ('refund.fromWallet', 'From the wallet', 'من المحفظة', 'money')],
            hold=('quoteId',), ask=('Check the refund', 'تحقق من الإعادة')),
      say('If there is not enough money for the refund, nothing is given back.', 'إذا لم يكن هناك مال كاف للإعادة فلا يعاد شيء.'),
      main=after(do('Give back', 'أعد', 'movement.Submit', {'quoteId': '$quoteId'}, main=True), 'page.quoteId != ""'), params=('merchantId', 'paymentId'))

sheet('links', 'Payment links', 'روابط الدفع',
      listing('merchant.ListLinks', 'links', 'description', 'state', 'amount', to=('merchant-tools-links', {'merchantId': '@merchantId', 'shopId': '@shopId', 'linkId': 'id'}), send=m()),
      do('End this link', 'أنه هذا الرابط', 'merchant.CancelLink', m(linkId='@linkId')),
      amount('amount', 'Amount', 'المبلغ'), text('details', 'What is it for?', 'ما الغرض منه؟'), number('uses', 'How often can it be paid?', 'كم مرة يمكن دفعه؟'),
      do('New link', 'رابط جديد', 'merchant.CreateLink', m(shopId='@shopId', kind='MERCHANT_LINK_KIND_MANUAL', uses='$uses', amount='$amount', description='$details'), keep=('link.address',)),
      column(head('Address to share', 'العنوان للمشاركة'), show('page.address'), visible=x('page.address != ""')),
      params=('merchantId', 'shopId', 'linkId'))

sheet('tills', 'Shops and tills', 'المتاجر والصناديق',
      fetch('merchant.GetMerchant', m(), rows=[('shops', 'name', 'addressText', None, ('merchant-tools-tills', {'merchantId': '@merchantId', 'shopId': 'id'})),
            ('tills', 'number', None, None, ('merchant-tools-tills', {'merchantId': '@merchantId', 'shopId': 'shopId', 'tillId': 'id'})), ('persons', 'partyId', 'role', None, ('merchant-tools-tills', {'merchantId': '@merchantId', 'shopId': 'shopId', 'partyId': 'partyId'}))]),
      do('Add a till', 'أضف صندوقاً', 'merchant.AddTill', m(shopId='@shopId')),
      do('Get the poster', 'احصل على الملصق', 'merchant.GetPoster', m(tillId='@tillId')),
      do('Replace the code', 'استبدل الرمز', 'merchant.ReplaceCode', m(tillId='@tillId')),
      do('Close the till', 'أغلق الصندوق', 'merchant.UpdateTill', m(tillId='@tillId', active=False)),
      head('New shop', 'متجر جديد'), text('shopName', 'Name of the shop', 'اسم المتجر'), text('shopAddress', 'Address', 'العنوان'),
      do('Add a shop', 'أضف متجراً', 'merchant.AddShop', m(name='$shopName', addressText='$shopAddress')),
      head('Cashiers', 'أمناء الصندوق'), text('partyId', 'Person', 'الشخص'), amount('limitPayment', 'Refund at most', 'إعادة على الأكثر'), amount('limitDay', 'Refund at most in a day', 'إعادة على الأكثر في اليوم'),
      do('Remove this person', 'أزل هذا الشخص', 'merchant.RemoveAccess', m(shopId='@shopId', partyId='@partyId')),
      main=do('Add a cashier', 'أضف أمين صندوق', 'merchant.AddCashier', m(shopId='@shopId', partyId='$partyId', role='MERCHANT_ROLE_CASHIER', refundLimit='$limitPayment', refundDayLimit='$limitDay'), main=True),
      params=('merchantId', 'shopId', 'tillId', 'partyId'))

sheet('settlement', 'Payouts', 'التحويلات',
      fetch('merchant.GetSettlement', m(), show_=[('reserve', 'Kept as a reserve', 'محجوز كاحتياطي', 'money'), ('held', 'Held back', 'موقوف', 'money')],
            rows=[('batches', 'businessDate', 'state', 'payout', ('merchant-tools-settlement', {'merchantId': '@merchantId', 'batchId': 'batchId'}))]),
      fetch('merchant.GetSettlement', m(batchId='@batchId'), rows=[('lines', 'reference', 'orderReference', 'net')], ask=('Show the payments of this day', 'أظهر دفعات هذا اليوم')),
      say('If a payout is held, a message says why and what to do.', 'إذا أوقف تحويل تخبرك رسالة بالسبب وما يجب فعله.'), params=('merchantId', 'batchId'))

sheet('reports', 'Reports', 'التقارير',
      pick('group', 'Show by', 'اعرض حسب', ('MERCHANT_REPORT_GROUP_DAY', 'Day', 'اليوم'), ('MERCHANT_REPORT_GROUP_SHIFT', 'Shift', 'الوردية'), ('MERCHANT_REPORT_GROUP_MONTH', 'Month', 'الشهر'), ('MERCHANT_REPORT_GROUP_TILL', 'Till', 'الصندوق')),
      date('fromDate', 'From', 'من'), date('toDate', 'To', 'إلى'),
      fetch('merchant.GetReport', m(group='$group', fromDate='$fromDate', toDate='$toDate'), show_=[('total.gross', 'Sold', 'المبيعات', 'money'), ('total.fees', 'Fees', 'الرسوم', 'money'), ('total.refunds', 'Given back', 'أعيد', 'money'), ('total.net', 'You receive', 'تستلم', 'money')],
            rows=[('rows', 'key', None, 'gross')], ask=('Show', 'أظهر')),
      main=do('Make a file', 'أنشئ ملفاً', 'merchant.GetReport', m(group='$group', fromDate='$fromDate', toDate='$toDate', asFile=True), main=True), params=('merchantId',))

sheet('disputes', 'Disputes', 'النزاعات',
      say('Answer before the date. After it the money goes back to the customer.', 'أجب قبل التاريخ. بعده يعود المال إلى العميل.'),
      listing('merchant.ListDisputes', 'disputes', 'deadlineAt', 'state', 'amount', to=('merchant-tools-disputes', {'merchantId': '@merchantId', 'noticeId': 'id', 'reason': 'reasonCode'}), send=m()),
      field('Reason', 'السبب', 'params.reason'), soon('Add a file', 'أضف ملفاً'), text('fileId', 'File', 'الملف'),
      do('The customer is right', 'العميل على حق', 'merchant.AcceptDispute', m(noticeId='@noticeId')),
      main=do('Send my proof', 'أرسل دليلي', 'merchant.SubmitEvidence', m(noticeId='@noticeId', evidence='$fileId'), main=True), params=('merchantId', 'noticeId', 'reason'))

sheet('apply', 'Become a merchant', 'كن تاجراً',
      fetch('merchant.GetMerchant', m(), show_=[('merchant.state', 'State', 'الحالة'), ('merchant.publicName', 'Name for customers', 'الاسم للعملاء'), ('merchant.reasonCode', 'Reason', 'السبب')], hold=('merchant.contractRef', 'merchant.contractVersion')),
      pick('kind', 'What are you?', 'ما أنت؟', ('MERCHANT_KIND_MICRO', 'A small stall or shop', 'كشك أو متجر صغير'), ('MERCHANT_KIND_SOLE_TRADER', 'A trader with a licence', 'تاجر برخصة'), ('MERCHANT_KIND_COMPANY', 'A company', 'شركة')),
      text('publicNameForm', 'Name for customers', 'الاسم للعملاء'), text('shopName', 'Name of the shop', 'اسم المتجر'), text('shopAddress', 'Address', 'العنوان'), text('category', 'What do you sell?', 'ماذا تبيع؟'),
      say('Read the contract before you accept it. It shows every fee.', 'اقرأ العقد قبل قبوله. فيه كل الرسوم.'),
      agree('agreed', 'I have read the contract and accept it.', 'قرأت العقد وأقبله.'),
      after(do('Accept the contract', 'اقبل العقد', 'merchant.AcceptContract', m(etag='@etag', documentRef='$contractRef', version='$contractVersion')), 'page.agreed && page.contractRef != ""'),
      main=do('Apply', 'قدم الطلب', 'merchant.Apply', {'kind': '$kind', 'category': '$category', 'publicName': '$publicNameForm', 'shopName': '$shopName', 'addressText': '$shopAddress'}, main=True), params=('merchantId', 'etag'))
