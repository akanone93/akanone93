// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { en } from '../messages/en';

/** What a pasted text is, by its complete form alone. The server decides what may be opened. */
const SIGNS = '[0-9A-HJKMNP-TV-Z]';
const REFERENCE = new RegExp(`^${SIGNS}{4}-?${SIGNS}{4}-?${SIGNS}{3}$`, 'i');
export function recognise(text: string) {
  const t = text.trim();
  const id = /^([a-z]{3})_[0-9a-hjkmnp-tv-z]{26}$/.exec(t);
  if (id) return en.frame.kind[id[1] as keyof typeof en.frame.kind];
  if (REFERENCE.test(t)) return en.frame.reference;
  if (/^\+[0-9]{12}$/.test(t)) return en.frame.phone;
  if (/^WLT-[0-9]{4}$/i.test(t)) return en.frame.error;
  return undefined;
}
