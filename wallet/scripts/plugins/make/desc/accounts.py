# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
"""Pages of the plugin accounts."""

from dsl import *

plugin('accounts')
STATUS = [('ACCOUNT_STATUS_ACTIVE', 'Active', 'نشط'), ('ACCOUNT_STATUS_LIMITED', 'Limited', 'مقيد'),
          ('ACCOUNT_STATUS_REMOVED', 'Removed', 'مزال')]

sheet('list', 'Accounts', 'الحسابات',
      say('If a source is down, the last known values stay with their time.', 'إذا تعطل مصدر تبقى آخر القيم المعروفة مع وقتها.'),
      listing('account.List', 'accounts', 'nickname', 'maskedNumber', 'reading.booked',
              to=('accounts-detail', {'accountId': 'id', 'status': 'status', 'maskedNumber': 'maskedNumber'})),
      main=go('Link a bank account', 'اربط حساباً مصرفياً', 'accounts-link'))

sheet('detail', 'Account', 'الحساب',
      node('MaskedText', {'value': x('params.maskedNumber'), 'visibleDigits': 4}, semantics={'label': words('Account number', 'رقم الحساب')}),
      table('params.status', STATUS),
      fetch('account.Get', {'accountId': '@accountId'},
            show_=[('account.reading.available', 'Available', 'المتاح', 'money'), ('account.reading.booked', 'Booked', 'المقيد', 'money'),
                   ('account.reading.asOf', 'As of', 'حتى', 'date'), ('account.notPayableReason', 'Why it cannot pay', 'لماذا لا يمكن الدفع منه')],
            rows=[('holds', 'reasonCode', 'endsAt', 'amount')]),
      say('A hold keeps an amount for a payment that is not finished. It ends by itself.', 'الحجز يبقي مبلغاً لدفعة لم تنته. وينتهي من تلقاء نفسه.'),
      listing('account.ListEntries', 'entries', 'counterpartyName', 'state', 'amount', to=('accounts-entry', {'entryId': 'id', 'movementId': 'movementId'}), send={'accountId': '@accountId'}),
      go('Statements', 'الكشوف', 'accounts-statements', {'accountId': '@accountId'}),
      main=go('Share details', 'شارك التفاصيل', 'accounts-share', {'accountId': '@accountId'}, main=True),
      params=('accountId', 'status', 'maskedNumber'))

sheet('entry', 'Movement', 'العملية',
      fetch('account.GetEntry', {'entryId': '@entryId'},
            show_=[('entry.amount', 'Amount', 'المبلغ', 'money'), ('entry.fee', 'Fee', 'الرسوم', 'money'), ('entry.tax', 'Tax', 'الضريبة', 'money'),
                   ('entry.counterpartyName', 'With', 'مع'), ('entry.state', 'State', 'الحالة'), ('entry.bookedAt', 'Booked at', 'وقت القيد', 'date'),
                   ('movementReference', 'Reference', 'المرجع')],
            rows=[('timeline', 'state', 'reachedAt', None)]),
      say('A payment that is in progress is neither done nor lost. Do not send it again.', 'الدفعة الجارية لم تتم ولم تضع. لا ترسلها مرة أخرى.'),
      text('note', 'Your note', 'ملاحظتك'),
      do('Save note', 'احفظ الملاحظة', 'account.SetNote', {'entryId': '@entryId', 'note': '$note'}),
      go('Something is wrong', 'هناك خطأ ما', 'inbox-help'),
      main=do('Get the receipt', 'احصل على الإيصال', 'account.GetReceipt', {'movementId': '@movementId', 'format': 'ACCOUNT_FORMAT_PDF'}, main=True),
      params=('entryId', 'movementId'))

sheet('statements', 'Statements', 'الكشوف',
      say('A large statement takes a while. You get a message when it is ready.', 'الكشف الكبير يستغرق وقتاً. تصلك رسالة عندما يجهز.'),
      listing('account.ListDocuments', 'documents', 'kind', 'state', send={'accountId': '@accountId'}),
      date('fromDate', 'From', 'من'), date('toDate', 'To', 'إلى'),
      pick('format', 'Form', 'الشكل', ('ACCOUNT_FORMAT_PDF', 'Document', 'مستند'), ('ACCOUNT_FORMAT_CSV', 'Table', 'جدول')),
      fetch('account.PrepareDocument', {'accountId': '@accountId', 'kind': 'ACCOUNT_DOCUMENT_KIND_BALANCE_CERTIFICATE'},
            show_=[('fee', 'Fee', 'الرسوم', 'money'), ('quoteExpiresAt', 'Price holds until', 'السعر سار حتى', 'date')], hold=('quoteId',),
            ask=('Price of a certificate', 'سعر الشهادة')),
      after(do('Pay the fee', 'ادفع الرسوم', 'movement.Submit', {'quoteId': '$quoteId'}), 'page.quoteId != ""'),
      main=do('Request', 'اطلب', 'account.RequestStatement', {'accountId': '@accountId', 'fromDate': '$fromDate', 'toDate': '$toDate', 'format': '$format'}, main=True),
      params=('accountId',))

sheet('link', 'Link a bank account', 'ربط حساب مصرفي',
      say('Only an account in your own name can be linked.', 'يمكن ربط حساب باسمك فقط.'),
      listing('account.ListBankAccounts', 'accounts', 'maskedNumber', 'currency'),
      text('accountNumber', 'Account number', 'رقم الحساب'),
      main=do('Link', 'اربط', 'account.LinkBankAccount', {'accountNumber': '$accountNumber'}, main=True))

sheet('share', 'Share details', 'مشاركة التفاصيل',
      say('Share this only with people who want to pay you. Nobody can take money with it.', 'شارك هذا فقط مع من يريد أن يدفع لك. لا يمكن لأحد أن يأخذ مالاً به.'),
      amount('amount', 'Amount, if you want one', 'المبلغ إن أردت'),
      node('QrCodeView', {'data': x('page.receiveCode'), 'semanticLabel': words('Code to receive money', 'رمز لاستلام المال')}, testId='qr', visible=x('page.receiveCode != ""')),
      fetch('account.Share', {'accountId': '@accountId', 'amount': '$amount'}, show_=[('holderName', 'Name', 'الاسم'), ('number', 'Number', 'الرقم')],
            hold=('receiveCode',), ask=('Show details', 'أظهر التفاصيل')),
      params=('accountId',))
