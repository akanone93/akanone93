// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** One action of a page: its fields from the interface, one key for one intention, or the phone. */
import { useOnce } from '@wallet/portal-kit/act';
import { Desk, type View } from '@wallet/portal-kit/approval';
import { filled } from '@wallet/portal-kit/engine/inputs';
import type { Record_ } from '@wallet/portal-kit/engine/wire';
import { wordsOf } from '@wallet/portal-kit/engine/words';
import { ChoiceField, Form, TextField } from '@wallet/portal-kit/forms/Fields';
import { Brought } from '@wallet/portal-kit/pages/PageView';
import { PhoneSheet } from '@wallet/portal-kit/phone';
import { Button, Card } from '@wallet/portal-kit/ui/primitives';
import { useEffect, useState } from 'react';
import { CARRY, portsFor } from './phone';
import { type Client, inputsOf, marked } from './tables';

export type ActProps = {
  label: string;
  op: string;
  client: Client;
  company: string;
  known: Record_;
  record: () => string;
  current: () => boolean;
  onClose: (done: boolean) => void;
  onNotMe: () => void;
};

const LATER = 'This cannot be handed in from the portal yet. Use the app. Nothing was sent.';

function Phone({ request, onDone, ...props }: ActProps & { request: Record_; onDone: () => void }) {
  const [view, setView] = useState<View | null>(null);
  const [desk] = useState(() => new Desk(setView));
  const { client, op, record, current } = props;
  const ports = () => (CARRY ? portsFor({ client, op, request, carry: CARRY, record, current }) : null);
  // biome-ignore lint/correctness/useExhaustiveDependencies: one question for one press
  useEffect(() => {
    const first = ports();
    if (first) desk.ask(first);
    const tick = setInterval(() => desk.poll(), 2_000);
    return () => {
      clearInterval(tick);
      desk.drop();
    };
  }, [desk]);
  if (!CARRY) return <p role="alert">{LATER}</p>;
  const written = view?.written;
  return (
    <PhoneSheet
      open={view !== null}
      title={props.label}
      company={props.company}
      content={{ amount: written?.amount ?? '', receiver: written?.receiver ?? '', account: written?.account ?? '' }}
      state={view?.state ?? 'open'}
      sending={written === null}
      until={written?.until ?? 0}
      answer={view?.answer ?? null}
      onCancel={() => desk.cancel()}
      onAgain={() => {
        const next = ports();
        if (next) desk.ask(next);
      }}
      onClose={onDone}
      onNotMe={props.onNotMe}
    />
  );
}

export function Act(props: ActProps) {
  const { label, op, client, known, onClose } = props;
  const [values, setValues] = useState<Record<string, string>>({});
  const [faults, setFaults] = useState<Record<string, string>>({});
  const [asked, setAsked] = useState<Record_ | null>(null);
  const [progress, once] = useOnce<Record_>(async (body, key) => {
    const found = await client.call(op, body, key);
    if (found.kind === 'unknown') throw new Error('not known yet');
    if (found.kind === 'ok') return { ok: true, text: `Done at ${found.at.slice(11, 19)}.`, value: found.value };
    return { ok: false, text: found.refusal.text, code: found.refusal.code };
  });
  const inputs = inputsOf(op, known);
  const send = () => {
    if (!inputs) return;
    const form = filled(inputs, values);
    setFaults(form.faults);
    if (Object.keys(form.faults).length > 0) return;
    const request = { ...known, ...form.request };
    if (marked(op)) setAsked(request);
    else once.start(request);
  };
  return (
    <Card>
      <section aria-label={label}>
        <h2>{label}</h2>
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
          {!inputs && <p>This needs values that this form cannot take yet. Use the app.</p>}
          <Button type="submit" variant="primary" disabled={!inputs || progress.step !== 'ready'}>
            {marked(op) ? 'Confirm on the phone' : 'Send'}
          </Button>
        </Form>
        {asked && <Phone {...props} request={asked} onDone={() => onClose(true)} />}
        {progress.step === 'unknown' && <p role="status">Not known yet. The same request is sent again.</p>}
        {progress.step === 'answered' && progress.answer.ok && <Brought value={progress.answer.value} />}
        {progress.step === 'answered' && <p role="status">{progress.answer.text}</p>}
        <Button variant="ghost" onClick={() => onClose(progress.step === 'answered')}>
          Close
        </Button>
      </section>
    </Card>
  );
}
