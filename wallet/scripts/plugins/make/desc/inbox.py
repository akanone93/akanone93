# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
"""Pages of the plugin inbox."""

from dsl import *

plugin('inbox')
sheet('list', 'Inbox', 'الوارد',
      text('search', 'Search', 'بحث'), say('Without a connection the last list is shown.', 'دون اتصال تظهر آخر قائمة.'),
      listing('message.ListInbox', 'messages', 'subjectRef', 'createdAt', to=('inbox-message', {'messageId': 'id'})),
      go('Settings', 'الإعدادات', 'inbox-preferences'), go('Help', 'مساعدة', 'inbox-help'), go('A question for you', 'سؤال لك', 'inbox-information-request'),
      text('messageId', 'Message', 'الرسالة'),
      main=do('Mark as read', 'ضع علامة مقروء', 'message.MarkRead', {'messageIds': '$messageId'}, main=True))

sheet('message', 'Message', 'رسالة',
      fetch('message.GetMessage', {'messageId': '@messageId'}, show_=[('message.topic', 'Topic', 'الموضوع'), ('message.createdAt', 'Sent', 'أرسلت', 'date'), ('letter.documentRef', 'Document', 'المستند'), ('letter.confirmedAt', 'Confirmed', 'أكدت', 'date')]),
      go('Open document', 'افتح المستند', 'inbox-document', {'messageId': '@messageId', 'documentRef': '$documentRef'}),
      agree('read', 'I have read this letter.', 'قرأت هذه الرسالة.'),
      main=do('Confirm reading', 'أكد القراءة', 'message.ConfirmRead', {'messageId': '@messageId'}, main=True),
      params=('messageId',))

sheet('document', 'Document', 'مستند',
      fetch('message.GetDocument', {'messageId': '@messageId', 'documentRef': '@documentRef'}, show_=[('validFrom', 'Valid from', 'صالح من'), ('validUntil', 'Valid until', 'صالح حتى')]),
      say('A document that cannot be opened is not shown. Ask for help.', 'المستند الذي لا يفتح لا يعرض. اطلب المساعدة.'),
      soon('Save or share', 'حفظ أو مشاركة'),
      params=('messageId', 'documentRef'))

sheet('preferences', 'Message settings', 'إعدادات الرسائل',
      fetch('message.GetPreferences', show_=[('emailState', 'Email', 'البريد'), ('etag', 'Version', 'النسخة')], rows=[('preferences', 'topic', None, None)]),
      say('Some channels cannot be turned off. If push is blocked, allow it in the phone settings.', 'بعض القنوات لا يمكن إيقافها. إذا كانت الإشعارات محظورة فاسمح بها من إعدادات الهاتف.'),
      main=do('Confirm my email', 'أكد بريدي', 'message.ConfirmEmail', main=True))


sheet('help', 'Help', 'مساعدة',
      text('query', 'What do you need?', 'ماذا تحتاج؟'),
      fetch('support.SearchHelp', {'query': '$query'}, ask=('Find help', 'ابحث عن مساعدة'), rows=[('notices', 'text', 'state', None), ('articles', 'title', 'body', None)]),
      text('code', 'Article', 'المقال'),
      do('It helped', 'أفادني', 'support.RateArticle', {'code': '$code', 'helped': True}),
      do('It did not help', 'لم يفدني', 'support.RateArticle', {'code': '$code', 'helped': False}),
      go('Call', 'اتصال', 'inbox-call'), go('Complain', 'شكوى', 'inbox-complaint'), go('My cases', 'قضاياي', 'inbox-cases'),
      main=go('Talk to us', 'تحدث إلينا', 'inbox-conversation', main=True))

sheet('conversation', 'Conversation', 'محادثة',
      say('Automatic answers are marked. You can always ask for a person.', 'الردود الآلية معلمة. يمكنك دائماً طلب شخص.'),
      say('Never send a PIN or a code. Nobody here asks for one.', 'لا ترسل رقماً سرياً أو رمزاً أبداً. لا أحد هنا يطلبه.'),
      fetch('support.StartConversation', ask=('Start a conversation', 'ابدأ محادثة'), show_=[('conversation.conversationId', 'Conversation', 'المحادثة'), ('hours.openNow', 'Open now', 'مفتوح الآن', 'bool'), ('hours.expectedWait', 'Expected wait', 'الانتظار المتوقع')]),
      text('note', 'Your message', 'رسالتك'), switch('attach', 'Attach what I was doing', 'أرفق ما كنت أفعله'), soon('Add a file or voice', 'أضف ملفاً أو صوتاً'),
      do('Speak with a person', 'تحدث مع شخص', 'support.SendMessage', {'conversationId': '$conversationId', 'askPerson': True}),
      main=do('Send', 'إرسال', 'support.SendMessage', {'conversationId': '$conversationId', 'text': '$note'}, main=True))

sheet('call', 'Call us', 'اتصل بنا',
      fetch('support.GetCallState', show_=[('institutionCalling', 'The bank is calling you now', 'البنك يتصل بك الآن', 'bool'), ('confirmationId', 'Call to confirm', 'مكالمة للتأكيد')]),
      say('A call code expires. If no call is open, the caller is not us.', 'رمز المكالمة ينتهي. إذا لم تكن هناك مكالمة مفتوحة فالمتصل ليس نحن.'),
      do('Call me back', 'عاودوا الاتصال بي', 'support.RequestCallback', {'topic': '$topic'}), text('topic', 'About what', 'بخصوص ماذا'),
      do('Confirm it is me', 'أكد أنني أنا', 'support.AnswerCallConfirmation', {'confirmationId': '$confirmationId', 'confirmed': True}),
      do('This is not me', 'ليست أنا', 'support.AnswerCallConfirmation', {'confirmationId': '$confirmationId', 'confirmed': False}),
      main=do('Call now', 'اتصل الآن', 'support.StartCall', {'topic': '$topic'}, main=True, keep=('number', 'callCode')))

sheet('cases', 'My cases', 'قضاياي',
      listing('support.ListOwnCases', 'cases', 'number', 'state', to=('inbox-complaint', {'complaintId': 'caseId'})),
      main=go('New complaint', 'شكوى جديدة', 'inbox-complaint', main=True))

sheet('complaint', 'Complaint', 'شكوى',
      fetch('support.GetComplaint', {'complaintId': '@complaintId'}, show_=[('complaint.number', 'Number', 'الرقم'), ('complaint.state', 'State', 'الحالة'), ('complaint.dueAt', 'Answer by', 'الرد قبل', 'date'), ('complaint.outcome', 'Outcome', 'النتيجة')]),
      say('If you disagree, you may also go to the outside body named in the answer.', 'إذا لم توافق يمكنك أيضاً اللجوء إلى الجهة الخارجية المذكورة في الرد.'),
      pick('category', 'About what', 'بخصوص ماذا', ('payment', 'A payment', 'دفعة'), ('card', 'A card', 'بطاقة'), ('service', 'Service', 'الخدمة')),
      text('note', 'What happened?', 'ماذا حدث؟'), soon('Add a file', 'أضف ملفاً'),
      do('Disagree and reopen', 'لا أوافق وأعد الفتح', 'support.ReopenComplaint', {'complaintId': '@complaintId', 'reason': '$note'}),
      do('Withdraw', 'سحب', 'support.WithdrawComplaint', {'complaintId': '@complaintId'}),
      main=do('Send complaint', 'أرسل الشكوى', 'support.OpenComplaint', {'category': '$category', 'description': '$note'}, main=True, keep=('complaint.number',)),
      params=('complaintId',))

sheet('dispute', 'Dispute', 'نزاع',
      fetch('support.GetDispute', {'disputeId': '@disputeId'}, show_=[('dispute.number', 'Number', 'الرقم'), ('dispute.state', 'State', 'الحالة'), ('dispute.dueAt', 'Answer by', 'الرد قبل', 'date'), ('dispute.resultAmount', 'Credit, not final', 'رصيد غير نهائي', 'money'), ('dispute.result', 'Result', 'النتيجة')]),
      say('If the time to object has passed, the request is refused. Block your card if you think it was stolen.', 'إذا انتهت مهلة الاعتراض فسيرفض الطلب. احظر بطاقتك إن ظننت أنها سرقت.'),
      text('kind', 'What is wrong?', 'ما المشكلة؟'), text('note', 'Your words', 'كلامك'),
      go('Block a card', 'احظر بطاقة', 'cards-list'),
      do('Appeal', 'استئناف', 'support.AppealDispute', {'disputeId': '@disputeId', 'reason': '$note'}),
      do('Answer the other side', 'رد على الطرف الآخر', 'support.AnswerDispute', {'disputeId': '@disputeId', 'statement': '$note', 'accept': False}),
      main=do('Open dispute', 'افتح النزاع', 'support.OpenDispute', {'movementId': '@movementId', 'kind': '$kind', 'note': '$note'}, main=True),
      params=('disputeId', 'movementId'))

sheet('information-request', 'A request from the bank', 'طلب من البنك',
      say('The bank needs this to finish the request.', 'يحتاج البنك هذا لإنهاء الطلب.'),
      fetch('risk.GetInformationRequest', show_=[('request.requestId', 'Request', 'الطلب'), ('request.answerBy', 'Answer by', 'الرد قبل'), ('request.state', 'State', 'الحالة'), ('request.movementId', 'Payment', 'الدفعة')]),
      text('note', 'Your explanation', 'توضيحك'), soon('Add a document', 'أضف مستنداً'),
      main=do('Send', 'إرسال', 'risk.AnswerInformationRequest', {'requestId': '$requestId', 'text': '$note', 'send': True}, main=True))
