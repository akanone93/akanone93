# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
"""Pages of the plugin business-tools (business.md)."""

from dsl import *

plugin('business-tools')
sheet('home', 'Business', 'الأعمال',
      fetch('business.GetPosition', show_=[('alertFloor', 'Warn below', 'نبهني تحت', 'money'), ('asOf', 'As of', 'حتى', 'date')], rows=[('wallets', 'walletId', None, 'balance')]),
      amount('floor', 'New warning amount', 'مبلغ التنبيه الجديد'), do('Save', 'حفظ', 'business.SetAlertFloor', {'alertFloor': '$floor'}),
      go('Files', 'الملفات', 'business-tools-files'), go('Invoices', 'الفواتير', 'business-tools-invoices'), go('Team', 'الفريق', 'business-tools-team'),
      main=go('Approvals', 'الموافقات', 'business-tools-approvals', main=True))

sheet('approvals', 'Waiting for you', 'بانتظارك',
      listing('business.ListWaiting', 'orders', 'kind', 'state', 'amount', to=('business-tools-order', {'orderId': 'orderId'})))

sheet('order', 'Order', 'الطلب',
      fetch('business.GetOrder', {'orderId': '@orderId'}, show_=[('order.kind', 'Kind', 'النوع'), ('order.state', 'State', 'الحالة'), ('order.contentVersion', 'Version', 'النسخة', 'int'), ('order.contentHash', 'Content mark', 'بصمة المحتوى')]),
      do('Refuse', 'رفض', 'business.DecideApproval', {'orderId': '@orderId', 'decision': 'refuse', 'contentVersion': '$contentVersion', 'contentHash': '$contentHash'}),
      do('Withdraw', 'سحب', 'business.WithdrawOrder', {'orderId': '@orderId'}),
      main=do('Approve', 'وافق', 'business.DecideApproval', {'orderId': '@orderId', 'decision': 'approve', 'contentVersion': '$contentVersion', 'contentHash': '$contentHash'}, main=True),
      params=('orderId',))

sheet('files', 'Payment files', 'ملفات الدفع',
      text('accountId', 'Account', 'الحساب'),
      fetch('business.ListFiles', {'accountId': '$accountId'}, ask=('Show files', 'اعرض الملفات'), rows=[('files', 'fileId', 'state', 'total')]),
      text('fileId', 'File', 'الملف'), soon('Add a file', 'أضف ملفاً'),
      do('Stop file', 'أوقف الملف', 'business.StopFile', {'fileId': '$fileId'}),
      do('Repeat failed lines', 'أعد الأسطر الفاشلة', 'business.RepeatFailedLines', {'fileId': '$fileId'}),
      main=do('Send file', 'أرسل الملف', 'business.SubmitFile', {'fileId': '$fileId'}, main=True))

sheet('invoices', 'Invoices', 'الفواتير',
      listing('business.ListInvoices', 'invoices', 'customerRef', 'state', 'open'),
      text('invoiceId', 'Invoice', 'الفاتورة'), switch('byMessage', 'Send as a message', 'أرسل كرسالة'),
      do('Cancel invoice', 'ألغ الفاتورة', 'business.CancelInvoice', {'invoiceId': '$invoiceId'}),
      main=do('Send invoice', 'أرسل الفاتورة', 'business.SendInvoice', {'invoiceId': '$invoiceId', 'byMessage': '$byMessage'}, main=True))

sheet('team', 'Team', 'الفريق',
      text('accountId', 'Account', 'الحساب'),
      fetch('business.ListUsers', {'accountId': '$accountId'}, ask=('Show team', 'اعرض الفريق'), rows=[('users', 'partyId', 'state', None)]),
      text('partyId', 'Person', 'الشخص'), text('reasonCode', 'Reason', 'السبب'),
      do('Suspend', 'أوقف مؤقتاً', 'business.SuspendUser', {'partyId': '$partyId', 'reasonCode': '$reasonCode'}),
      main=do('Remove person', 'أزل الشخص', 'business.RemoveUser', {'partyId': '$partyId', 'reasonCode': '$reasonCode'}, main=True))
