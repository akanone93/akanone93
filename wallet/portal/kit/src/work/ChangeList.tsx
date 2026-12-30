// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { en } from '../messages/en';
import { Plain } from '../text/Plain';
import { Button } from '../ui/primitives';

/** A change as the list knows it: codes and times. There is no place for a text of the person who asks. */
export type Change = { id: string; kind: string; subject: string; at: string };

/** Changes that wait. The list only opens them; it signs nothing and urges nobody. */
export function ChangeList({
  changes,
  kinds,
  onOpen,
}: {
  changes: readonly Change[];
  kinds: Readonly<Record<string, string>>;
  onOpen: (id: string) => void;
}) {
  return (
    <ul aria-label={en.changes.label} className="divide-y divide-ink-750 bg-ink-850">
      {changes.map((change) => (
        <li key={change.id} className="flex flex-wrap items-center gap-3 px-4 py-2">
          <span className="min-w-0 flex-1 text-sm text-mist-100">
            {kinds[change.kind] ?? en.signs.notKnown} · <Plain text={change.subject} />
          </span>
          <span className="tnum text-xs text-mist-400">{change.at}</span>
          <Button variant="ghost" onClick={() => onOpen(change.id)}>
            {en.changes.open}
          </Button>
        </li>
      ))}
    </ul>
  );
}
