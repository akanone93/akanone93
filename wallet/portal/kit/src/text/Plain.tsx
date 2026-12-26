// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { en } from '../messages/en';

/** Signs that turn or hide the direction of what follows. They are shown, never obeyed. */
const TURNING = /[\u061c\u200e\u200f\u202a-\u202e\u2066-\u2069]/g;

/** A text without control over its surroundings. */
export function tamed(text: string): string {
  return text.replace(TURNING, `⟨${en.text.hidden}⟩`);
}

/** Text of a customer, a partner or a file: plain text, kept in its own direction, never a link. */
export function Plain({ text }: { text: string }) {
  return (
    <bdi data-part="plain" className="whitespace-pre-wrap break-words">
      {tamed(text)}
    </bdi>
  );
}
