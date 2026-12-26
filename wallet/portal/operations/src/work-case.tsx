// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** The open item of a queue: the case, then its answers, usable only by the one who has taken it. */
import { Plain } from '@wallet/portal-kit/text';
import { Button, Card, Empty } from '@wallet/portal-kit/ui/primitives';
import { useEffect, useState } from 'react';
import { ActSheet } from './act-sheet';
import type { Client } from './client';
import { opens, requestOf } from './engine';
import { type Part, partOf, sentence } from './parts';
import type { Signed } from './session';
import type { Record_ } from './wire';
import { wordsOf } from './words';
import { KINDS } from './work-kinds';

type Props = { signed: Signed; call: Client['call']; kind: string; itemId: string; online: boolean };

const itemOf = (part: Part): Record_ | null => {
  const item = part.state === 'ready' ? part.value.item : null;
  return item && typeof item === 'object' && !Array.isArray(item) ? item : null;
};

function useItem(call: Client['call'], itemId: string) {
  const [part, setPart] = useState<Part>({ state: 'loading' });
  const [round, setRound] = useState(0);
  // biome-ignore lint/correctness/useExhaustiveDependencies: a round reads again; `call` is new at every drawing
  useEffect(() => {
    let current = true;
    const read = () =>
      call('ops.GetItem', { itemId }).then((found) => {
        if (current) setPart((before) => partOf(before, found, { filtered: false }));
      });
    read();
    const tick = setInterval(read, 5_000);
    return () => {
      current = false;
      clearInterval(tick);
    };
  }, [itemId, round]);
  return [part, () => setRound((n) => n + 1)] as const;
}

export function WorkCase({ signed, call, kind, itemId, online }: Props) {
  const [part, again] = useItem(call, itemId);
  const [acting, setActing] = useState<string | null>(null);
  const found = KINDS[kind];
  const item = itemOf(part);
  if (!found) return <Empty title="This kind of queue is not known." />;
  if (!item || item.kind !== kind) {
    return <Empty title={part.state === 'ready' ? 'This item is not of this queue.' : sentence(part, 'No item.')} />;
  }
  const mine = item.state === 'OPS_ITEM_STATE_CLAIMED' && item.claimedBy === signed.person;
  const known = { id: String(item.subjectId ?? ''), itemId, etag: String(item.etag ?? '') };
  const act = [{ label: 'Take this one', op: 'ops.ClaimItem' }, ...found.answers].find((a) => a.op === acting);
  return (
    <Card>
      <section aria-label="Case">
        <p>Case: {found.case}.</p>
        <dl>
          {Object.entries(item).map(([name, value]) => (
            <div key={name}>
              <dt>{wordsOf(name)}</dt>
              <dd>
                <Plain text={String(value)} />
              </dd>
            </div>
          ))}
        </dl>
        <p>Surroundings: {found.surroundings}.</p>
        {!mine && <p>The answers can be used after the item has been taken.</p>}
        {!mine && opens('ops.ClaimItem', signed.rights) && (
          <Button variant="soft" disabled={!online} onClick={() => setActing('ops.ClaimItem')}>
            Take this one
          </Button>
        )}
        {found.answers
          .filter((a) => opens(a.op, signed.rights))
          .map((answer) => (
            <Button key={answer.op} variant="soft" disabled={!mine || !online} onClick={() => setActing(answer.op)}>
              {answer.label}
            </Button>
          ))}
        {act && (
          <ActSheet
            key={act.op}
            label={act.label}
            op={act.op}
            cls={act.op === 'ops.ClaimItem' ? 'S0' : 'S1'}
            client={signed.client}
            known={requestOf(act.op, known)}
            record={item}
            online={online}
            onClose={() => {
              setActing(null);
              again();
            }}
          />
        )}
      </section>
    </Card>
  );
}
