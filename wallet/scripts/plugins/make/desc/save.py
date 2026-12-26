# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
"""Pages of the plugin save."""

from dsl import *

plugin('save')

sheet('home', 'Savings', 'الادخار',
      say('Nothing saved yet? Start with a goal.', 'لا مدخرات بعد؟ ابدأ بهدف.'),
      head('Goals', 'الأهداف'), listing('savings.ListGoals', 'goals', 'nameRef', 'state', 'balance', to=('save-goal', {'goalId': 'id', 'nameRef': 'nameRef'})),
      head('Deposits', 'الودائع'), listing('savings.ListDeposits', 'deposits', 'productCode', 'maturesOn', 'amount', to=('save-deposit', {'depositId': 'id', 'productCode': 'productCode'})),
      head('Groups', 'المجموعات'), listing('savings.ListGroups', 'groups', 'nameRef', 'state', 'balance', to=('save-group', {'groupId': 'id', 'nameRef': 'nameRef'})),
      go('New group', 'مجموعة جديدة', 'save-group-setup'), go('Insurance', 'التأمين', 'save-insurance'), go('Investments', 'الاستثمارات', 'save-investments'),
      main=go('Open a deposit', 'افتح وديعة', 'save-deposit', main=True))

sheet('goal', 'Goal', 'الهدف',
      field('Name', 'الاسم', 'params.nameRef'),
      fetch('savings.GetGoal', {'goalId': '@goalId'}, show_=[('goal.balance', 'Saved', 'المدخر', 'money'), ('goal.target', 'Target', 'الهدف', 'money'), ('goal.state', 'State', 'الحالة'), ('goal.lockUntil', 'Locked until', 'مقفل حتى'), ('goal.exitAvailableAt', 'You can take it out from', 'يمكنك السحب من', 'date')]),
      say('Your deposit protection text is in the terms of the product.', 'نص حماية الودائع موجود في شروط المنتج.'),
      amount('amount', 'Amount', 'المبلغ'), text('walletId', 'Wallet', 'المحفظة'), date('until', 'Lock until', 'اقفل حتى'),
      do('Take out', 'اسحب', 'savings.PrepareWithdrawal', {'goalId': '@goalId', 'destinationWalletId': '$walletId', 'amount': '$amount'}),
      do('Take out early', 'اسحب مبكراً', 'savings.RequestEmergencyExit', {'goalId': '@goalId'}),
      main=do('Put in', 'أودع', 'savings.PrepareContribution', {'goalId': '@goalId', 'sourceWalletId': '$walletId', 'amount': '$amount'}, main=True),
      params=('goalId', 'nameRef'))

sheet('deposit', 'Deposit', 'الوديعة',
      fetch('savings.GetDeposit', {'depositId': '@depositId'}, show_=[('deposit.amount', 'Amount', 'المبلغ', 'money'), ('deposit.maturesOn', 'Ends on', 'تنتهي في'), ('deposit.verificationCode', 'Check code', 'رمز التحقق'), ('deposit.certificateRef', 'Certificate', 'الشهادة'), ('deposit.maturityChoice', 'At the end', 'في النهاية')]),
      head('New deposit', 'وديعة جديدة'), amount('amount', 'Amount', 'المبلغ'), number('termDays', 'Term in days', 'المدة بالأيام'),
      say('Rate, interest, tax, end date, the loss if you close early and the protection are shown before you approve.', 'يظهر المعدل والفائدة والضريبة وتاريخ الانتهاء وخسارة الإغلاق المبكر والحماية قبل موافقتك.'),
      text('productCode', 'Product', 'المنتج'), number('termsVersion', 'Terms version', 'نسخة الشروط'), text('walletId', 'Wallet', 'المحفظة'),
      pick('choice', 'At the end', 'في النهاية', ('SAVINGS_MATURITY_CHOICE_PAY_OUT', 'Pay it out', 'ادفعها لي'), ('SAVINGS_MATURITY_CHOICE_RENEW_ALL', 'Start again', 'جددها')),
      agree('understood', 'I have read the terms.', 'قرأت الشروط.'),
      do('Close early', 'أغلق مبكراً', 'savings.CloseDeposit', {'depositId': '@depositId', 'amount': '$amount'}),
      main=do('Open deposit', 'افتح الوديعة', 'savings.OpenDeposit', {'productCode': '$productCode', 'termsVersion': '$termsVersion', 'termDays': '$termDays', 'amount': '$amount', 'sourceWalletId': '$walletId', 'maturityChoice': '$choice'}, main=True),
      params=('depositId', 'productCode'))

sheet('group', 'Group', 'المجموعة',
      field('Name', 'الاسم', 'params.nameRef'),
      fetch('savings.GetGroup', {'groupId': '@groupId'}, show_=[('group.balance', 'Balance', 'الرصيد', 'money'), ('group.state', 'State', 'الحالة'), ('group.rules.startDate', 'Start', 'البدء'), ('group.rules.period', 'Period', 'الدورة')], rows=[('group.members', 'partyId', 'state', None)]),
      listing('savings.ListGroupEntries', 'entries', 'partyId', 'bookedAt', 'amount'),
      text('requestId', 'Waiting request', 'طلب منتظر'),
      do('Approve request', 'وافق على الطلب', 'savings.DecideGroupRequest', {'requestId': '$requestId', 'approve': True}),
      do('Decline request', 'ارفض الطلب', 'savings.DecideGroupRequest', {'requestId': '$requestId', 'approve': False}),
      text('voteId', 'Vote number', 'رقم التصويت'), switch('yes', 'My answer is yes', 'جوابي نعم'),
      do('Vote', 'صوت', 'savings.CastVote', {'voteId': '$voteId', 'yes': '$yes'}),
      amount('amount', 'Amount', 'المبلغ'), text('walletId', 'Wallet', 'المحفظة'),
      main=do('Contribute', 'ساهم', 'savings.PrepareGroupContribution', {'groupId': '@groupId', 'sourceWalletId': '$walletId', 'amount': '$amount'}, main=True),
      params=('groupId', 'nameRef'))

sheet('group-setup', 'New group', 'مجموعة جديدة',
      text('nameRef', 'Group name', 'اسم المجموعة'), text('currency', 'Currency', 'العملة'),
      amount('contribution', 'Each pays', 'يدفع كل عضو'), text('groupId', 'Group', 'المجموعة'), text('partyId', 'Person to invite', 'الشخص المدعو'),
      do('Set the rules', 'ضع القواعد', 'savings.ProposeRules', {'groupId': '$groupId', 'rules.contribution': '$contribution'}),
      do('Invite', 'ادع', 'savings.InviteMember', {'groupId': '$groupId', 'partyId': '$partyId'}),
      main=do('Create group', 'أنشئ المجموعة', 'savings.CreateGroup', {'nameRef': '$nameRef', 'currency': '$currency'}, main=True))

sheet('insurance', 'Insurance', 'التأمين',
      say('The insurer covers the risk. The bank only arranges it. Read what is not covered before the price.', 'شركة التأمين تغطي الخطر. البنك يرتب فقط. اقرأ ما لا يغطى قبل السعر.'),
      listing('savings.ListInsuranceProducts', 'products', 'productCode', 'insurerCode'),
      head('My policies', 'وثائقي'), listing('savings.ListPolicies', 'policies', 'productCode', 'state', 'premium'),
      text('quoteRef', 'Quote', 'عرض السعر'), number('disclosureVersion', 'Terms version', 'نسخة الشروط'), text('walletId', 'Wallet', 'المحفظة'),
      text('policyId', 'Policy', 'الوثيقة'), text('eventDate', 'Day it happened', 'يوم الحادث'), text('answersRef', 'What happened', 'ما حدث'), soon('Add a photo', 'أضف صورة'),
      do('Send a claim', 'أرسل مطالبة', 'savings.FileClaim', {'policyId': '$policyId', 'eventDate': '$eventDate', 'answersRef': '$answersRef'}),
      main=do('Buy', 'شراء', 'savings.BuyPolicy', {'quoteRef': '$quoteRef', 'disclosureVersion': '$disclosureVersion', 'sourceWalletId': '$walletId'}, main=True))

sheet('investments', 'Investments', 'الاستثمارات',
      say('Values come from the provider and can be old. The date is shown for each.', 'القيم من المزود وقد تكون قديمة. يظهر التاريخ لكل منها.'),
      listing('savings.ListHoldings', 'holdings', 'instrumentCode', 'valueDate', 'value'))
