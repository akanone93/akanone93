# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
"""Pages of the plugin home."""

from book import t, ta, x, T, TITLE
from pages import page, pages
from widgets import *
from reads import OUT, READS

H = 'home'
T('home.send', 'Send', 'إرسال'); T('home.pay', 'Pay', 'دفع'); T('home.cash', 'Cash', 'نقد'); T('home.balance', 'Balance', 'الرصيد')
def totals():
    return node('ForEach', {'items': x('data.accounts.value?.totals ?? []')}, slots={'item': node('MoneyText', {'value': x('item')}, testId='total')})
def actions(extra=()):
    return [button(t('home.' + k), later(), money=True, test=k) for k in ('send', 'pay', 'cash')] + list(extra)
READS['home']['capabilities'] = 'config.GetCapabilities'
OUT['config.GetCapabilities'] = 'features'


def services():
    """A button for each service; a service that the capabilities do not name is not shown."""
    out = []
    for feature, route, en, ar in (('cards', 'cards-list', 'Cards', 'البطاقات'), ('loans', 'loans-home', 'Loans', 'القروض'),
                                   ('save', 'save-home', 'Savings', 'الادخار'), ('insights', 'insights-home', 'Insights', 'تحليلات'),
                                   ('inbox', 'inbox-list', 'Inbox', 'الوارد'), ('security', 'security-overview', 'Security', 'الأمان'),
                                   ('migration', 'home-moved', 'What was moved', 'ما تم نقله'), ('window', 'home-window', 'Islamic window', 'النافذة الإسلامية')):
        b = button(T('home.service-' + feature, en, ar), nav(route), 'OutlinedButton', test='service-' + feature)
        has = 'data.capabilities.value?.features'
        b['visible'] = x('%s != null && "%s" in %s' % (has, feature, has))
        out.append(b)
    return out


page(H, 'overview', TITLE('home', 'Home', 'الرئيسية'), [
    text(t('home.balance'), header=True), totals(), gap(), *actions(), *services(), gap(),
    button(T('home.simple', 'Simple view', 'العرض المبسط'), nav('simple'), 'TextButton', test='simple'),
    text(T('home.latest', 'Latest movements', 'أحدث العمليات'), header=True),
    rows('movements', 'movements', 'item.reference', 'item.state', trailing='item.total')],
    src='accounts', as_of=True, islist='totals')
page(H, 'simple', TITLE('simple', 'Simple view', 'العرض المبسط'), [
    *actions([button(t('home.balance'), nav('home'), money=False, test='balance')]), gap(), totals(), gap(),
    button(T('home.standard', 'Back to the full view', 'العودة إلى العرض الكامل'), nav('home', mode='replace'), 'TextButton', test='standard')],
    src='accounts', as_of=True, islist='totals')
next(p for p in pages['home'] if p['key'] == 'overview')['route'] = 'home'

# ---- the services of the customer ----
from dsl import *  # noqa: E402

plugin('home')
sheet('practice', 'Practice payment', 'دفعة تدريبية',
      head('Practice', 'تدريب'),
      say('Practice: no money moves and nothing is recorded.', 'تدريب: لا ينتقل مال ولا يسجل شيء.'),
      say('Practice: choose a person, type an amount, check the name, then confirm.', 'تدريب: اختر شخصاً واكتب المبلغ وتحقق من الاسم ثم أكد.'),
      main=go('Finish practice', 'أنه التدريب', 'home', main=True))

sheet('window', 'Islamic window', 'النافذة الإسلامية',
      say('Contract types in plain words: safekeeping, partnership and sale at a stated profit. Open products can block the switch.', 'أنواع العقود بكلمات بسيطة: الأمانة والمشاركة والبيع بربح معلوم. المنتجات المفتوحة قد تمنع التحويل.'),
      fetch('reach.GetWindowOffer', show_=[]),
      text('windowCode', 'Window', 'النافذة'), text('terms', 'Document version', 'نسخة الوثيقة'), agree('agreed', 'I accept the approval document.', 'أوافق على وثيقة الاعتماد.'),
      main=after(do('Switch', 'تحويل', 'reach.SwitchWindow', {'windowCode': '$windowCode', 'terms': '$terms'}, main=True), 'page.agreed'))

sheet('moved', 'What was moved', 'ما تم نقله',
      say('Check payees, schedules and billers. Old history is marked "from the old app".', 'تحقق من المستفيدين والجداول والمفوترين. السجل القديم معلم بأنه من التطبيق القديم.'),
      listing('account.List', 'accounts', 'nickname', 'maskedNumber'),
      listing('movement.List', 'movements', 'reference', 'state', 'total'),
      say('You can go back until the last date shown in your notice. After that the button does not work.', 'يمكنك العودة حتى آخر تاريخ في إشعارك. بعده لا يعمل الزر.'),
      main=do('Go back to the old app', 'العودة إلى التطبيق القديم', 'migration.GoBack', main=True))

sheet('search', 'Search', 'بحث',
      text('query', 'Search', 'بحث'),
      fetch('account.Search', {'query': '$query'}, rows=[('entries', 'counterpartyName', 'state', 'amount', ('accounts-entry', {'entryId': 'id', 'movementId': 'movementId'}))],
            ask=('Search my movements', 'ابحث في عملياتي')),
      say('No result? Try another word.', 'لا نتيجة؟ جرب كلمة أخرى.'),
      go('Search people', 'ابحث عن أشخاص', 'send-receiver'), go('Search services', 'ابحث عن خدمات', 'pay-billers'), go('Search help', 'ابحث في المساعدة', 'inbox-help'))

sheet('customise', 'My start page', 'صفحتي الرئيسية',
      say('When amounts are hidden, every page and every message shows dots until you show them again.', 'عندما تكون المبالغ مخفية تظهر كل صفحة ورسالة نقاطاً حتى تظهرها من جديد.'),
      fetch('account.GetPreferences', texts=('preferences.startSections', 'preferences.quickActions')),
      switch('hide', 'Hide amounts', 'أخف المبالغ'), switch('widget', 'Show amounts outside the app', 'أظهر المبالغ خارج التطبيق'),
      main=do('Save', 'حفظ', 'account.SetPreferences', {'preferences.amountsHidden': '$hide', 'preferences.widgetAmounts': '$widget', 'preferences.startSections': '$preferencesStartSections', 'preferences.quickActions': '$preferencesQuickActions'}, main=True))
