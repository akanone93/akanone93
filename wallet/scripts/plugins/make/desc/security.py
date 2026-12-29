# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
"""Pages of the plugin security."""

from book import t, ta, x, T, TITLE
from pages import page, pages
from widgets import *

S = 'security'
T('security.sign-out-others', 'Sign out on other phones', 'تسجيل الخروج من الهواتف الأخرى')
page(S, 'devices', TITLE('devices', 'Phones and sessions', 'الهواتف والجلسات'), [
    node('ForEach', {'items': x('data.devices.value?.devices ?? []')}, slots={'item': node('ListTile', slots={
        'title': node('Text', {'data': x('item.name')}), 'subtitle': node('Text', {'data': x('string(item.lastUsedAt)')}),
        'trailing': button(T('security.remove', 'Remove', 'إزالة'), call('identity.RemoveDevice', {'deviceId': x('item.id')}), 'TextButton')})}),
    button(t('security.sign-out-others'), call('identity.EndSession', {'choice': {'others': {}}}), 'OutlinedButton', test='others'), gap(),
    text(T('security.history', 'Sign-in history', 'سجل تسجيل الدخول'), 'history', header=True),
    rows('events', 'events', 'item.kind', 'string(item.at)')],
    src='devices', as_of=True, islist='devices', also=['events'])
page(S, 'sign-in-methods', TITLE('methods', 'Ways to sign in', 'طرق تسجيل الدخول'), [
    text(x('data.devices.value?.access?.pinState ?? ""'), 'pin-state'),
    button(T('security.change-pin', 'Change PIN', 'تغيير الرقم السري'), nav('pin-choice'), test='change-pin'), gap(),
    node('ForEach', {'items': x('data.devices.value?.passkeys ?? []')}, slots={'item': node('ListTile', slots={
        'title': node('Text', {'data': x('item.name')}),
        'trailing': button(T('security.remove-passkey', 'Remove passkey', 'إزالة مفتاح المرور'), call('identity.RemovePasskey', {'credentialId': x('item.credentialId')}), 'TextButton')})})],
    src='devices', as_of=True)
page(S, 'limits', TITLE('limits', 'Limits', 'الحدود'), [
    text(T('common.not-offered', 'The cell does not offer this yet.', 'الخدمة غير متاحة بعد.'), 'pending')])
pages['security'][-1]['x-noContract'] = {'function': 'pricing-contract'}
page(S, 'safety', TITLE('safety', 'Protection after changes', 'الحماية بعد التغييرات'), [
    text(T('security.quiet', 'After a new phone, key or PIN, payments are limited for a short time. A visit to a branch can shorten it.', 'بعد هاتف أو مفتاح أو رقم سري جديد تُقيَّد المدفوعات لفترة قصيرة. يمكن لزيارة الفرع تقصيرها.'), 'why'),
    rows('points', 'points', 'item.code', 'string(item.since)')], src='points', islist='points')

# ---- the services of the customer ----
from dsl import *  # noqa: E402

plugin('security')
NEVER = ('The bank never asks for a PIN, a code or a payment.', 'البنك لا يطلب أبداً رقماً سرياً أو رمزاً أو دفعة.')

sheet('overview', 'Security', 'الأمان',
      go('Report a fraud', 'أبلغ عن احتيال', 'security-report'),
      fetch('trust.GetSecurityOverview', show_=[('nothingNeedsAttention', 'Nothing needs your attention', 'لا شيء يحتاج انتباهك', 'bool'), ('incomplete', 'Some points could not be checked', 'تعذر فحص بعض النقاط', 'bool')], rows=[('points', 'code', 'since', None)]),
      go('Phones and sessions', 'الهواتف والجلسات', 'devices'), go('Sign-in methods', 'طرق الدخول', 'sign-in-methods'), go('Limits', 'الحدود', 'limits'),
      go('Protections', 'الحماية', 'security-protections'), go('Cards', 'البطاقات', 'cards-list'), go('Consents and partners', 'الموافقات والشركاء', 'security-data-consents'),
      go('My data', 'بياناتي', 'security-my-data'), go('Is the bank calling?', 'هل البنك يتصل؟', 'inbox-call'),
      say(*NEVER),
      main=go('Stop everything', 'أوقف كل شيء', 'security-stop', main=True))

sheet('stop', 'Stop everything', 'أوقف كل شيء',
      say('Stops: payments, cash and new sign-ins.', 'يتوقف: الدفع والنقد والدخول الجديد.'),
      say('Goes on: money coming in and help from the bank.', 'يستمر: وصول الأموال ومساعدة البنك.'),
      fetch('trust.GetEmergencyStop', show_=[('stop.state', 'State', 'الحالة'), ('stop.stoppedAt', 'Since', 'منذ', 'date'), ('stop.orderId', 'Confirmed by the safety service', 'أكدته خدمة السلامة'), ('stop.liftAt', 'Ends at', 'ينتهي في', 'date')], rows=[('stop.steps', 'step', 'doneAt', None)]),
      go('This was not me', 'لم أكن أنا', 'security-report'),
      do('Keep the stop', 'أبق الإيقاف', 'trust.KeepStop', {'undo': False}),
      do('End the stop', 'أنه الإيقاف', 'trust.LiftEmergencyStop'),
      main=do('Stop now', 'أوقف الآن', 'trust.SetEmergencyStop', main=True))

sheet('protections', 'Protections', 'الحماية',
      say('A looser setting needs your approval and may wait. You can cancel a waiting change.', 'الإعداد الأقل صرامة يحتاج موافقتك وقد ينتظر. يمكنك إلغاء تغيير منتظر.'),
      fetch('trust.GetProtection', show_=[('firstPayment', 'First payment to a new person', 'أول دفعة لشخص جديد')], rows=[('trustedPersons', 'trustedPartyId', 'state', 'above')]),
      text('firstPaymentWait', 'Wait before first payments', 'انتظر قبل أول دفعة'),
      go('Trusted person', 'شخص موثوق', 'security-trusted-person'), go('Limits', 'الحدود', 'limits'), go('Cards', 'البطاقات', 'cards-list'),
      main=do('Save', 'حفظ', 'trust.SetProtection', {'firstPaymentWait': '$firstPaymentWait'}, main=True))

sheet('trusted-person', 'Trusted person', 'شخص موثوق',
      say('Example: your daughter must agree before you pay more than an amount you choose.', 'مثال: يجب أن توافق ابنتك قبل أن تدفع أكثر من مبلغ تختاره.'),
      text('trustedPartyId', 'Person or phone number', 'الشخص أو رقم الهاتف'), amount('above', 'Above this amount', 'فوق هذا المبلغ'),
      text('relationId', 'Invitation or request', 'الدعوة أو الطلب'),
      do('Accept invitation', 'قبول الدعوة', 'trust.AnswerInvitation', {'relationId': '$relationId', 'accept': True}),
      do('Decline invitation', 'رفض الدعوة', 'trust.AnswerInvitation', {'relationId': '$relationId', 'accept': False}),
      do('Remove', 'إزالة', 'trust.RemoveTrustedPerson', {'relationId': '$relationId'}),
      do('Resign', 'استقالة', 'trust.Resign', {'relationId': '$relationId'}),
      main=do('Invite', 'ادع', 'trust.InviteTrustedPerson', {'trustedPartyId': '$trustedPartyId', 'above': '$above'}, main=True))

sheet('warning', 'Stop and check', 'توقف وتحقق',
      head('Someone may be tricking you.', 'ربما يحاول شخص خداعك.'),
      field('Amount', 'المبلغ', 'params.amount', 'money'), field('To', 'إلى', 'params.name'),
      pause(10), soon('Read aloud', 'اقرأ بصوت'), say(*NEVER),
      pick('answer', 'Did somebody tell you to do this?', 'هل طلب منك أحد فعل هذا؟', ('TRUST_WARNING_ANSWER_TOLD_BY_SOMEONE', 'Somebody told me to', 'طلب مني شخص'), ('TRUST_WARNING_ANSWER_GOES_ON', 'Nobody told me', 'لم يطلب مني أحد')),
      column(say('Hang up now. The bank, the police and authorities never do this.', 'أغلق الخط الآن. البنك والشرطة والسلطات لا يفعلون هذا أبداً.'), go('Call the bank', 'اتصل بالبنك', 'inbox-call'), visible=x('page.answer == "TRUST_WARNING_ANSWER_TOLD_BY_SOMEONE"')),
      after(do('Go on anyway', 'تابع على أي حال', 'trust.AnswerWarning', {'quoteId': '@quoteId', 'warning': '@warning', 'answer': '$answer'}), 'page.waited && page.answer != ""'),
      main=do('Stop this payment', 'أوقف هذه الدفعة', 'trust.AnswerWarning', {'quoteId': '@quoteId', 'warning': '@warning', 'answer': 'TRUST_WARNING_ANSWER_STOPPED'}, main=True, to=('home',)),
      params=('quoteId', 'warning', 'amount:$', 'name'))

sheet('report', 'Report a fraud', 'أبلغ عن احتيال',
      say('Getting the money back is not certain.', 'استرداد المال غير مضمون.'), say(*NEVER),
      text('note', 'What happened?', 'ماذا حدث؟'), text('movementIds', 'Payment', 'الدفعة'), soon('Add a file', 'أضف ملفاً'),
      go('My reports', 'بلاغاتي', 'security-report-state'),
      do('Add to my report', 'أضف إلى بلاغي', 'trust.AddToReport', {'reportId': '@reportId', 'movementIds': '$movementIds', 'note': '$note'}),
      main=do('Send report', 'أرسل البلاغ', 'trust.ReportFraud', main=True, keep=('report.number',)),
      params=('reportId',))

sheet('report-state', 'Your report', 'بلاغك',
      fetch('trust.GetReport', {'reportId': '@reportId'}, show_=[('report.number', 'Number', 'الرقم'), ('report.state', 'State', 'الحالة'), ('report.decideBy', 'Answer by', 'الرد قبل'), ('report.result', 'Result', 'النتيجة')], rows=[('report.steps', 'step', 'state', None)]),
      do('Withdraw report', 'اسحب البلاغ', 'trust.WithdrawReport', {'reportId': '@reportId'}),
      main=go('Add facts', 'أضف معلومات', 'security-report', {'reportId': '@reportId'}, main=True),
      params=('reportId',))

sheet('data-consents', 'Data and consents', 'البيانات والموافقات',
      say('Every switch is off until you turn it on. Terms that wait for you stand on top with their date. Ending a consent stops that use.', 'كل مفتاح مطفأ حتى تشغله. الشروط المنتظرة تظهر في الأعلى مع تاريخها. إنهاء الموافقة يوقف ذلك الاستخدام.'),
      listing('consent.List', 'records', 'purpose', 'state', to=('security-data-consents', {'recordId': 'id'})),
      text('purpose', 'Purpose', 'الغرض'), text('textId', 'Text', 'النص'), text('textVersion', 'Text version', 'نسخة النص'),
      agree('agreed', 'I agree to this text.', 'أوافق على هذا النص.'),
      go('Partners with access', 'شركاء لديهم وصول', 'security-partner-access'),
      do('Withdraw', 'سحب الموافقة', 'consent.Withdraw', {'recordId': '@recordId'}),
      main=do('Give consent', 'امنح الموافقة', 'consent.Give', {'purpose': '$purpose', 'textId': '$textId', 'textVersion': '$textVersion'}, main=True),
      params=('recordId',))

sheet('partner-access', 'Partners with access', 'شركاء لديهم وصول',
      say('If nothing is listed, no partner has access. Removing access stops it.', 'إذا لم يظهر شيء فلا شريك لديه وصول. إزالة الوصول توقفه.'),
      listing('consent.ListPartnerAccess', 'partners', 'receiver', 'lastUsedAt', to=('security-partner-access', {'recordId': 'recordId'})),
      main=do('Remove access', 'أزل الوصول', 'consent.Withdraw', {'recordId': '@recordId'}, main=True),
      params=('recordId',))

sheet('my-data', 'My data', 'بياناتي',
      say('A finished copy arrives in the inbox. Some data is kept by law.', 'تصل النسخة الجاهزة إلى الوارد. بعض البيانات تحفظ بحكم القانون.'),
      listing('consent.ListPrivacyRequests', 'requests', 'type', 'state', to=('security-my-data', {'requestId': 'id'})),
      fetch('consent.PreviewDeletion', rows=[('kept', 'category', 'law', None)]),
      pick('type', 'What do you ask for?', 'ماذا تطلب؟', ('CONSENT_REQUEST_TYPE_COPY', 'A copy', 'نسخة'), ('CONSENT_REQUEST_TYPE_CORRECTION', 'A correction', 'تصحيح'), ('CONSENT_REQUEST_TYPE_DELETION', 'Delete my account', 'احذف حسابي')),
      text('details', 'Details', 'التفاصيل'),
      do('Cancel request', 'ألغ الطلب', 'consent.CancelPrivacyRequest', {'requestId': '@requestId'}),
      main=do('Send request', 'أرسل الطلب', 'consent.StartPrivacyRequest', {'type': '$type', 'details': '$details'}, main=True),
      params=('requestId',))

sheet('close', 'Close my account', 'إغلاق حسابي',
      say('Pay what you owe and empty your wallets first. There is a waiting time in which you can cancel.', 'ادفع ما عليك وأفرغ محافظك أولاً. هناك مدة انتظار يمكنك خلالها الإلغاء.'),
      pick('reasonClass', 'Why?', 'لماذا؟', ('price', 'Price', 'السعر'), ('service', 'Service', 'الخدمة'), ('other', 'Other', 'أخرى')),
      fetch('onboarding.GetClosure', {'closureId': '@closureId'}, show_=[('closure.state', 'State', 'الحالة'), ('closure.effectiveAt', 'Closes on', 'يغلق في', 'date'), ('closure.etag', 'Version', 'النسخة')]),
      do('Keep my account', 'أبق حسابي', 'onboarding.CancelClosure', {'closureId': '@closureId', 'etag': '$etag'}),
      main=do('Close account', 'أغلق الحساب', 'onboarding.RequestClosure', {'reasonClass': '$reasonClass'}, main=True),
      params=('closureId',))

sheet('data-review', 'Check your data', 'تحقق من بياناتك',
      say('Confirm or correct your data. If it is overdue, some services stop until you do.', 'أكد بياناتك أو صححها. إذا تأخرت تتوقف بعض الخدمات حتى تفعل.'),
      fetch('party.GetMasked', show_=[('party.displayName', 'Name', 'الاسم'), ('party.phone', 'Phone', 'الهاتف'), ('party.email', 'Email', 'البريد')]),
      text('preferredName', 'Name you prefer', 'الاسم الذي تفضله'),
      main=do('Save', 'حفظ', 'party.Update', {'preferredName': '$preferredName'}, main=True))

sheet('access', 'Easier use', 'استخدام أسهل',
      fetch('reach.GetPreferences', show_=[('preference.etag', 'Version', 'النسخة'), ('preference.mode', 'Mode', 'الوضع'), ('preference.calendar', 'Calendar', 'التقويم')]),
      pick('light', 'Light mode', 'الوضع الخفيف', ('REACH_LIGHT_AUTO', 'Automatic', 'تلقائي'), ('REACH_LIGHT_ON', 'On', 'تشغيل'), ('REACH_LIGHT_OFF', 'Off', 'إيقاف')), switch('readAloud', 'Reading aloud', 'القراءة بصوت'),
      say('Light mode may switch on by itself when data is low. Use headphones to hear private amounts.', 'قد يعمل الوضع الخفيف تلقائياً عند قلة البيانات. استخدم سماعات لسماع المبالغ الخاصة.'),
      go('Language', 'اللغة', 'starter-language'), go('Practice a payment', 'تدرب على دفعة', 'home-practice'),
      main=do('Save', 'حفظ', 'reach.SetPreferences', {'etag': '$etag', 'light': '$light', 'readAloud': '$readAloud'}, main=True))

sheet('staff-views', 'Who looked at my data', 'من اطلع على بياناتي',
      say('Each line is a time at which staff opened your data. No line means that nobody did.', 'كل سطر هو وقت فتح فيه موظف بياناتك. لا سطر يعني أن لا أحد فعل ذلك.'),
      listing('ops.ListViews', 'views', 'roleCode', 'openedAt'),
      main=go('This looks wrong', 'هذا يبدو خطأ', 'inbox-help', main=True))
