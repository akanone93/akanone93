# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
"""Pages of the plugin access."""

from book import t, ta, x, T, TITLE
from pages import page, pages
from widgets import *

TITLE = lambda k, e, a: t('title.' + k, e, a)
def out(extra=None): return extra
def stop_button():
    T('access.stop-all', 'Stop everything', 'أوقف كل شيء')
    return button(t('access.stop-all'), call('identity.BlockAccess', {}, nav('blocked', mode='replace')), 'OutlinedButton', test='stop-all')
def pin_link():
    return button(T('access.forgot', 'PIN forgotten', 'نسيت الرقم السري'), nav('recovery-start'), 'TextButton', test='forgot')
A = 'access'
page(A, 'start', TITLE('start', 'Welcome', 'أهلاً بك'), [
    button(T('access.sign-in', 'Sign in', 'تسجيل الدخول'), nav('phone-number'), test='sign-in'), gap(),
    button(T('access.register', 'Register', 'إنشاء حساب'), nav('phone-number'), 'OutlinedButton', test='register'), gap(),
    button(T('access.recover', 'Get my access back', 'استعادة الوصول'), nav('recovery-start'), 'OutlinedButton', test='recover'), gap(),
    button(T('access.help', 'Help', 'مساعدة'), later(), 'TextButton', test='help'),
    button(T('common.language', 'Language', 'اللغة'), later(), 'TextButton', test='language'), gap(), stop_button()])
def field(w, name, props, events):
    return node(w, props, testId=name, events=events)
def writes(state, ev='onChanged'):
    return {ev: {'steps': [step('setState', 'write', {'path': 'page.' + state, 'value': x('event')})]}}
page(A, 'phone-number', TITLE('phone', 'Your phone number', 'رقم هاتفك'), [
    field('PhoneInput', 'phone', {'label': T('access.phone', 'Phone number', 'رقم الهاتف'),
          'value': x('page.phone'), 'invalidMessage': T('access.phone-bad', 'Enter a valid phone number.', 'أدخل رقم هاتف صحيحاً.')}, writes('phone')), gap(),
    button(T('common.continue', 'Continue', 'متابعة'), call('identity.StartSignIn', {'start': {'phone': x('page.phone')}},
           nav('sms-code', {'sessionId': 'steps.call.output?.sessionId ?? ""'})), test='continue')],
    state=[('phone', 'string', '', True)])
page(A, 'sms-code', TITLE('code', 'Code from the message', 'الرمز من الرسالة'), [
    text(T('access.nobody-asks', 'Nobody may ask you for this code.', 'لا يحق لأحد أن يطلب منك هذا الرمز.'), 'warning'), gap(),
    node('OtpInput', {'length': 6, 'autofill': True}, testId='sms-code', semantics={'label': t('title.code')},
         events=writes('smsCode', 'onCompleted')), gap(),
    button(t('common.continue'), call('identity.AddProof', {'sessionId': x('params.sessionId'), 'proof': {'smsCode': x('page.smsCode')}},
           nav('further-proof', {'sessionId': 'params.sessionId'})), test='continue')],
    state=[('smsCode', 'string', '', True)], params=[('sessionId', 'string', 'session-mock', True)])
page(A, 'sign-in', TITLE('sign-in', 'Sign in', 'تسجيل الدخول'), [
    confirm(T('access.biometric', 'Use finger or face', 'استخدم البصمة أو الوجه'), ['sign_in'], 'biometric'), gap(),
    secret('sign_in', T('access.use-pin', 'Use PIN', 'استخدم الرقم السري'), 'use-pin'), gap(),
    pin_link(), stop_button()], params=[('sessionId', 'string', 'session-mock', True)])
page(A, 'app-lock', TITLE('locked', 'App locked', 'التطبيق مقفل'), [
    confirm(t('access.biometric'), ['view'], 'biometric'), gap(), secret('view', t('access.use-pin'), 'use-pin'), gap(),
    pin_link(), stop_button()])
page(A, 'pin-choice', TITLE('pin', 'Choose a new PIN', 'اختر رقماً سرياً جديداً'), [
    text(T('access.pin-rules', 'Do not use your birth date or a row of digits.', 'لا تستخدم تاريخ ميلادك أو أرقاماً متتالية.'), 'rules'), gap(),
    secret('pin_present', T('access.pin-present', 'Enter your present PIN', 'أدخل رقمك السري الحالي'), 'present'), gap(),
    secret('pin_new', T('access.pin-new', 'Enter the new PIN', 'أدخل الرقم السري الجديد'), 'new'), gap(),
    secret('pin_again', T('access.pin-again', 'Enter the new PIN again', 'أعد إدخال الرقم السري الجديد'), 'again')])
page(A, 'further-proof', TITLE('proof', 'One more step', 'خطوة أخرى'), [
    button(T('access.ask-phone', 'Ask my other phone (about 2 minutes)', 'اسأل هاتفي الآخر (دقيقتان تقريباً)'),
           call('identity.AddProof', {'sessionId': x('params.sessionId'), 'proof': {'request': {}}},
                nav('waiting-for-phone', {'sessionId': 'params.sessionId'})), test='ask-phone'), gap(),
    button(T('access.face', 'Check my face (about 1 minute)', 'تحقق من وجهي (دقيقة تقريباً)'), nav('face-check', {'sessionId': 'params.sessionId'}), 'OutlinedButton', test='face'), gap(),
    button(T('access.in-person', 'Show a code to staff (at a branch)', 'أظهر رمزاً للموظف (في الفرع)'), nav('in-person'), 'OutlinedButton', test='in-person')],
    params=[('sessionId', 'string', 'session-mock', True)])
page(A, 'waiting-for-phone', TITLE('waiting', 'Waiting for your other phone', 'بانتظار هاتفك الآخر'), [
    text(T('access.answer-there', 'Answer the question on your other phone.', 'أجب عن السؤال على هاتفك الآخر.'), 'hint'), gap(),
    button(T('common.refresh', 'Check again', 'تحقق مرة أخرى'), call('identity.GetApproval', {'approvalId': x('params.approvalId')}), test='check')],
    params=[('sessionId', 'string', 'session-mock', True), ('approvalId', 'string', 'approval-mock', True)])
page(A, 'face-check', TITLE('face', 'Face check', 'فحص الوجه'), [
    text(T('access.face-guide', 'Hold the phone at eye level in good light.', 'أمسك الهاتف على مستوى العين في إضاءة جيدة.'), 'guide'), gap(),
    button(T('access.face-start', 'Start the camera', 'شغّل الكاميرا'), later(), test='start', extra={'x-faceCapture': {'function': 'face-capture'}})],
    params=[('sessionId', 'string', 'session-mock', True)])
page(A, 'in-person', TITLE('person', 'Show this to staff', 'أظهر هذا للموظف'), [
    node('QrCodeView', {'data': x('params.scan'), 'semanticLabel': T('access.qr', 'Code for staff to scan', 'رمز ليمسحه الموظف')}, testId='qr'),
    text(x('params.digits'), 'digits'), gap(),
    text(T('access.bring', 'Bring your identity document.', 'أحضر وثيقة هويتك.'), 'bring')],
    params=[('scan', 'string', 'scan-mock', True), ('digits', 'string', '0000 0000', True)])
page(A, 'device-ready', TITLE('ready', 'This phone is ready', 'هذا الهاتف جاهز'), [
    rows('devices', 'devices', 'item.name', 'item.model'), gap(),
    confirm(T('access.offer-biometric', 'Turn on finger or face', 'فعّل البصمة أو الوجه'), ['phone_add'], 'biometric')],
    src='devices', as_of=True, islist='devices')
page(A, 'second-proof', TITLE('second', 'Second confirmation', 'تأكيد ثانٍ'), [
    button(T('access.ask-second', 'Ask my other phone', 'اسأل هاتفي الآخر'), call('identity.RequestSecondProof', {'approvalId': x('params.approvalId')}), test='ask')],
    params=[('approvalId', 'string', 'approval-mock', True)])
def answer(value): return {'approvalId': x('item.approvalId'), 'answer': value}
qrow = node('Column', {'crossAxisAlignment': 'stretch'})
qrow['children'] = [
    text(T('access.question', 'Somebody asks you to confirm something. Read it before you answer.', 'هناك من يطلب تأكيدك. اقرأ الطلب قبل الإجابة.'), 'ask'),
    text(x('item.origin.model ?? ""')), text(x('item.origin.place ?? ""')),
    node('CountdownTimer', {'endsAt': x('item.expiresAt')}),
    confirm(T('access.this-is-me', 'This is me', 'هذا أنا'), ['phone_add', 'sign_in', 'change:identity_recovery:code'], 'me', call('identity.AnswerApproval', answer('IDENTITY_ANSWER_ALLOW'))),
    button(T('common.no', 'No', 'لا'), call('identity.AnswerApproval', answer('IDENTITY_ANSWER_DENY')), 'OutlinedButton', test='no'),
    button(T('access.not-me', 'This was not me', 'لم أكن أنا'), call('identity.AnswerApproval', answer('IDENTITY_ANSWER_NOT_ME')), 'OutlinedButton', test='not-me'),
    gap()]
page(A, 'request', TITLE('request', 'A question for you', 'سؤال لك'), [
    node('ForEach', {'items': x('data.questions.value?.questions ?? []')}, slots={'item': qrow})],
    src='questions', as_of=True, islist='questions')
page(A, 'web-code', TITLE('web', 'Sign in on a computer', 'تسجيل الدخول على حاسوب'), [
    node('QrScanner', {'semanticLabel': T('access.scan', 'Scan the code on the screen', 'امسح الرمز على الشاشة')}, testId='scanner',
         events={'onDetected': {'steps': call('identity.ScanWebCode', {'code': x('event.value')},
             [step('setState', 'show', {'path': 'page.place', 'value': x('steps.call.output?.place ?? ""')}, next='b'),
              step('setState', 'b', {'path': 'page.browser', 'value': x('steps.call.output?.browser ?? ""')}, next='a'),
              step('setState', 'a', {'path': 'page.approvalId', 'value': x('steps.call.output?.approvalId ?? ""')}, next='n'),
              step('setState', 'n', {'path': 'page.numbers', 'value': x('steps.call.output?.numbers ?? []')})])}}),
    text(x('page.browser'), 'browser'), text(x('page.place'), 'place'), gap(),
    text(T('access.number-pick', 'Choose the number that the computer shows.', 'اختر الرقم الذي يعرضه الحاسوب.'), 'pick'),
    node('ForEach', {'items': x('page.numbers')}, slots={'item': confirm(x('item'), ['phone_add', 'sign_in', 'change:identity_recovery:code'], 'number',
        call('identity.AnswerApproval', {'approvalId': x('page.approvalId'), 'answer': 'IDENTITY_ANSWER_ALLOW', 'webNumber': x('item')}))})],
    state=[('browser', 'string', '', True), ('place', 'string', '', True), ('approvalId', 'string', '', True), ('numbers', 'list<string>', [], True)])
page(A, 'payer-code', TITLE('payer', 'Code to pay or take cash', 'رمز للدفع أو سحب النقد'), [
    node('AmountInput', {'label': T('access.ceiling', 'Highest amount', 'أعلى مبلغ'), 'currency': x('params.currency')}, testId='ceiling',
         events={'onChanged': {'steps': [step('setState', 'write', {'path': 'page.ceiling', 'value': x('event')})]}}),
    confirm(T('access.make-code', 'Make a code', 'أنشئ رمزاً'), ['payer_code'], 'make',
        call('identity.CreatePayerCode', {'purpose': 'IDENTITY_PAYER_CODE_PURPOSE_CASH_OUT', 'ceiling': x('page.ceiling')},
             [step('setState', 'a', {'path': 'page.digits', 'value': x('steps.call.output?.digits ?? ""')}, next='b'),
              step('setState', 'b', {'path': 'page.scan', 'value': x('steps.call.output?.scan ?? ""')}, next='c'),
              step('setState', 'c', {'path': 'page.approvalId', 'value': x('steps.call.output?.approvalId ?? ""')}, next='d'),
              step('setState', 'd', {'path': 'page.expiresAt', 'value': x('steps.call.output?.expiresAt ?? page.expiresAt')})]), money='page.failureKind != "unknown"'),
    text(x('page.digits'), 'digits', x('page.digits != ""')),
    node('CountdownTimer', {'endsAt': x('page.expiresAt')}, testId='countdown', visible=x('page.digits != ""')),
    node('QrCodeView', {'data': x('page.scan'), 'semanticLabel': T('access.qr-payer', 'Code for the cashier to scan', 'رمز ليمسحه أمين الصندوق')}, testId='qr', visible=x('page.scan != ""')),
    button(T('access.cancel-code', 'End this code', 'إنهاء هذا الرمز'), call('identity.CancelPayerCode', {'approvalId': x('page.approvalId')}), 'TextButton', test='cancel')],
    state=[('ceiling', 'money?', None, True), ('digits', 'string', '', True), ('scan', 'string', '', True), ('approvalId', 'string', '', True), ('expiresAt', 'dateTime', '2000-01-01T00:00:00Z', False)],
    params=[('currency', 'string', 'XTS', False)])
page(A, 'phone-change', TITLE('change-phone', 'Change your number', 'غيّر رقمك'), [
    text(x('data.masked.value?.party?.phone ?? ""'), 'old-phone'),
    field('PhoneInput', 'new-phone', {'label': T('access.new-phone', 'New phone number', 'رقم الهاتف الجديد'), 'value': x('page.newPhone'),
          'invalidMessage': t('access.phone-bad')}, writes('newPhone')),
    button(T('access.send-code', 'Send a code', 'أرسل رمزاً'), call('identity.SendCode', {'purpose': 'IDENTITY_CODE_PURPOSE_PHONE_CHANGE', 'newPhone': x('page.newPhone')}), 'OutlinedButton', test='send'),
    node('OtpInput', {'length': 6, 'autofill': True}, testId='sms-code', semantics={'label': t('title.code')}, events=writes('smsCode', 'onCompleted')),
    confirm(T('access.change', 'Change the number', 'تغيير الرقم'), ['change:identity_phone:phone'], 'change',
        call('identity.ChangePhone', {'newPhone': x('page.newPhone'), 'smsCode': x('page.smsCode')},
             [step('setState', 'a', {'path': 'page.takesEffect', 'value': x('steps.call.output?.takesEffectAt ?? page.takesEffect')})])),
    text(x('string(page.takesEffect)'), 'takes-effect', x('page.takesEffect > dateTime("2000-01-01T00:00:00Z")'))],
    src='masked', state=[('newPhone', 'string', '', True), ('smsCode', 'string', '', True), ('takesEffect', 'dateTime', '2000-01-01T00:00:00Z', False)])
page(A, 'role-choice', TITLE('role', 'Choose how to continue', 'اختر كيف تتابع'), [
    button(T('access.own', 'My own account', 'حسابي الشخصي'), call('identity.SwitchRole', {'role': 'IDENTITY_ROLE_CUSTOMER'}), test='own'),
    rows('relations', 'relations', 'item.toRef', None, on_tap=call('identity.SwitchRole', {'role': 'IDENTITY_ROLE_BUSINESS', 'actingFor': x('item.toRef')}))],
    src='relations', as_of=True, islist='relations')
def case(key, c, e, a):
    return button(T('access.case-' + key, e, a), call('identity.StartRecovery', {'case': 'IDENTITY_RECOVERY_CASE_' + c},
        nav('recovery-state', {'approvalId': 'steps.call.output?.recovery?.approvalId ?? ""'})), 'OutlinedButton', test='case-' + key)
page(A, 'recovery-start', TITLE('recovery', 'Get your access back', 'استعد وصولك'), [
    case('pin', 'FORGOTTEN_PIN', 'I forgot my PIN', 'نسيت رقمي السري'),
    case('phone', 'LOST_PHONE', 'I lost my phone', 'فقدت هاتفي'),
    case('both', 'LOST_PHONE_AND_NUMBER', 'I lost my phone and my number', 'فقدت هاتفي ورقمي'),
    case('blocked', 'BLOCKED_ACCESS', 'My access is blocked', 'وصولي محظور')])
page(A, 'recovery-state', TITLE('recovery-state', 'Your request', 'طلبك'), [
    text(x('data.recovery.value?.recovery?.state ?? ""'), 'state'),
    text(x('data.recovery.value?.recovery?.waitUntil != null ? string(data.recovery.value?.recovery?.waitUntil) : ""'), 'wait-until'),
    button(T('access.stop', 'Stop', 'إيقاف'), call('identity.StopRecovery', {'approvalId': x('params.approvalId')}), 'OutlinedButton', test='stop'),
    secret('pin_new', T('access.finish', 'Set a new PIN and finish', 'اختر رقماً سرياً جديداً وأنهِ الطلب'), 'finish')],
    src='recovery', params=[('approvalId', 'string', 'approval-mock', True)])
page(A, 'session-ended', TITLE('ended', 'You are signed out', 'تم تسجيل خروجك'), [
    text(T('access.ended-why', 'For your safety the session ended. Sign in again.', 'حفاظاً على أمانك انتهت الجلسة. سجّل الدخول مجدداً.'), 'why'),
    button(t('access.sign-in'), nav('phone-number', mode='replace'), test='again')])
page(A, 'blocked', TITLE('blocked', 'Access is blocked', 'الوصول محظور'), [
    text(T('access.blocked-why', 'Nothing can be paid from this access. Ask staff to open it again.', 'لا يمكن الدفع من هذا الوصول. اطلب من الموظفين إعادة فتحه.'), 'why'),
    button(t('access.recover'), nav('recovery-start'), test='recover')])
page(A, 'not-safe', TITLE('not-safe', 'This phone is not safe enough', 'هذا الهاتف غير آمن بما يكفي'), [
    text(T('access.not-safe-why', 'The app cannot run here. Use another phone or visit a branch.', 'لا يمكن تشغيل التطبيق هنا. استخدم هاتفاً آخر أو زر فرعاً.'), 'why')])
