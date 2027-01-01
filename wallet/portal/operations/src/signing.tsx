// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** Signing a change and objecting to it, and signing an action that goes with its own signature. */
import { useOnce } from '@wallet/portal-kit/act';
import { SignSheet } from '@wallet/portal-kit/sign';
import { Button, Card } from '@wallet/portal-kit/ui/primitives';
import { useEffect, useState } from 'react';
import type { Client, Outcome } from './client';
import { type Offer, offerOf, type Signed, signatureHeader, signatureOf } from './statement';
import type { Record_ } from './wire';
import { wordsOf } from './words';

/** The words of the members, taken from the content that is signed. */
function labelsOf(content: string): Record<string, string> {
  try {
    const names = Object.keys(JSON.parse(content) as object);
    return Object.fromEntries(
      names.map((n) => [n.replace(/^(now|new)\./, ''), wordsOf(n.replace(/^(now|new)\./, ''))]),
    );
  } catch {
    return {};
  }
}

export function answerOf(found: Outcome) {
  // An unknown outcome is repeated with the same key and the same signature.
  if (found.kind === 'unknown') throw new Error('not known yet');
  if (found.kind === 'ok') return { ok: true as const, text: found.at.slice(11, 19) };
  return { ok: false as const, text: found.refusal.text, code: found.refusal.code };
}

const keys = () => ({ credentials: [], domain: location.hostname, patience: 30_000 });

const NEED: Record<string, 'one' | 'two' | 'look' | 'wait'> = {
  STAFF_CHANGE_CLASS_S1: 'one',
  STAFF_CHANGE_CLASS_S2: 'two',
  STAFF_CHANGE_CLASS_S3: 'look',
  STAFF_CHANGE_CLASS_S4: 'wait',
};

type ChangeProps = { client: Client; change: Record_; rights: ReadonlySet<string>; onDone: () => void };

function useOffer(change: Record_): Offer | null | undefined {
  const [offer, setOffer] = useState<{ of: string; offer: Offer | null }>();
  const of = JSON.stringify(change);
  useEffect(() => {
    let current = true;
    offerOf(JSON.parse(of) as Record_).then((found) => current && setOffer({ of, offer: found }));
    return () => {
      current = false;
    };
  }, [of]);
  // The offer before stays until the new one is read, so that the open sheet can say what changed.
  return offer?.offer;
}

export function ChangeActions({ client, change, onDone }: ChangeProps) {
  const offer = useOffer(change);
  const [open, setOpen] = useState(false);
  const changeId = String(change.id ?? '');
  const [objection, object] = useOnce<string>(async (op, key) => answerOf(await client.call(op, { changeId }, key)));
  const waiting = change.state === 'STAFF_CHANGE_STATE_WAITING';
  const need = NEED[String(change.changeClass)] ?? 'wait';
  return (
    <Card>
      <section aria-label="Signatures">
        {(need === 'look' || need === 'wait') && <p>One signature is given in the safety console.</p>}
        {typeof change.actsAt === 'string' && <p>It acts at {change.actsAt.slice(0, 16).replace('T', ' ')}.</p>}
        {offer === null && <p role="alert">This change cannot be signed: its content does not fit its digest.</p>}
        <Button variant="primary" disabled={!waiting || !offer} onClick={() => setOpen(true)}>
          Sign
        </Button>
        <Button variant="soft" disabled={!waiting} onClick={() => object.start('staff.ObjectChange')}>
          Object
        </Button>
        <Button variant="ghost" disabled={!waiting} onClick={() => object.start('staff.WithdrawChange')}>
          Withdraw
        </Button>
        {objection.step === 'unknown' && <p role="status">Not known yet.</p>}
        {objection.step === 'answered' && <p role="status">{objection.answer.ok ? 'Done.' : objection.answer.text}</p>}
        {offer && waiting && (
          <SignSheet
            open={open}
            onClose={() => {
              setOpen(false);
              onDone();
            }}
            title={`${wordsOf(String(change.kind))}: ${wordsOf(String(change.op).split('.')[1] ?? '')}`}
            need={need}
            statement={offer.statement}
            content={offer.content}
            labels={labelsOf(offer.content)}
            amounts={[]}
            keys={keys()}
            send={async (evidence: Signed, key) => {
              const body = { changeId, signature: signatureOf(evidence) };
              return answerOf(await client.call('staff.SignChange', body, key));
            }}
          />
        )}
      </section>
    </Card>
  );
}

type DirectProps = {
  client: Client;
  op: string;
  request: Record_;
  reason: string | null;
  offer: Offer;
  onClose: () => void;
};

export function DirectSign({ client, op, request, reason, offer, onClose }: DirectProps) {
  return (
    <SignSheet
      open
      onClose={onClose}
      title={wordsOf(op.split('.')[1] ?? '')}
      need="one"
      statement={offer.statement}
      content={offer.content}
      labels={labelsOf(offer.content)}
      amounts={[]}
      keys={keys()}
      send={async (evidence: Signed, key) => {
        const beside = { signatures: signatureHeader(evidence), ...(reason ? { reason } : {}) };
        return answerOf(await client.call(op, request, key, beside));
      }}
    />
  );
}
