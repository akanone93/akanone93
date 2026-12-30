# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
"""Pages of the plugin insights."""

from dsl import *

plugin('insights')
sheet('home', 'This month', 'هذا الشهر',
      say('Without your agreement no figures are made. You can give or end it under your consents.', 'دون موافقتك لا تحسب أرقام. يمكنك منحها أو إنهاؤها ضمن موافقاتك.'),
      fetch('insight.GetOverview', show_=[('state', 'State', 'الحالة'), ('asOf', 'As of', 'حتى', 'date')], rows=[('examples', 'category', None, 'amount')]),
      go('Spending', 'الإنفاق', 'insights-spending'), go('Forecast', 'التوقعات', 'insights-forecast'), go('Credit score', 'درجة الائتمان', 'insights-score'),
      go('Year in review', 'ملخص السنة', 'insights-year'), go('Consents', 'الموافقات', 'security-data-consents'),
      main=go('Budgets', 'الميزانيات', 'insights-budgets', main=True))

sheet('spending', 'Spending', 'الإنفاق',
      say('With little history the figures say less.', 'مع تاريخ قصير تقل دلالة الأرقام.'),
      listing('insight.GetSpending', 'entries', 'category', 'bookedOn', 'amount'),
      text('entryId', 'Entry', 'القيد'), text('category', 'New category', 'فئة جديدة'), switch('allOfReceiver', 'All of this receiver', 'كل ما لهذا المستلم'),
      soon('Export', 'تصدير'),
      main=do('Change category', 'تغيير الفئة', 'insight.SetCategory', {'entryId': '$entryId', 'category': '$category', 'allOfReceiver': '$allOfReceiver'}, main=True))

sheet('budgets', 'Budgets', 'الميزانيات',
      fetch('insight.ListBudgets', rows=[('budgets', 'category', 'state', 'spent')]),
      text('category', 'Category', 'الفئة'), amount('amount', 'Limit', 'الحد'), text('budgetId', 'Budget', 'الميزانية'), switch('paused', 'Paused', 'موقوفة'),
      do('Delete', 'حذف', 'insight.DeleteBudget', {'budgetId': '$budgetId'}),
      main=do('Save budget', 'حفظ الميزانية', 'insight.SetBudget', {'budgetId': '$budgetId', 'category': '$category', 'amount': '$amount', 'paused': '$paused'}, main=True))

sheet('forecast', 'Next 30 days', 'الثلاثون يوماً القادمة',
      say('This is an estimate. It can be incomplete.', 'هذا تقدير وقد يكون ناقصاً.'),
      fetch('insight.GetForecast', show_=[('incomplete', 'Incomplete', 'غير مكتمل', 'bool'), ('availableFrom', 'Available from', 'متاح من')], rows=[('days', 'date', None, 'expected')]),
      listing('insight.ListRecurring', 'recurring', 'receiverKey', 'nextDate', 'usualAmount'),
      text('recurringId', 'Repeating payment', 'دفعة متكررة'),
      do('Dismiss', 'تجاهل', 'insight.SetRecurring', {'recurringId': '$recurringId', 'decision': 'dismissed'}),
      main=do('Confirm', 'تأكيد', 'insight.SetRecurring', {'recurringId': '$recurringId', 'decision': 'confirmed'}, main=True))

sheet('score', 'Credit score', 'درجة الائتمان',
      say('The score comes from a credit bureau. If it cannot be reached, try later.', 'الدرجة من مكتب ائتمان. إذا تعذر الوصول إليه فحاول لاحقاً.'),
      fetch('insight.GetCreditScore', show_=[('score', 'Score', 'الدرجة', 'int'), ('scale', 'Out of', 'من', 'int'), ('asOf', 'As of', 'حتى', 'date')]),
      main=do('Ask again', 'اسأل من جديد', 'insight.GetCreditScore', {'refresh': True}, main=True))

sheet('year', 'Year in review', 'ملخص السنة',
      number('year', 'Year', 'السنة'),
      fetch('insight.GetYearSummary', {'year': '$year'}, ask=('Show', 'اعرض'), show_=[('savedMonthsTenths', 'Saved, in tenths of months', 'المدخر بأعشار الأشهر', 'int')], rows=[('totals', None, None, 'income')]),
      text('tipCode', 'Tip', 'نصيحة'),
      main=do('Hide this tip', 'أخف النصيحة', 'insight.DismissTip', {'tipCode': '$tipCode'}, main=True))
