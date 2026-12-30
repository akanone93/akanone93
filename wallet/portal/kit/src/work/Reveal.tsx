// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** A masked value, shown for a set time after the server has given it, and then gone from the page. */
import { useEffect, useRef, useState } from 'react';
import { en } from '../messages/en';
import { Masked } from '../money/Masked';
import { Plain } from '../text/Plain';
import { Button } from '../ui/primitives';

export type RevealProps = {
  label: string;
  masked: string | null;
  seconds: number;
  /** The codes of the reasons that the operation accepts, with their words. */
  reasons: readonly { code: string; label: string }[];
  /** Asks the server with the chosen reason, which records the look. Null when it refuses. */
  onReveal: (reason: string) => Promise<string | null>;
};

export function Reveal({ label, masked, seconds, reasons, onReveal }: RevealProps) {
  const [asking, setAsking] = useState(false);
  const [value, setValue] = useState<string | null>(null);
  const [failed, setFailed] = useState(false);
  const busy = useRef(false);
  const live = useRef(true);
  useEffect(() => {
    live.current = true;
    return () => {
      live.current = false;
    };
  }, []);
  useEffect(() => {
    if (value === null) return;
    // The clock and not only the timer: a tab in the background or a sleeping device must not keep it.
    const until = Date.now() + seconds * 1000;
    const check = () => Date.now() >= until && setValue(null);
    const timer = setInterval(check, 250);
    document.addEventListener('visibilitychange', check);
    return () => {
      clearInterval(timer);
      document.removeEventListener('visibilitychange', check);
    };
  }, [value, seconds]);
  const show = async (reason: string) => {
    if (busy.current) return;
    busy.current = true;
    setAsking(false);
    const found = await onReveal(reason).catch(() => null);
    busy.current = false;
    if (!live.current) return;
    setFailed(found === null);
    setValue(found);
  };
  return (
    <span className="inline-flex flex-wrap items-center gap-2">
      {value === null ? (
        <Masked label={label} masked={masked} />
      ) : (
        <span data-part="revealed" className="text-sm text-mist-100">
          <Plain text={value} />
        </span>
      )}
      {asking ? (
        <fieldset aria-label={en.reveal.why} className="inline-flex flex-wrap items-center gap-1">
          <span className="text-sm text-mist-300">{en.reveal.why}</span>
          {reasons.map((reason) => (
            <Button key={reason.code} variant="soft" onClick={() => show(reason.code)}>
              {reason.label}
            </Button>
          ))}
          <Button variant="ghost" onClick={() => setAsking(false)}>
            {en.reveal.cancel}
          </Button>
        </fieldset>
      ) : (
        <Button variant="ghost" onClick={value === null ? () => setAsking(true) : () => setValue(null)}>
          {value === null ? en.reveal.show(label) : en.reveal.hide}
        </Button>
      )}
      {failed && <span role="alert">{en.reveal.failed}</span>}
    </span>
  );
}
