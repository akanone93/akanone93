// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/**
 * The wall for a room (PRT-073): the state of the institution in large type on one screen. It takes
 * single fields by name, so that a person, a note or a payment in an answer never gets onto it.
 */

import { type Part, sentence } from '../engine/parts';
import type { Record_, Value } from '../engine/wire';
import { wordsOf } from '../engine/words';
import { Plain } from '../text/Plain';
import { Card } from '../ui/primitives';

/** As many lines as fit on the screen; the rest is counted. */
const LINES = 8;

const rowsOf = (part: Part | undefined, name: string): Record_[] => {
  const value = part?.state === 'ready' || part?.state === 'stale' ? part.value?.[name] : null;
  const isRow = (row: Value): row is Record_ => typeof row === 'object' && row !== null && !Array.isArray(row);
  return Array.isArray(value) ? value.filter(isRow) : [];
};

const text = (value: Value | undefined): string =>
  typeof value === 'string' || typeof value === 'number' ? String(value).slice(0, 40) : 'Not known';

/** Whole minutes, so that the wall does not flicker. */
const age = (seconds: Value | undefined): string => {
  const whole = Number(text(seconds));
  return Number.isSafeInteger(whole) && whole >= 0 ? `${Math.floor(whole / 60)} min` : 'Not known';
};

type Line = { name: string; says: string };

function Tile({ head, part, lines }: { head: string; part: Part | undefined; lines: readonly Line[] }) {
  const state = part ?? { state: 'loading' as const };
  const quiet = state.state !== 'ready';
  return (
    <Card>
      <section aria-label={head} data-state={state.state}>
        <h2 className="text-2xl">{head}</h2>
        {quiet && <p className="text-xl">{sentence(state, `${head}: nothing.`)}</p>}
        <dl>
          {lines.slice(0, LINES).map((line, i) => (
            // biome-ignore lint/suspicious/noArrayIndexKey: the rows hold no state, and a name can come twice
            <div key={`${i}:${line.name}`} className="flex justify-between gap-4 text-xl">
              <dt className="truncate">
                <Plain text={line.name} />
              </dt>
              <dd className="tnum whitespace-nowrap">
                <Plain text={line.says} />
              </dd>
            </div>
          ))}
        </dl>
        {lines.length > LINES && <p className="text-xl">{`${lines.length - LINES} more`}</p>}
      </section>
    </Card>
  );
}

const proofLine = (part: Part | undefined): Line[] => {
  const value = part?.state === 'ready' || part?.state === 'stale' ? part.value?.proof : null;
  if (typeof value !== 'object' || value === null || Array.isArray(value)) return [];
  return [
    { name: wordsOf(text(value.result)), says: text(value.finishedAt).slice(0, 16).replace('T', ' ') },
    { name: 'Business day', says: text(value.toDate) },
  ];
};

type WallProps = {
  parts: ReadonlyMap<string, Part>;
  /** The parts that the person can open; the others are left out (PRT-002). */
  shows: readonly string[];
};

export function Wall({ parts, shows }: WallProps) {
  const [state, queues, day, proof] = ['State', 'Queues', 'Day', 'Proof line'].map((name) => parts.get(name));
  // What is disturbed comes first: only the first lines are drawn.
  const entries = rowsOf(state, 'entries').sort((a, b) => Number(a.state === 'ok') - Number(b.state === 'ok'));
  return (
    <>
      <title>Wall · Operations</title>
      <h1 className="text-3xl">Wall</h1>
      {shows.includes('Proof line') && <Tile head="Proof line" part={proof} lines={proofLine(proof)} />}
      <div className="grid grid-cols-1 gap-4 xl:grid-cols-3">
        {shows.includes('State') && (
          <Tile
            head="Parts"
            part={state}
            lines={entries.map((row) => ({ name: wordsOf(text(row.name)), says: wordsOf(text(row.state)) }))}
          />
        )}
        {shows.includes('Queues') && (
          <Tile
            head="Queues"
            part={queues}
            lines={rowsOf(queues, 'stats').map((row) => ({
              name: wordsOf(text(row.kind)),
              says: `${text(row.open)} · ${age(row.oldestSeconds)}`,
            }))}
          />
        )}
        {shows.includes('Day') && (
          <Tile
            head="Business day"
            part={day}
            lines={rowsOf(day, 'points').map((row) => ({
              name: wordsOf(text(row.code)),
              says: wordsOf(text(row.result)),
            }))}
          />
        )}
      </div>
    </>
  );
}
