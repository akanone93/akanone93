// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/**
 * One action of a page: the steps of its class, its fields from the rules of the interface, one key
 * for one intention, and "Not known yet" where an answer is lost.
 */
import { useOnce } from '@wallet/portal-kit/act';
import { ChoiceField, Form, TextField } from '@wallet/portal-kit/forms/Fields';
import { Brought } from '@wallet/portal-kit/pages/PageView';
import { Button, Card } from '@wallet/portal-kit/ui/primitives';
import { useEffect, useRef, useState } from 'react';
import { useBlocker } from 'react-router';
import { changed, filled, inputsOf, needsSignature, stepsOf } from './action';
import type { Client } from './client';
import { DirectSign } from './signing';
import { directOffer, kindOf, type Offer } from './statement';
import type { Record_ } from './wire';
import { wordsOf } from './words';

export type SheetProps = {
  label: string;
  op: string;
  cls: string | undefined;
  client: Client;
  /** Members that the address or the record gives. */
  known: Record_;
  /** What the page shows of the record now. */
  record: Record_;
  online: boolean;
  onClose: (done: boolean) => void;
};

const STEP: Record<string, string> = {
  reason: 'Reason',
  values: 'Values',
  effect: 'Effect',
  sign: 'Your signature',
  approve: 'A second signature',
  approveInConsole: 'One signature in the safety console',
  wait: 'Waiting time',
  result: 'Result',
};

/** Leaving with something typed and not sent asks once. Nothing of a form is stored in the browser. */
function Leave({ dirty }: { dirty: boolean }) {
  const blocker = useBlocker(dirty);
  if (blocker.state !== 'blocked') return null;
  return (
    <div role="alert">
      <p>Something is not sent.</p>
      <Button variant="soft" onClick={() => blocker.proceed()}>
        Leave without sending
      </Button>
      <Button variant="ghost" onClick={() => blocker.reset()}>
        Stay
      </Button>
    </div>
  );
}

function useSend(client: Client, op: string) {
  return useOnce<Record_>(async (body, key) => {
    const found = await client.call(op, body, key);
    // An unknown outcome is repeated with the same key.
    if (found.kind === 'unknown') throw new Error('not known yet');
    if (found.kind === 'ok') return { ok: true, text: `Done at ${found.at.slice(11, 19)}.`, value: found.value };
    return { ok: false, text: `${found.refusal.text} · ${found.refusal.reference}`, code: found.refusal.code };
  });
}

export function ActSheet({ label, op, cls, client, known, record, online, onClose }: SheetProps) {
  const [values, setValues] = useState<Record<string, string>>({});
  const [faults, setFaults] = useState<Record<string, string>>({});
  const seen = useRef(record);
  const [looked, setLooked] = useState(record);
  const [progress, once] = useSend(client, op);
  const inputs = inputsOf(op, known);
  const signature = needsSignature(op, cls);
  const marks = changed(looked, record);
  const step = progress.step;
  const [signing, setSigning] = useState<{ request: Record_; offer: Offer } | null>(null);
  const [noOffer, setNoOffer] = useState(false);
  // Classes from S2 on are prepared and signed as a change; S1 is signed with the call.
  const direct = !signature || (cls === 'S1' && kindOf(op) !== null) || /\.(Prepare|Propose|Request|Draft)/.test(op);
  const sendable = direct && online && marks.length === 0;
  const dirty = step === 'ready' && Object.values(values).some((v) => v !== '');
  useEffect(() => {
    seen.current = record;
  }, [record]);
  const send = () => {
    if (!inputs || !sendable) return;
    const form = filled(inputs, values);
    setFaults(form.faults);
    if (Object.keys(form.faults).length > 0) return;
    const request = { ...known, ...form.request };
    if (!signature) return void once.start(request);
    directOffer(op, request, Date.now()).then((offer) => (offer ? setSigning({ request, offer }) : setNoOffer(true)));
  };
  return (
    <Card>
      <section aria-label={label}>
        <h2>{label}</h2>
        {signature && (
          <ol aria-label="Steps">
            {stepsOf(cls).map((s) => (
              <li key={s}>{STEP[s]}</li>
            ))}
          </ol>
        )}
        <Leave dirty={dirty} />
        {marks.length > 0 && (
          <div role="alert">
            <p>The record has changed: {marks.map(wordsOf).join(', ')}.</p>
            <Button variant="soft" onClick={() => setLooked(seen.current)}>
              I have looked
            </Button>
          </div>
        )}
        <Form name={label} onSend={send}>
          {inputs?.map((input) => {
            const set = (value: string) => setValues((all) => ({ ...all, [input.name]: value }));
            const shared = { label: wordsOf(input.name), value: values[input.name] ?? '', error: faults[input.name] };
            return input.choices.length > 0 ? (
              <ChoiceField
                key={input.name}
                {...shared}
                onChange={set}
                choices={input.choices.map((c) => ({ value: c, label: wordsOf(c) }))}
              />
            ) : (
              <TextField key={input.name} {...shared} onChange={set} area={input.rule === 'text'} />
            );
          })}
          {!direct && <p>This is signed on the page of its change, after it has been prepared.</p>}
          {noOffer && <p role="alert">No content to sign can be made from these values.</p>}
          {!inputs && <p>This action needs values that this form cannot take.</p>}
          <Button type="submit" variant="primary" disabled={!sendable || !inputs || step !== 'ready'}>
            Send
          </Button>
        </Form>
        {signing && <DirectSign client={client} op={op} {...signing} onClose={() => setSigning(null)} />}
        {step === 'sending' && <p role="status">Sending.</p>}
        {step === 'unknown' && <p role="status">Not known yet. The same request is sent again.</p>}
        {progress.step === 'answered' && progress.answer.ok && <Brought value={progress.answer.value} />}
        {progress.step === 'answered' && (
          <p role="status">
            {progress.answer.text}{' '}
            {progress.answer.ok
              ? 'The record is read again. Not known what the customer is told.'
              : progress.answer.code}
          </p>
        )}
        <Button
          variant="ghost"
          disabled={step === 'sending' || step === 'unknown'}
          onClick={() => onClose(step === 'answered')}
        >
          Close
        </Button>
      </section>
    </Card>
  );
}
