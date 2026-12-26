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
  /** Asks the server, which records the look. Null when it refuses. */
  onReveal: () => Promise<string | null>;
};

export function Reveal({ label, masked, seconds, onReveal }: RevealProps) {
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
  const show = async () => {
    if (busy.current) return;
    busy.current = true;
    const found = await onReveal().catch(() => null);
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
      <Button variant="ghost" onClick={value === null ? show : () => setValue(null)}>
        {value === null ? en.reveal.show(label) : en.reveal.hide}
      </Button>
      {failed && <span role="alert">{en.reveal.failed}</span>}
    </span>
  );
}
