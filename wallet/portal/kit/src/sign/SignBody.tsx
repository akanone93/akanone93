// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { en } from '../messages/en';
import { Plain } from '../text/Plain';
import { fingerprint } from './digest';
import { rows, type Signable } from './rows';

export type Naming = { labels: Readonly<Record<string, string>>; amounts: readonly string[] };

/** The complete content, its fingerprint and its effect. */
export function SignBody({ signed, labels, amounts }: { signed: Signable } & Naming) {
  const all = rows(signed.content, amounts);
  const same = all.filter((r) => !r.changed).length;
  const label = (name: string) => labels[name] ?? name;
  return (
    <>
      <dl className="divide-y divide-ink-750">
        {all
          .filter((r) => r.changed)
          .map((r) => (
            <div key={r.name} data-row={r.name} className="py-2">
              <dt className="text-xs text-mist-400">{label(r.name)}</dt>
              <dd className="tnum text-sm text-mist-100">
                {r.before !== null && (
                  <>
                    <span className="sr-only">{en.sign.before}: </span>
                    <span className="text-mist-400">
                      <Plain text={r.before} />
                    </span>
                    <span aria-hidden> → </span>
                    <span className="sr-only">{en.sign.after}: </span>
                  </>
                )}
                <Plain text={r.after} />
              </dd>
            </div>
          ))}
      </dl>
      {same > 0 && <p className="text-xs text-mist-400">{en.sign.unchanged(same)}</p>}
      <div className="border-t border-ink-750 pt-4">
        <span className="text-xs text-mist-400">{en.sign.fingerprint} </span>
        <span className="ltr inline-block font-mono text-sm text-mist-100" data-part="fingerprint">
          {fingerprint(signed.digest)?.join(' ')}
        </span>
        <p className="mt-1 text-xs leading-[18px] text-mist-400">{en.sign.same}</p>
      </div>
      <p className="text-sm text-mist-300">{en.sign.effect(signed.effect)}</p>
    </>
  );
}
