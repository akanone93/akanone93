// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** BP-91: the invoice behind a link. It starts no payment (PRT-564). */
import { el, facts, plain, region, warning } from '@wallet/portal-kit/public';
import { type Invoice, invoiceOf } from './documents';
import type { View } from './route';

/** The same words for an unknown, an ended and a foreign link (PRT-562). */
const GONE = 'This invoice cannot be shown any more. Ask the company';

function lines(invoice: Invoice): HTMLElement {
  const items = invoice.lines.map((line) => el('li', plain(line.what), ` · ${line.count} × ${line.price}`));
  return el('ul', ...items);
}

const next = (state: string): Node =>
  state === 'Paid' || state === 'Cancelled'
    ? warning(state === 'Paid' ? 'Paid. Do not pay it again.' : 'Cancelled. Do not pay it.')
    : el('p', 'To pay, open the app of your institution. It finds the name of the receiver itself and shows it again.');

export const invoice: View = async (root, call, code) => {
  const result = region();
  root.replaceChildren(el('h1', 'Invoice'), result.node);
  result.show(el('p', 'Looking'));
  const answer = code ? await call('BusinessService/OpenInvoice', { linkToken: code }) : null;
  const found = answer?.kind === 'ok' ? invoiceOf(answer.value) : null;
  if (found) {
    result.show(
      el('h2', found.state),
      next(found.state),
      lines(found),
      facts(found.rows),
      el('p', 'Something is wrong with this invoice? Ask the company, or call your institution.'),
    );
  } else result.show(el('p', answer?.kind === 'none' ? 'Not known yet. Load the page again.' : GONE));
};
