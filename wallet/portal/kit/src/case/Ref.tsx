// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { Check as CheckIcon } from 'lucide-react';
import { useState } from 'react';
import { en } from '../messages/en';

/** An ID as it is shown in lists and heads: its kind and its last four characters. */
export const shortId = (id: string) => id.replace(/^([a-z]{3}_)[0-9a-z]{22}([0-9a-z]{4})$/, '$1…$2');

/** An identifier: monospaced, always left to right, copied complete with one press, also where it is shown short. */
export function Ref({ children, short, onCopy }: { children: string; short?: boolean; onCopy?: (v: string) => void }) {
  const [done, setDone] = useState(false);
  return (
    <button
      type="button"
      title={en.case.copy(children)}
      onClick={() => {
        void navigator.clipboard?.writeText(children).catch(() => {});
        onCopy?.(children);
        setDone(true);
        setTimeout(() => setDone(false), 1200);
      }}
      className="ltr inline-flex max-w-full cursor-pointer items-center gap-1.5 font-mono text-xs text-mist-300 outline-none hover:text-white focus-visible:outline-2 focus-visible:outline-white"
    >
      <span className="truncate">{short ? shortId(children) : children}</span>
      {done && <CheckIcon size={12} className="shrink-0 text-emerald-400" aria-label={en.case.copied} />}
    </button>
  );
}
