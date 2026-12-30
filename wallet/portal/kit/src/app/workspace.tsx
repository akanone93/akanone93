// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** Parts around a page of the operations and business portal. */
import { Component, type ReactNode, useState } from 'react';
import { en } from '../messages/en';
import { Plain } from '../text/Plain';
import { Button } from '../ui/primitives';
import { LEVELS } from './levels';

export type LevelState = { level: string; stopped: string; since: string; why: string };

/** While the level is not normal, every page says what does not work, since when and why. It cannot be closed. */
export function LevelBar({ level, stopped, since, why }: LevelState) {
  if (level === 'normal') return null;
  const known = LEVELS.find((l) => l === level);
  return (
    <div role="status" data-part="level" className="sticky top-12 z-30 flex border-b border-ink-750 bg-ink-850">
      <span aria-hidden className="hatch w-4 shrink-0 bg-ink-750 [--hatch:#f1c21b]" />
      <div className="flex min-w-0 flex-1 flex-wrap items-center gap-x-4 gap-y-1 px-4 py-2 text-sm">
        <span className="font-semibold text-mist-100">{known ? en.level.name[known] : en.signs.notKnown}</span>
        <span className="text-mist-300">{en.level.stoppedWhat(stopped)}</span>
        <span className="tnum text-xs text-mist-400">
          {en.level.since(since)}. {en.level.why(why)}
        </span>
      </div>
    </div>
  );
}

/** Outside live, every page and every print names the environment. */
export function EnvMark({ env }: { env: string }) {
  if (env === 'live') return null;
  return (
    <p data-part="env" className="border-y border-amber-400 px-4 py-1 text-xs text-mist-100">
      {en.env(env || en.signs.notKnown)}
    </p>
  );
}

export type Entry = { id: string; label: string; right: boolean };
/** A kind of complete value: its pattern must match the whole text. */
export type Value = { kind: string; pattern: RegExp };

export function complete(text: string, values: readonly Value[]): string | null {
  return values.find((v) => v.pattern.exec(text)?.[0] === text)?.kind ?? null;
}

/** Offers only pages and actions with a right; sends nothing while typing and nothing incomplete. */
export function FindBox({
  entries,
  values,
  onGo,
  onFind,
}: {
  entries: readonly Entry[];
  values: readonly Value[];
  onGo: (id: string) => void;
  onFind: (kind: string, value: string) => void;
}) {
  const [text, setText] = useState('');
  const [refused, setRefused] = useState(false);
  const typed = text.trim();
  const offered = entries.filter((e) => e.right && typed && e.label.toLowerCase().includes(typed.toLowerCase()));
  const enter = () => {
    const kind = complete(typed, values);
    if (kind) onFind(kind, typed);
    else if (offered[0]) onGo(offered[0].id);
    else return setRefused(true);
    setText('');
  };
  return (
    <form
      className="w-full max-w-[480px] space-y-1"
      autoComplete="off"
      onSubmit={(e) => {
        e.preventDefault();
        enter();
      }}
    >
      <label className="flex flex-col gap-1 text-xs text-mist-400">
        {en.find.label}
        <input
          value={text}
          onChange={(e) => {
            setText(e.target.value);
            setRefused(false);
          }}
          className="min-h-10 bg-ink-750 px-3 text-sm text-mist-100"
        />
      </label>
      <p role="status" className="text-xs text-mist-400">
        {refused ? en.find.only : en.find.hint}
      </p>
      <ul>
        {offered.map((e) => (
          <li key={e.id}>
            <button type="button" onClick={() => onGo(e.id)} className="min-h-8 text-sm text-link">
              {e.label}
            </button>
          </li>
        ))}
      </ul>
    </form>
  );
}

/** A fault of one part stays at this part; the rest of the page stands. */
export class PartBoundary extends Component<{ safe: boolean; children: ReactNode }, { failed: boolean }> {
  state = { failed: false };

  static getDerivedStateFromError() {
    return { failed: true };
  }

  render() {
    if (!this.state.failed) return this.props.children;
    return (
      <div role="alert" data-part="failed" className="bg-ink-850 p-4 text-sm text-mist-100">
        <p>{en.part.failed}</p>
        {this.props.safe && (
          <Button variant="soft" onClick={() => this.setState({ failed: false })}>
            {en.part.retry}
          </Button>
        )}
      </div>
    );
  }
}

/** An earlier day: the bar stays in sight and nothing can be done. */
export function PastView({ day, children }: { day: string; children: ReactNode }) {
  return (
    <>
      <p data-part="past" className="hatch sticky top-12 z-30 bg-ink-750 px-4 py-2 text-sm text-mist-100">
        <span className="bg-ink-750 px-2">{en.past(day)}</span>
      </p>
      <fieldset disabled className="min-w-0">
        {children}
      </fieldset>
    </>
  );
}

/** A picture of a document with the staff number and the time over all of it. */
export function Watermarked({ src, alt, staff, at }: { src: string; alt: string; staff: string; at: string }) {
  const marks = Array.from({ length: 60 }, (_, i) => i);
  return (
    <figure className="relative inline-block max-w-full overflow-hidden">
      <img src={src} alt={alt} className="block max-w-full" />
      <div aria-hidden data-part="watermark" className="pointer-events-none absolute inset-0 grid grid-cols-3">
        {marks.map((i) => (
          <span key={i} className="-rotate-12 whitespace-nowrap text-xs text-mist-100 mix-blend-difference">
            <Plain text={en.watermark(staff, at)} />
          </span>
        ))}
      </div>
    </figure>
  );
}
