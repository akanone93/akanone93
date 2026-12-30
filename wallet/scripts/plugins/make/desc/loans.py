# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
"""Pages of the plugin loans."""

from dsl import *

plugin('loans')

sheet('home', 'My loans', 'قروضي',
      say('If a payment is late, ask for help here. It costs nothing to ask.', 'إذا تأخرت دفعة فاطلب المساعدة هنا. الطلب بلا تكلفة.'),
      listing('lending.ListLoans', 'entries', 'productCode', 'state', 'outstanding', to=('loans-loan', {'loanId': 'id', 'productCode': 'productCode', 'state': 'state', 'etag': 'etag'})),
      main=go('See loan products', 'عرض منتجات القروض', 'loans-product'))

sheet('product', 'Loan products', 'منتجات القروض',
      say('The bank works out the instalment and the cost. A product not offered here cannot be chosen.', 'يحسب البنك القسط والتكلفة. لا يمكن اختيار منتج غير متاح هنا.'),
      listing('lending.ListProducts', 'products', 'code', 'kind', 'amountMax', to=('loans-apply', {'productCode': 'code'})),
)

sheet('apply', 'Apply for a loan', 'طلب قرض',
      head('Data we use and why', 'البيانات التي نستخدمها ولماذا'),
      say('The bank reads your credit record and account history to decide. Without your agreement nothing is sent.', 'يقرأ البنك سجلك الائتماني وتاريخ حسابك ليقرر. دون موافقتك لا يرسل شيء.'),
      fetch('lending.StartApplication', {'productCode': '@productCode'}, ask=('Start the application', 'ابدأ الطلب'), show_=[('application.id', 'Application', 'الطلب'), ('application.etag', 'Version', 'النسخة')]),
      amount('amount', 'Amount', 'المبلغ'), number('term', 'Term', 'المدة'),
      do('Save', 'حفظ', 'lending.SaveStep', {'applicationId': '$id', 'etag': '$etag', 'amount': '$amount', 'term': '$term', 'step': 'amount'}, keep=('application.etag', 'application.id')),
      soon('Add a document', 'أضف مستنداً'), agree('dataUseConfirmed', 'I agree that the bank uses this data.', 'أوافق على استخدام البنك لهذه البيانات.'),
      main=do('Send application', 'إرسال الطلب', 'lending.SubmitApplication', {'applicationId': '$id', 'etag': '$etag', 'dataUseConfirmed': '$dataUseConfirmed'}, main=True),
      params=('productCode',))

sheet('offer', 'Your offer', 'عرضك',
      fetch('lending.OpenOffer', {'applicationId': '@applicationId'}, show_=[('offer.amount', 'Amount', 'المبلغ', 'money'), ('offer.paidOut', 'You receive', 'تستلم', 'money'), ('offer.totalCost', 'Total cost', 'التكلفة الإجمالية', 'money'), ('offer.yearlyCost.value', 'Yearly cost in percent', 'التكلفة السنوية بالمئة', 'int'), ('offer.penaltyTextCode', 'If you pay late', 'إذا تأخرت في الدفع'), ('offer.cancellationDays', 'Days to cancel', 'أيام الإلغاء', 'int'), ('offer.contractRef', 'Contract', 'العقد'), ('offer.contractHash', 'Contract mark', 'بصمة العقد')],
            rows=[('offer.instalments', 'dueDate', 'payDate', 'principal')]),
      main=do('Approve the loan', 'وافق على القرض', 'lending.AcceptOffer', {'applicationId': '@applicationId', 'contractHash': '$contractHash', 'amount': '$amount'}, main=True),
      params=('applicationId',))

sheet('status', 'Application progress', 'حالة الطلب',
      fetch('lending.GetApplication', {'applicationId': '@applicationId'}, show_=[('application.state', 'State', 'الحالة'), ('application.etag', 'Version', 'النسخة')]),
      go('See the offer', 'عرض العرض', 'loans-offer', {'applicationId': '@applicationId'}),
      do('Withdraw', 'سحب الطلب', 'lending.WithdrawApplication', {'applicationId': '@applicationId', 'etag': '$etag'}),
      main=do('Ask for a review', 'اطلب مراجعة', 'lending.RequestReview', {'applicationId': '@applicationId'}, main=True),
      params=('applicationId',))

sheet('loan', 'Loan', 'القرض',
      field('Product', 'المنتج', 'params.productCode'),
      fetch('lending.GetLoan', {'loanId': '@loanId'}, show_=[('loan.outstanding', 'Still to pay', 'المتبقي', 'money'), ('loan.daysLate', 'Days late', 'أيام التأخير', 'int')], rows=[('instalments', 'dueDate', 'payDate', 'outstanding')]),
      amount('amount', 'Other amount', 'مبلغ آخر'),
      do('Show what paying costs', 'اعرض تكلفة الدفع', 'lending.PrepareRepayment', {'loanId': '@loanId', 'amount': '$amount'}),
      text('sourceRef', 'Pay from', 'الدفع من'), switch('enabled', 'Automatic repayment', 'السداد التلقائي'),
      do('Save automatic repayment', 'حفظ السداد التلقائي', 'lending.SetAutoRepayment', {'loanId': '@loanId', 'enabled': '$enabled', 'sourceRef': '$sourceRef'}),
      do('Cancel the loan', 'إلغاء القرض', 'lending.CancelLoan', {'loanId': '@loanId'}),
      main=go('Get help', 'اطلب المساعدة', 'loans-help', {'loanId': '@loanId'}, main=True),
      params=('loanId', 'productCode', 'state', 'etag'))

sheet('help', 'Help with a loan', 'مساعدة في القرض',
      say('Tell us what happened. The bank answers with options and a date.', 'أخبرنا بما حدث. يجيب البنك بخيارات وموعد.'),
      text('reasonCode', 'What happened?', 'ماذا حدث؟'),
      text('hardshipId', 'Request number', 'رقم الطلب'), number('scheduleVersion', 'Option', 'الخيار'),
      do('Accept the option', 'قبول الخيار', 'lending.AcceptHardshipOption', {'loanId': '@loanId', 'hardshipId': '$hardshipId', 'scheduleVersion': '$scheduleVersion'}),
      main=do('Ask for help', 'اطلب المساعدة', 'lending.RequestHardship', {'loanId': '@loanId', 'reasonCode': '$reasonCode'}, main=True),
      params=('loanId',))

sheet('guarantee', 'Stand as guarantor', 'الكفالة',
      say('If the borrower does not pay, you may have to. You can say no. An old invitation cannot be answered.', 'إذا لم يدفع المقترض فقد تدفع أنت. يمكنك الرفض. الدعوة القديمة لا يمكن الرد عليها.'),
      fetch('lending.GetGuarantee', {'code': '@code'}, show_=[('borrowerName', 'Who asks', 'من يطلب'), ('amount', 'Loan', 'القرض', 'money'), ('totalToPay', 'Total to pay', 'إجمالي الدفع', 'money'), ('mostOwed', 'The most you may owe', 'أقصى ما قد تدفعه', 'money'), ('versionHash', 'Version', 'النسخة')]),
      do('Decline', 'رفض', 'lending.AnswerGuarantee', {'code': '@code', 'accept': False, 'versionHash': '$versionHash'}),
      main=do('Accept as guarantor', 'أقبل الكفالة', 'lending.AnswerGuarantee', {'code': '@code', 'accept': True, 'versionHash': '$versionHash'}, main=True),
      params=('code',))
