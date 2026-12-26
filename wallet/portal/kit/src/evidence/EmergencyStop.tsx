// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { ArrowRight, OctagonX } from 'lucide-react';
import { useState } from 'react';
import { en } from '../messages/en';
import { Select } from '../ui/kit';
import { Button, cx } from '../ui/primitives';

type ConfirmProps = {
  stops: string;
  keeps: string;
  reasons: string[];
  onStop: (reason: string) => void;
  close: () => void;
};

/** What will happen and why; the second press is possible for 15 seconds. */
function Confirm({ stops, keeps, reasons, onStop, close }: ConfirmProps) {
  const [why, setWhy] = useState<string | null>(null);
  return (
    <div className="mt-4 border-t border-ink-750 pt-4">
      <div className="grid gap-4 text-sm sm:grid-cols-2">
        <div>
          <div className="text-xs text-mist-400">{en.evidence.stopsNow}</div>
          <div className="mt-0.5 text-mist-100">{stops}</div>
        </div>
        <div>
          <div className="text-xs text-mist-400">{en.evidence.goesOn}</div>
          <div className="mt-0.5 text-mist-100">{keeps}</div>
        </div>
      </div>
      <div className="mt-4 flex flex-wrap items-end gap-2">
        <Select
          label={en.evidence.reason}
          value={why}
          onChange={setWhy}
          placeholder={en.evidence.choose}
          items={reasons.map((r) => ({ value: r, label: r }))}
          className="min-w-[220px] flex-1"
        />
        <Button variant="soft" onClick={close}>
          {en.evidence.cancel}
        </Button>
        <Button
          variant="danger"
          disabled={!why}
          onClick={() => {
            close();
            if (why) onStop(why);
          }}
        >
          {en.evidence.stopNow}
          <OctagonX size={16} />
        </Button>
      </div>
      {why && (
        <span
          aria-hidden
          key={why}
          onAnimationEnd={close}
          className="drain absolute inset-x-0 bottom-0 h-[2px] bg-rose-500"
          style={{ ['--drain' as string]: '15s' }}
        />
      )}
    </div>
  );
}

/**
 * The emergency stop of one service. The first press opens what will happen and asks why; the second
 * is possible for 15 seconds. Stopping needs one person, starting again needs two.
 */
export function EmergencyStop({
  name,
  running,
  since,
  stops,
  keeps,
  reasons,
  onStop,
  onAskStart,
}: {
  name: string;
  running: boolean;
  since: string;
  stops: string;
  keeps: string;
  reasons: string[];
  onStop: (reason: string) => void;
  onAskStart: () => void;
}) {
  const [armed, setArmed] = useState(false);
  return (
    <div className={cx('relative bg-ink-850 px-4 py-4 sm:px-5', !running && 'border-s-[3px] border-rose-500')}>
      <div className="flex flex-wrap items-center gap-x-4 gap-y-3">
        <span
          aria-hidden
          className={cx('size-2.5', running ? 'rounded-full bg-emerald-400' : 'rotate-45 bg-rose-500')}
        />
        <div className="min-w-0 flex-1">
          <div className="text-sm text-mist-100">{name}</div>
          <div className="text-xs text-mist-400">
            {running ? en.evidence.running(since) : en.evidence.stopped(since)}
          </div>
        </div>
        {running ? (
          !armed && (
            <Button size="sm" variant="soft" onClick={() => setArmed(true)}>
              {en.evidence.stop}
              <OctagonX size={14} />
            </Button>
          )
        ) : (
          <Button size="sm" variant="soft" onClick={onAskStart}>
            {en.evidence.askStart}
            <ArrowRight size={14} />
          </Button>
        )}
      </div>
      {running && armed && (
        <Confirm stops={stops} keeps={keeps} reasons={reasons} onStop={onStop} close={() => setArmed(false)} />
      )}
    </div>
  );
}
