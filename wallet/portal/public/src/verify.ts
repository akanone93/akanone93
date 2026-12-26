// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** BP-90: the fields of a document and its present state, to compare with the paper. */
import { el, facts, field, form, region, warning } from '@wallet/portal-kit/public';
import { certificateOf, documentOf, type Found } from './documents';
import type { View } from './route';

const UNKNOWN = 'Not known to this institution';

/** A short code is typed; anything longer is the token of the printed code. */
const requestOf = (code: string) => (code.length <= 16 ? { shortCode: code } : { token: code });

function shown(found: Found): Node[] {
  return [
    ...(found.undone ? [warning(`${found.undone}. The money did not stay.`)] : []),
    el('h2', 'Genuine'),
    facts(found.rows),
  ];
}

export const verify: View = (root, call, fromAddress) => {
  const result = region();
  const entry = field('Short code, printed below the picture on the document', 'text', 128);
  let asked = 0;
  const check = async (code: string) => {
    const mine = ++asked;
    result.show(el('p', 'Looking'));
    // Both are asked every time, so that no kind of code takes longer than another.
    const [paper, deposit] = await Promise.all([
      call('AccountService/VerifyDocument', requestOf(code)),
      call('SavingsService/VerifyCertificate', { code }),
    ]);
    if (mine !== asked) return;
    const found =
      (paper.kind === 'ok' ? documentOf(paper.value) : null) ??
      (deposit.kind === 'ok' ? certificateOf(deposit.value) : null);
    if (found) result.show(...shown(found));
    else if (paper.kind === 'none' || deposit.kind === 'none') result.show(el('p', 'Not known yet. Try again.'));
    else result.show(el('h2', UNKNOWN));
  };
  const send = () => {
    const code = entry.input.value.trim();
    if (/^[\w-]{4,128}$/.test(code)) check(code);
    else result.show(el('h2', UNKNOWN));
  };
  root.replaceChildren(el('h1', 'Check a document'), form('Check', send, entry), result.node);
  if (fromAddress) check(fromAddress);
};
