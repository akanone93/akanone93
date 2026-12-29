# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
"""Pages of the plugin agent-tools."""

from dsl import *

plugin('agent-tools')
sheet('register', 'Register a customer', 'تسجيل عميل',
      say('After sending, hand the phone to the customer. You will see only the state. Your daily limit applies.', 'بعد الإرسال سلم الهاتف للعميل. سترى الحالة فقط. ينطبق حدك اليومي.'),
      phone('phone', 'Customer phone', 'هاتف العميل'), soon('Take photos', 'التقط الصور', 'x-faceCapture'), soon('Signature', 'التوقيع'),
      main=do('Send', 'إرسال', 'onboarding.Start', {'phone': '$phone'}, main=True, keep=('nextStep',)))

WHERE = ('The position of the phone is needed. Without it this is refused.', 'موقع الهاتف مطلوب. دونه يرفض الطلب.')

sheet('home', 'Agent', 'الوكيل',
      text('outletId', 'Outlet', 'المنفذ'),
      fetch('agent.GetFloat', {'outletId': '$outletId'}, ask=('Show float', 'اعرض الرصيد'), show_=[('balance', 'Float balance', 'رصيد السيولة', 'money'), ('threshold', 'Low below', 'منخفض تحت', 'money'), ('asOf', 'As of', 'حتى', 'date')]),
      go('Take cash', 'استلام النقد', 'agent-tools-cash-in'), go('Pay out cash', 'صرف النقد', 'agent-tools-cash-out'), go('Help a customer', 'مساعدة عميل', 'agent-tools-assist'),
      go('Float', 'السيولة', 'agent-tools-float'), go('Commission', 'العمولة', 'agent-tools-commission'), go('Team', 'الفريق', 'agent-tools-team'), go('Become an agent', 'كن وكيلاً', 'agent-tools-apply'),
      main=go('Shift', 'المناوبة', 'agent-tools-shift', main=True))

sheet('cash-in', 'Take cash', 'استلام النقد',
      text('outletId', 'Outlet', 'المنفذ'), phone('customerPhone', 'Customer phone', 'هاتف العميل'), amount('amount', 'Amount', 'المبلغ'),
      say('Do not give or take cash before the phone says the payment is done.', 'لا تسلم ولا تستلم نقداً قبل أن يؤكد الهاتف تمام العملية.'), say(*WHERE),
      main=do('Check the deposit', 'تحقق من الإيداع', 'agent.PrepareCashIn', {'outletId': '$outletId', 'customerPhone': '$customerPhone', 'amount': '$amount'}, main=True))

sheet('cash-out', 'Pay out cash', 'صرف النقد',
      text('outletId', 'Outlet', 'المنفذ'), phone('customerPhone', 'Customer phone', 'هاتف العميل'), code('payerCode', 'Code of the customer', 'رمز العميل'), amount('amount', 'Amount', 'المبلغ'),
      say('Wait for the customer. If the result is unknown or disputed, keep the cash.', 'انتظر العميل. إذا كانت النتيجة مجهولة أو متنازعاً عليها فأبق النقد.'), say(*WHERE),
      text('movementId', 'Payment', 'الدفعة'), switch('identityCompared', 'I compared the identity', 'قارنت الهوية'),
      do('Confirm hand-over', 'أكد التسليم', 'agent.ConfirmHandover', {'movementId': '$movementId', 'outletId': '$outletId', 'identityCompared': '$identityCompared'}),
      main=do('Check the withdrawal', 'تحقق من السحب', 'agent.PrepareCashOut', {'outletId': '$outletId', 'customerPhone': '$customerPhone', 'payerCode': '$payerCode', 'amount': '$amount'}, main=True))

sheet('assist', 'Help a customer', 'مساعدة عميل',
      text('outletId', 'Outlet', 'المنفذ'), phone('customerPhone', 'Customer phone', 'هاتف العميل'), code('payerCode', 'Code of the customer', 'رمز العميل'),
      text('envelopeNumber', 'Envelope number', 'رقم المظروف'), say(*WHERE),
      do('Hand out a card', 'سلم بطاقة', 'agent.RecordCardHandout', {'outletId': '$outletId', 'envelopeNumber': '$envelopeNumber', 'customerPhone': '$customerPhone', 'payerCode': '$payerCode'}),
      go('Register a customer', 'سجل عميلاً', 'agent-tools-register'),
      say('Without internet the customer dials the short number of the service and picks a line of the menu.', 'بلا إنترنت يطلب العميل الرقم القصير للخدمة ويختار سطراً من القائمة.'),
      main=do('Send balance to customer', 'أرسل الرصيد للعميل', 'agent.PrintBalance', {'outletId': '$outletId', 'customerPhone': '$customerPhone', 'payerCode': '$payerCode'}, main=True))

sheet('float', 'Float', 'السيولة',
      text('outletId', 'Outlet', 'المنفذ'), text('kind', 'Kind of request', 'نوع الطلب'), amount('amount', 'Amount', 'المبلغ'), text('toOutletId', 'Other outlet', 'منفذ آخر'), text('requestId', 'Request', 'الطلب'),
      do('Move float', 'انقل السيولة', 'agent.PrepareFloatTransfer', {'outletId': '$outletId', 'toOutletId': '$toOutletId', 'amount': '$amount'}),
      do('Take float out', 'اسحب السيولة', 'agent.PrepareFloatWithdrawal', {'outletId': '$outletId', 'amount': '$amount'}),
      do('Accept request', 'اقبل الطلب', 'agent.AcceptRequest', {'requestId': '$requestId', 'outletId': '$outletId'}),
      do('Cash received', 'استلمت النقد', 'agent.ConfirmCash', {'requestId': '$requestId'}),
      do('Cancel request', 'ألغ الطلب', 'agent.CancelRequest', {'requestId': '$requestId'}),
      main=do('Ask for float', 'اطلب سيولة', 'agent.RequestFloat', {'outletId': '$outletId', 'kind': '$kind', 'amount': '$amount'}, main=True))

sheet('commission', 'Commission', 'العمولة',
      text('agentId', 'Agent', 'الوكيل'),
      fetch('agent.GetCommission', {'agentId': '$agentId'}, ask=('Show', 'اعرض'), rows=[('items', 'outletId', 'state', 'net')]),
      text('period', 'Month', 'الشهر'),
      main=do('Get statement', 'اطلب الكشف', 'agent.GetStatement', {'agentId': '$agentId', 'period': '$period'}, main=True))

sheet('shift', 'Shift', 'المناوبة',
      text('outletId', 'Outlet', 'المنفذ'), count('openingCount', 'Cash at the start', 'النقد في البداية'), say(*WHERE),
      text('shiftId', 'Shift', 'المناوبة'), count('closingCount', 'Cash at the end', 'النقد في النهاية'), text('businessDate', 'Day', 'اليوم'),
      after(do('Close shift', 'أغلق المناوبة', 'agent.CloseShift', {'shiftId': '$shiftId', 'closingCount': '$closingCount'}), 'page.closingCountTyped'),
      do('Close the day', 'أغلق اليوم', 'agent.CloseDay', {'outletId': '$outletId', 'businessDate': '$businessDate'}),
      main=after(do('Open shift', 'افتح المناوبة', 'agent.OpenShift', {'outletId': '$outletId', 'openingCount': '$openingCount'}, main=True, keep=('shift.shiftId',)), 'page.openingCountTyped'))

sheet('team', 'Team', 'الفريق',
      text('outletId', 'Outlet', 'المنفذ'), text('partyId', 'Person', 'الشخص'), amount('limitPerService', 'Limit per service', 'حد كل خدمة'), amount('limitPerDay', 'Limit per day', 'حد اليوم'),
      do('Remove helper', 'أزل المساعد', 'agent.RemoveAssistant', {'outletId': '$outletId', 'partyId': '$partyId'}),
      main=do('Add helper', 'أضف مساعداً', 'agent.AddAssistant', {'outletId': '$outletId', 'partyId': '$partyId', 'limitPerService': '$limitPerService', 'limitPerDay': '$limitPerDay'}, main=True))

sheet('apply', 'Become an agent', 'كن وكيلاً',
      text('classCode', 'Kind of agent', 'نوع الوكيل'), switch('servesAnotherInstitution', 'I also serve another institution', 'أخدم مؤسسة أخرى أيضاً'),
      say('Your application is checked. The training must be passed before you work.', 'يراجع طلبك. يجب اجتياز التدريب قبل العمل.'),
      fetch('agent.GetTraining', ask=('Show training', 'اعرض التدريب'), show_=[('courseVersion', 'Course', 'الدورة'), ('passedAt', 'Passed', 'اجتزت', 'date')]),
      main=do('Apply', 'قدم الطلب', 'agent.Apply', {'classCode': '$classCode', 'servesAnotherInstitution': '$servesAnotherInstitution'}, main=True))

plugin('home')
sheet('agents', 'Find an agent', 'ابحث عن وكيل',
      text('outletNumber', 'Outlet number', 'رقم المنفذ'), text('codeId', 'Code on the sign', 'الرمز على اللافتة'), text('reasonCode', 'What is wrong?', 'ما المشكلة؟'),
      fetch('agent.CheckOutlet', {'outletNumber': '$outletNumber', 'codeId': '$codeId'}, ask=('Check this outlet', 'تحقق من المنفذ'), show_=[('outlet.publicName', 'Name', 'الاسم'), ('outlet.addressText', 'Address', 'العنوان'), ('outlet.state', 'State', 'الحالة')]),
      main=do('Report a problem', 'أبلغ عن مشكلة', 'agent.ReportOutlet', {'outletNumber': '$outletNumber', 'reasonCode': '$reasonCode'}, main=True))

sheet('cash-out', 'Take out cash', 'سحب النقد',
      say('Show your payment code to the agent. Take the cash before you leave.', 'أظهر رمز الدفع للوكيل. استلم النقد قبل أن تغادر.'),
      text('movementId', 'Payment', 'الدفعة'), switch('allowed', 'Let other people pay in for me', 'اسمح للآخرين بالإيداع لي'),
      do('I got no cash', 'لم أستلم النقد', 'agent.ReportNoCash', {'movementId': '$movementId'}),
      do('Save', 'حفظ', 'agent.SetStrangerDeposits', {'allowed': '$allowed'}),
      main=go('Make a payment code', 'أنشئ رمز دفع', 'payer-code', main=True))

plugin('starter')
sheet('agents', 'Agents near you', 'وكلاء بالقرب منك',
      say('Look for the sign with the code. You can check an outlet after you sign in.', 'ابحث عن اللافتة ذات الرمز. يمكنك التحقق من المنفذ بعد الدخول.'),
      say('The list of agents near you needs the position of the phone, which this page cannot read yet.', 'قائمة الوكلاء القريبين تحتاج موقع الهاتف، ولا تستطيع هذه الصفحة قراءته بعد.'),
      main=go('Sign in', 'تسجيل الدخول', 'phone-number', main=True))
