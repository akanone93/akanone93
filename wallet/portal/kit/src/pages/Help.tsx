// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** The help of the open page (OPS-093): what it shows and what can be done. */
import { CircleHelp } from 'lucide-react';
import { useEffect, useId, useState } from 'react';
import type { Description } from '../engine/describe';
import { en } from '../messages/en';
import { Button, Card } from '../ui/primitives';

export type HelpText = { title: string; shows: readonly string[]; acts: readonly string[] };

/** Only what this person may see or do is explained: help never tells of a page that is refused. */
export function helpOf(title: string, page: Description | undefined, opens: (op: string) => boolean): HelpText {
  const open = <T extends { op: string }>(items: readonly T[]) => items.filter((item) => opens(item.op));
  return {
    title,
    shows: open(page?.reads ?? []).map((read) => read.part),
    acts: open(page?.acts ?? []).map((act) => act.label),
  };
}

function List({ head, items }: { head: string; items: readonly string[] }) {
  if (items.length === 0) return null;
  return (
    <>
      <h3>{head}</h3>
      <ul>
        {items.map((item) => (
          <li key={item}>{item}</li>
        ))}
      </ul>
    </>
  );
}

/** A button that opens the help under it. Escape closes it and leaves the page as it was. */
export function PageHelp({ help }: { help: HelpText }) {
  const [open, setOpen] = useState(false);
  const id = useId();
  useEffect(() => {
    if (!open) return;
    const close = (e: KeyboardEvent) => e.key === 'Escape' && setOpen(false);
    addEventListener('keydown', close);
    return () => removeEventListener('keydown', close);
  }, [open]);
  const words = en.help;
  return (
    <div>
      <Button variant="ghost" aria-expanded={open} aria-controls={id} onClick={() => setOpen(!open)}>
        <CircleHelp size={16} aria-hidden="true" /> {words.open}
      </Button>
      <section id={id} aria-label={words.open} hidden={!open}>
        <Card>
          <h2>{help.title}</h2>
          <List head={words.shows} items={help.shows} />
          <List head={words.acts} items={help.acts} />
          <p>{words.keys}</p>
          <p>{words.more}</p>
        </Card>
      </section>
    </div>
  );
}
