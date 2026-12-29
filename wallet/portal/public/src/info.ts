// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** BP-95: faults, help and state. Fees and rates have no interface description yet. */
import { button, el, field, form, plain, region } from '@wallet/portal-kit/public';
import type { Call } from './call';
import { articleOf, articlesOf, noticesOf } from './documents';
import type { View } from './route';

const language = 'en';
const NONE = 'Not known at the moment.';

async function state(call: Call, into: ReturnType<typeof region>) {
  const answer = await call('SupportService/GetServiceState', { language });
  const notices = answer.kind === 'ok' ? noticesOf(answer.value) : null;
  if (!notices) into.show(el('p', NONE));
  else if (notices.length === 0) into.show(el('p', 'No fault and no planned work is published.'));
  else into.show(el('ul', ...notices.map((n) => el('li', plain(n.text), ` · from ${n.from}`))));
}

async function article(call: Call, into: ReturnType<typeof region>, code: string) {
  const answer = await call('SupportService/GetArticle', { code, language });
  const found = answer.kind === 'ok' ? articleOf(answer.value) : null;
  if (found) into.show(el('h2', plain(found.title)), el('p', plain(found.body ?? '')));
  else into.show(el('p', 'This article cannot be shown.'));
}

export const info: View = (root, call, code) => {
  const faults = region();
  const help = region();
  const reading = region();
  const words = field('Search the help', 'search', 100);
  let asked = 0;
  const search = async () => {
    const mine = ++asked;
    const query = words.input.value.trim();
    const answer = await call('SupportService/SearchHelp', query ? { query, language } : { language });
    if (mine !== asked) return;
    const found = answer.kind === 'ok' ? articlesOf(answer.value) : null;
    if (!found) help.show(el('p', NONE));
    else if (found.length === 0) help.show(el('p', 'No article was found.'));
    else {
      const items = found.map((a) =>
        el(
          'li',
          button(a.title, () => article(call, reading, a.code)),
        ),
      );
      help.show(el('ul', ...items));
    }
  };
  root.replaceChildren(
    el('h1', 'Fees, help, state'),
    el('h2', 'State of the services'),
    faults.node,
    el('h2', 'Fees and rates'),
    el('p', 'The fees cannot be shown here at the moment.'),
    el('h2', 'Help'),
    form('Search', search, words),
    reading.node,
    help.node,
  );
  state(call, faults);
  if (code) article(call, reading, code);
};
