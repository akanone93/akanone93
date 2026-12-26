# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
"""Pages of the plugin onboarding."""

from dsl import *

plugin('onboarding')
APP = ('applicationId',)

sheet('welcome', 'Welcome', 'أهلاً بك',
      go('Resume', 'متابعة الطلب', 'onboarding-status', {'applicationId': '@applicationId'}, visible='params.applicationId != ""'),
      go('I am already a customer', 'أنا عميل بالفعل', 'phone-number'), go('Language', 'اللغة', 'starter-language'),
      main=go('I am new', 'أنا عميل جديد', 'onboarding-phone', main=True), params=APP)

sheet('phone', 'Your number', 'رقمك',
      phone('phone', 'Phone number', 'رقم الهاتف'),
      say('We send a code. Wait before you ask again. After too many tries, come back later.', 'سنرسل رمزاً. انتظر قبل طلب رمز جديد. بعد محاولات كثيرة عد لاحقاً.'),
      main=do('Send code', 'أرسل الرمز', 'onboarding.Start', {'phone': '$phone'}, main=True, to=('onboarding-steps', {'applicationId': 'applicationId'})))

sheet('steps', 'Join', 'الانضمام',
      fetch('onboarding.GetApplication', {'applicationId': '@applicationId'}, show_=[('application.nextStep', 'Next step', 'الخطوة التالية'), ('application.state', 'State', 'الحالة')]),
      say('We ask only what the law and your account need. If a service does not answer, you get a message.', 'نطلب فقط ما يحتاجه القانون وحسابك. إذا لم تجب خدمة ستصلك رسالة.'),
      code('phoneCode', 'Code from the message', 'الرمز من الرسالة'), agree('terms', 'I accept the terms.', 'أوافق على الشروط.'),
      go('Document and face', 'الوثيقة والوجه', 'onboarding-capture', {'applicationId': '@applicationId'}),
      go('PIN and biometrics', 'الرقم السري والبصمة', 'pin-choice'), go('Save and leave', 'احفظ واخرج', 'onboarding-status', {'applicationId': '@applicationId'}),
      main=do('Continue', 'متابعة', 'onboarding.SubmitStep', {'applicationId': '@applicationId', 'stepCode': '$nextStep', 'data.phoneCode.code': '$phoneCode'}, main=True),
      params=APP)

sheet('capture', 'Photo of your document', 'صورة وثيقتك',
      say('Lay the document flat in good light: front, back, then your face. Check each photo and retake it if it is not clear.', 'ضع الوثيقة مسطحة في إضاءة جيدة: الأمام ثم الخلف ثم وجهك. تحقق من كل صورة وأعد التقاطها إن لم تكن واضحة.'),
      say('If it fails, try again. After several tries, visit a branch.', 'إذا فشل فحاول مجدداً. بعد عدة محاولات زر فرعاً.'),
      soon('Start the camera', 'شغل الكاميرا', 'x-faceCapture'), params=APP)

sheet('status', 'Your application', 'طلبك',
      fetch('onboarding.GetApplication', {'applicationId': '@applicationId'}, show_=[('application.state', 'State', 'الحالة'), ('application.nextStep', 'Next step', 'الخطوة التالية'), ('application.updatedAt', 'Last change', 'آخر تغيير', 'date')], rows=[('application.steps', 'code', 'status', None)]),
      soon('Find a branch', 'ابحث عن فرع'),
      main=go('Continue', 'متابعة', 'onboarding-steps', {'applicationId': '@applicationId'}, main=True), params=APP)

sheet('upgrade', 'More checks', 'تحقق إضافي',
      say('Higher limits need more proof. These are the missing steps.', 'الحدود الأعلى تحتاج إثباتاً أكثر. هذه الخطوات الناقصة.'),
      fetch('onboarding.GetRequirements', {'targetLevel': '@targetLevel'}, show_=[('reasonCode', 'Why', 'السبب')], rows=[('steps', 'code', None, None)]),
      main=do('Start', 'ابدأ', 'onboarding.StartUpgrade', {'targetLevel': '@targetLevel'}, main=True, to=('onboarding-status', {'applicationId': 'application.id'})),
      params=('targetLevel',))

sheet('move', 'Move to the new app', 'الانتقال إلى التطبيق الجديد',
      say('A true notice of the bank never asks for a PIN, a code or money. It names no link to open.', 'الإشعار الحقيقي من البنك لا يطلب رقماً سرياً أو رمزاً أو مالاً. ولا يذكر رابطاً للفتح.'),
      phone('phone', 'Phone number', 'رقم الهاتف'), agree('terms', 'I accept the terms.', 'أوافق على الشروط.'),
      say('If you already moved, sign in. If the old system cannot be reached, try later.', 'إذا انتقلت سابقاً فسجل الدخول. إذا تعذر الوصول إلى النظام القديم فحاول لاحقاً.'),
      go('PIN and phone', 'الرقم السري والهاتف', 'pin-choice'),
      main=do('Start the switch', 'ابدأ الانتقال', 'migration.StartSwitch', main=True))
