# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
"""The words a page is described with. Elements declare what they need; sheet() puts the page together."""

import re

from book import t, x
from contract import MESSAGES, camel, OPERATIONS, PERSONAL, MARKED, SERVICE, instant, operation
from labels import ACTS, ROWS
from pages import page, pages
from reads import OUT, READS
from emit import walk
from widgets import button, call, gap, node, step
import sources

REGISTER = sources.read_acts(__import__('book').WALLET)
MONEY = {'savings.OpenDeposit', 'savings.CloseDeposit', 'savings.BuyPolicy', 'card.AnswerOnlineApproval'}
ENUMS = set(re.findall(r'^\s+([A-Z][A-Z0-9_]+) = \d+;', ''.join(
    f.read_text() for f in sorted((__import__('book').WALLET / 'proto/wallet/v1').glob('*.proto'))), re.M))
ENGLISH = {}
EPOCH = '2000-01-01T00:00:00Z'
CTX = {'plugin': '', 'state': {}, 'init': [], 'source': None, 'as_of': False, 'writes': False, 'fetch': None, 'check': None}


def plugin(key):
    CTX['plugin'] = key


def words(en, ar):
    """A translation of the plugin, keyed by its English words."""
    slug = re.sub(r'[^a-z0-9]+', '-', en.lower()).strip('-')[:60].rstrip('-')
    key = '%s.%s' % (CTX['plugin'], slug)
    found = t(key, en, ar)
    assert ENGLISH.setdefault(key, (en, ar)) == (en, ar), 'two texts share the key ' + key
    return found


def secret(name, kind='string'):
    return kind.startswith('money') or bool(PERSONAL.search(name)) or name in MARKED


def var(name, kind, default):
    if name not in CTX['state'] or CTX['state'][name][1] is None:
        CTX['state'][name] = (name, kind, default, secret(name, kind or 'string'))
    return 'page.' + name


def write(name, value='event'):
    return {'steps': [step('setState', 'write', {'path': 'page.' + name, 'value': x(value)})]}


def say(en, ar):
    return node('Text', {'data': words(en, ar)})


def head(en, ar):
    return node('Text', {'data': words(en, ar)}, semantics={'header': True})


# ---- inputs ----
def text(name, en, ar):
    var(name, 'string', '')
    return node('TextField', {'value': x('page.' + name), 'decoration': {'labelText': words(en, ar)}},
                testId=name, events={'onChanged': write(name)}, semantics={'label': words(en, ar)})


def amount(name, en, ar, currency='EUR'):
    var(name, 'money?', None)
    return node('AmountInput', {'label': words(en, ar), 'currency': currency}, testId=name,
                events={'onChanged': write(name)})


def phone(name, en, ar):
    var(name, 'string', '')
    return node('PhoneInput', {'label': words(en, ar), 'value': x('page.' + name),
                               'invalidMessage': words('Enter a valid phone number.', 'أدخل رقم هاتف صحيحاً.')},
                testId=name, events={'onChanged': write(name)})


def code(name, en, ar):
    var(name, 'string', '')
    return node('OtpInput', {'length': 6, 'autofill': True}, testId=name, semantics={'label': words(en, ar)},
                events={'onCompleted': write(name)})


def scanner(name, en, ar):
    """The camera of the platform; the page keeps only the text it read."""
    var(name, 'string', '')
    return node('QrScanner', {'semanticLabel': words(en, ar)}, testId='scanner', events={'onDetected': write(name, 'event.value')})


def switch(name, en, ar):
    var(name, 'bool', False)
    return node('SwitchListTile', {'value': x('page.' + name)}, testId=name, events={'onChanged': write(name)},
                slots={'title': say(en, ar)})


def agree(name, en, ar):
    var(name, 'bool', False)
    return node('ConsentCheckbox', {'label': words(en, ar), 'documentVersion': '1', 'value': x('page.' + name)},
                testId=name, events={'onChanged': write(name)})


def date(name, en, ar):
    var(name, 'date?', None)
    return column(head(en, ar), node('DualCalendarDatePicker', {'value': x('page.' + name)}, testId=name,
                                     events={'onChanged': write(name)}, semantics={'label': words(en, ar)}))


def number(name, en, ar):
    var(name, 'int', 1)
    return column(say(en, ar), node('QuantityStepper', {'value': x('page.' + name)}, testId=name,
                                    events={'onChanged': write(name)}, semantics={'label': words(en, ar)}))


def pick(name, en, ar, *choices):
    """One of a few values of the proto, each with its words."""
    assert all(c[0] in ENUMS for c in choices if c[0].isupper()), choices
    var(name, 'string', '')
    tiles = [node('RadioListTile', {'value': value, 'groupValue': x('page.' + name)}, testId='%s-%d' % (name, i),
                  events={'onChanged': write(name, 'event ?? ""')}, slots={'title': say(e, a)}) for i, (value, e, a) in enumerate(choices)]
    return column(head(en, ar), *tiles)


def column(*children, visible=None):
    col = node('Column', {'crossAxisAlignment': 'stretch'}, visible=visible)
    col['children'] = list(children)
    return col


# ---- values ----
def show(expr, kind='string', visible=None):
    if kind == 'money':
        return node('MoneyText', {'value': x(expr)}, visible=x(visible or expr + ' != null'))
    value = 'string(%s)' % expr if kind in ('date', 'int') else expr
    return node('Text', {'data': x(value)}, visible=x(visible) if visible else None)


def field(en, ar, expr, kind='string'):
    return column(head(en, ar), show(expr, kind))


def table(expr, rows):
    """Plain words for the codes of a module; a code without words is shown as it came."""
    assert all(r[0] in ENUMS for r in rows), rows
    shown = [node('Text', {'data': words(e, a)}, visible=x('%s == "%s"' % (expr, value))) for value, e, a in rows]
    other = ' && '.join('%s != "%s"' % (expr, value) for value, _, _ in rows)
    return column(*shown, show(expr, visible=other))


def tile(item, title, sub=None, money=None, to=None):
    slots = {'title': node('Text', {'data': x('%s.%s' % (item, title))} if title else {'data': words('Total', 'المجموع')})}
    if sub:
        slots['subtitle'] = node('Text', {'data': x('%s.%s' % (item, sub))})
    if money:
        slots['trailing'] = node('MoneyText', {'value': x('%s.%s' % (item, money))})
    for slot, name in (('title', title), ('subtitle', sub)):
        if name and (instant(name) or name.endswith(('On', 'Date'))) and instant(name):
            slots[slot]['props']['data'] = x('string(%s.%s)' % (item, name))
    events = {'onTap': {'steps': navigate(to[0], to[1], item)}} if to else None
    return node('ListTile', slots=slots, events=events, semantics={'label': words('Open this entry', 'افتح هذا العنصر')})


def navigate(route, params, item='item'):
    given = {k: x(ref(v, item)) for k, v in (params or {}).items()}
    return [step('navigate', 'go', {'route': route, **({'params': given} if given else {})})]


def ref(value, item='item'):
    """`$name` is a state of the page, `@name` a parameter, anything else a field of the row."""
    if value.startswith('$'):
        return 'page.' + value[1:]
    return 'params.' + value[1:] if value.startswith('@') else '%s.%s' % (item, value)


# ---- reads ----
def listing(op, items, title, sub=None, money=None, to=None, mark=None, send=None):
    """A list in blocks: the platform keeps the cursor, the button asks for the next block."""
    mod, rpc = op.split('.')
    name = mod + rpc
    want = ' '.join('%s.%s' % (items, f) for f in [title, sub, money, mark and mark[0], *(to[1].values() if to else [])]
                    if f and f[0] not in '$@')
    OUT[op] = ' '.join(dict.fromkeys((OUT.get(op, '') + ' ' + want).split()))
    paged = 'nextPageToken' in MESSAGES[operation(op).response]
    READS.setdefault(CTX['plugin'], {})[name] = (op, items, paged)
    CTX['source'] = name
    CTX['islist'] = '*'
    more = [step('refreshData', 'more', {'source': name, 'more': True})]
    row = tile('item', title, sub, money, to)
    if mark:
        row['slots']['subtitle'] = node('Text', {'data': words(mark[1], mark[2])}, visible=x('item.' + mark[0]))
    lst = node('ForEach', {'items': x('data.%s.value ?? []' % name)}, slots={'item': row})
    children = [lst]
    if paged:
        children.append(button(words('More', 'المزيد'), more, 'TextButton', test='more-' + name.lower(),
                               enabled='data.%s.hasMore' % name))
    return column(*children)


def fetch(op, send=None, show_=(), rows=(), ask=None, hold=(), texts=(), visible=None):
    """Asks once when the page opens. Fields of the list stand at once; the answer replaces them."""
    steps, shown = [], []
    OUT.setdefault(op, '')
    want = OUT[op].split()
    for path, en, ar, *kind in show_:
        kind = kind[0] if kind else 'string'
        name = path.split('.')[-1]
        want.append(path)
        if name in CTX['state'] and CTX['state'][name][1] == 'money?':
            name += 'Shown'
        place = var(name, {'money': 'money', 'date': 'dateTime', 'bool': 'bool', 'int': 'int'}.get(kind, 'string'),
                    {'money': {'amount': '0.00', 'currency': 'EUR'}, 'date': EPOCH, 'bool': False, 'int': 0}.get(kind, ''))
        source = 'steps.call.output?.%s' % path.replace('.', '?.')
        steps.append((name, '%s ?? %s' % (source, place)))
        if kind == 'money':
            known = var(name + 'Known', 'bool', False)
            steps.append((name + 'Known', '%s != null' % source))
            shown.append(column(head(en, ar), show(place, kind, known), visible=x(known)))
        elif kind == 'bool':
            shown.append(column(head(en, ar), visible=x(place)))
        else:
            visible = '%s > dateTime("%s")' % (place, EPOCH) if kind == 'date' else None
            shown.append(column(head(en, ar), show(place, kind, visible)))
    for path in hold:
        # Kept for the next call of the page and never shown.
        want.append(path)
        name = path.split('.')[-1]
        steps.append((name, 'steps.call.output?.%s ?? ""' % path.replace('.', '?.')))
        var(name, 'string', '')
    for path in texts:
        want.append(path)
        first, *others = path.split('.')
        name = first + ''.join(part[0].upper() + part[1:] for part in others)
        CTX['state'].setdefault(name, (name, 'list<string>', [], secret(name)))
        steps.append((name, 'steps.call.output?.%s ?? []' % path.replace('.', '?.')))
        shown.append(node('ForEach', {'items': x('page.' + name)}, slots={'item': node('Text', {'data': x('item')})}))
    for items, title, sub, money, *to in rows:
        fields = [f for f in (title, sub, money, *(to[0][1].values() if to else [])) if f and f[0] not in '$@']
        want += ['%s.%s' % (items, f) for f in fields]
        name = items.split('.')[-1]
        CTX['state'].setdefault(name, (name, 'list<%s>' % row_type(op, items), [], True))
        steps.append((name, 'steps.call.output?.%s ?? []' % items.replace('.', '?.')))
        shown.append(node('ForEach', {'items': x('page.' + name)},
                          slots={'item': tile('item', title, sub, money, to[0] if to else None)}))
    OUT[op] = ' '.join(dict.fromkeys(want))
    then = [step('setState', 's%d' % i, {'path': 'page.' + n, 'value': x(v)}) for i, (n, v) in enumerate(steps)]
    for this, after in zip(then, then[1:]):
        this['next'] = after['id']
    read = call(op, inputs(send or {}), [dict(s) for s in then] or None)
    kind = next(s for s in read if s['id'] == 'kind')
    kind['input']['value'] = x('steps.call.error?.status == 403 ? "denied" : "refused"')
    if ask:
        # What the person starts is never sent again by a retry or by the check of a lost answer.
        return column(button(words(*ask), read, 'OutlinedButton', test='show'), *shown, visible=x(visible) if visible else None)
    CTX['check'] = call(op, inputs(send or {}), then or None)
    CTX['fetch'] = CTX['init'] = read
    return column(*shown)


def row_type(op, items):
    mod, rpc = op.split('.')
    return camel(CTX['plugin']) + mod.title() + rpc + 'Out' + ''.join(p[0].upper() + p[1:] for p in items.split('.'))


def inputs(send):
    """Dotted names become nested messages, as the proto has them."""
    out = {}
    for name, value in send.items():
        cur = out
        *path, last = name.split('.')
        for part in path:
            # `values[]` is a list with this one message.
            cur = cur.setdefault(part[:-2], [{}])[0] if part.endswith('[]') else cur.setdefault(part, {})
        if str(value)[:1] == '$' and CTX['state'].get(value[1:], ('', ''))[1] == 'date?' and not instant(last):
            cur[last] = x('%s == null ? "" : string(%s)' % (ref(value), ref(value)))
        elif str(value)[:1] in ('$', '@'):
            cur[last] = x('[%s]' % ref(value) if last in ('messageIds', 'movementIds', 'openingCount', 'closingCount', 'evidence') else ref(value))
        else:
            cur[last] = value
    return out


# ---- actions ----
def go(en, ar, route, params=None, main=False, visible=None):
    node_ = button(words(en, ar), navigate(route, params), 'FilledButton' if main else 'OutlinedButton',
                   test=route if not params else route + '-go')
    if visible:
        node_['visible'] = x(visible)
    return node_


def acts_of(op):
    return sorted(REGISTER.get(op, []))


def do(en, ar, op, send=None, main=False, to=None, keep=()):
    """An action of the module. After a lost answer it stays off until the state has been asked for."""
    for name, value in (send or {}).items():
        if str(value).startswith('$') and value[1:] not in CTX['state']:
            var(value[1:], None, '')
    then = []
    if keep:
        OUT[op] = ' '.join(dict.fromkeys((OUT.get(op, '') + ' ' + ' '.join(keep)).split()))
        for i, path in enumerate(keep):
            name = path.split('.')[-1]
            var(name, 'string', '')
            then.append(step('setState', 'k%d' % i, {'path': 'page.' + name, 'value': x('steps.call.output?.%s ?? ""' % path.replace('.', '?.'))}))
        for this, after in zip(then, then[1:]):
            this['next'] = after['id']
    elif to:
        then = navigate(to[0], None)
        if len(to) > 1:
            OUT[op] = ' '.join(dict.fromkeys((OUT.get(op, '') + ' ' + ' '.join(to[1].values())).split()))
            then[0]['input']['params'] = {k: x('steps.call.output?.%s ?? ""' % v.replace('.', '?.')) for k, v in to[1].items()}
    else:
        then = [step('showSnackbar', 'ok', {'message': t('common.done', 'Done.', 'تم.')})]
    CTX['writes'] = True
    moves = op in MONEY or op.startswith('movement.')
    label = words(en, ar)
    node_ = button(label, call(op, inputs(send or {}), then), 'FilledButton' if main else 'OutlinedButton',
                   money=moves, test=op.split('.')[1].lower(),
                   enabled=None if moves else 'page.failureKind != "unknown"')
    acts = acts_of(op)
    if acts or operation(op).needs_approval:
        rows = []
        for name, value in (send or {}).items():
            leaf = name.split('.')[-1]
            if leaf in ROWS:
                t('confirm.' + re.sub(r'([A-Z])', r'-\1', leaf).lower(), *ROWS[leaf])
                rows.append({'key': leaf, 'value': x(ref(value)) if str(value)[:1] in ('$', '@') else value})
        for act in acts:
            t('confirm.' + act.replace('_', '-').replace(':', '.'), *ACTS[act])
        node_['x-confirm'] = {'function': 'confirmation', 'acts': acts, 'method': 'either', 'challenge': 'application',
                              'verify': 'application', 'rows': rows}
    return node_


def soon(en, ar, marker=None):
    """A step that waits for a function of the platform: it says so and does nothing."""
    from widgets import later
    node_ = button(words(en, ar), later(), 'OutlinedButton', test=re.sub(r'[^a-z]+', '-', en.lower()).strip('-'))
    if marker:
        node_[marker] = {'function': {'x-faceCapture': 'face-capture', 'x-secretInput': 'secret-input'}[marker]}
    return node_


def sheet(key, en, ar, *body, main=None, params=(), route=None, secure=True, state_route=None):
    owner = CTX['plugin']
    body = list(body)
    given = []
    for name in params:
        kind = 'string'
        if name.endswith(':$?'):
            name, kind = name[:-3], 'money?'
        elif name.endswith(':$'):
            name, kind = name[:-2], 'money'
        mock = {'amount': '0.00', 'currency': 'EUR'} if kind.startswith('money') else 'mock'
        given.append((name, kind, mock, secret(name, kind)))
    first = pages[owner][0]['route'] if pages.get(owner) else None
    if CTX['writes']:
        again = navigate(state_route, None) if state_route else CTX['check']
        if not again and CTX['source']:
            again = [step('refreshData', 'again', {'source': CTX['source']}, onSuccess='known', onError='still'),
                     step('setState', 'known', {'path': 'page.failureKind', 'value': ''}, next='end'),
                     step('stop', 'still'), step('stop', 'end')]
        if not again:
            again = navigate(first or 'home', None)
        check = button(words('Check what happened', 'تحقق مما حدث'), again, 'OutlinedButton', test='check')
        check['visible'] = x('page.failureKind == "unknown"')
        body.insert(0, check)
    before = len(pages.get(owner, []))
    page(owner, key, t('title.%s.%s' % (owner, key), en, ar), body, src=CTX['source'], secure=secure,
         islist=CTX.pop('islist', None), params=given or None, state=[(n, k or 'string', d, s) for n, k, d, s in CTX['state'].values()], init=CTX['init'] or None, main=main)
    if CTX['fetch']:
        for item in walk(pages[owner][before]):
            if item.get('testId') == 'state-error':
                item['events'] = {'onRetry': {'steps': CTX['fetch']}}
    pages[owner][before]['route'] = route or '%s-%s' % (owner, key)
    CTX.update(state={}, init=[], source=None, writes=False, fetch=None, check=None)


def pause(seconds):
    """A wait with its sentence; `page.waited` is true when it is over."""
    var('waited', 'bool', False)
    steps = [step('delay', 'wait', {'duration': seconds * 1000}, next='waited'),
             step('setState', 'waited', {'path': 'page.waited', 'value': True})]
    if CTX['init']:
        steps[1]['next'] = CTX['init'][0]['id']
    CTX['init'] = [*steps, *CTX['init']]
    return column(say('Wait a moment before you choose.', 'انتظر لحظة قبل أن تختار.'), visible=x('!page.waited'))


def after(node_, condition):
    node_.setdefault('props', {})['enabled'] = x('%s && page.failureKind != "unknown"' % condition)
    return node_


def count(name, en, ar):
    """A count of cash that must be typed: nothing is sent as zero before it was."""
    var(name, 'money', {'amount': '0.00', 'currency': 'EUR'})
    var(name + 'Typed', 'bool', False)
    steps = [step('setState', 'write', {'path': 'page.' + name, 'value': x('event')}, next='typed'),
             step('setState', 'typed', {'path': 'page.%sTyped' % name, 'value': True})]
    return node('AmountInput', {'label': words(en, ar), 'currency': 'EUR'}, testId=name,
                events={'onChanged': {'steps': steps}})
