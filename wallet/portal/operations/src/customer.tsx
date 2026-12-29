// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** The customer view on screen: search, a reason, the sections, one value at a time, and its end. */
import { ChoiceField, Form, TextField } from '@wallet/portal-kit/forms/Fields';
import { SubjectBar } from '@wallet/portal-kit/frame/SubjectBar';
import { Plain } from '@wallet/portal-kit/text';
import { Button, Card, Empty } from '@wallet/portal-kit/ui/primitives';
import { Reveal } from '@wallet/portal-kit/work/Reveal';
import { User } from 'lucide-react';
import { useEffect, useState } from 'react';
import { useNavigate } from 'react-router';
import type { Client } from './client';
import { cardOf } from './engine';
import { type Part, partOf, sentence } from './parts';
import type { Signed } from './session';
import { customerSees, timeLeft, type View, Views } from './view';
import { type Record_, statesOf } from './wire';
import { wordsOf } from './words';

/** One per tab, in memory. */
export const views = new Views();

const choices = (name: string) =>
  statesOf(name)
    .filter((code) => !code.endsWith('_UNSPECIFIED'))
    .map((code) => ({ value: code, label: wordsOf(code) }));

const clientFor = (signed: Signed, page: string): Client['call'] => {
  const card = cardOf(page);
  return card ? signed.client.forPage(card) : () => Promise.reject(new Error(`${page} has no card`));
};

const records = (value: unknown): Record_[] => (Array.isArray(value) ? (value as Record_[]) : []);

/** Asks for the reason and opens the view. The reason stays in memory and never in the address. */
function ReasonForm({ signed, partyId, onOpen }: { signed: Signed; partyId: string; onOpen: (v: View) => void }) {
  const [reason, setReason] = useState('');
  const [fault, setFault] = useState('');
  const open = async () => {
    if (!reason) return setFault('Choose a reason.');
    const call = clientFor(signed, 'OP-10');
    const found = await call('ops.OpenCustomer', { partyId, reason }, crypto.randomUUID());
    if (found.kind !== 'ok') return setFault(found.kind === 'unknown' ? 'Not known yet.' : found.refusal.text);
    const view = found.value.view as Record<string, string> | undefined;
    if (view?.partyId !== partyId || !view.viewId || !view.expiresAt) return setFault('The view cannot be read.');
    const opened = { viewId: view.viewId, partyId, reason, openedAt: view.openedAt ?? '', expiresAt: view.expiresAt };
    views.open(opened);
    onOpen(opened);
  };
  return (
    <Form name="Open with a reason" onSend={open}>
      <ChoiceField label="Reason of the view" value={reason} onChange={setReason} choices={choices('OpsViewReason')} />
      {fault && <p role="alert">{fault}</p>}
      <Button type="submit" variant="primary">
        Open
      </Button>
    </Form>
  );
}

export function Search({ signed }: { signed: Signed }) {
  const [kind, setKind] = useState('');
  const [value, setValue] = useState('');
  const [found, setFound] = useState<Part | null>(null);
  const [chosen, setChosen] = useState('');
  const go = useNavigate();
  const search = async () => {
    if (!kind || !value) return;
    const outcome = await clientFor(signed, 'OP-10')('ops.SearchCustomers', { kind, value }, crypto.randomUUID());
    setFound(partOf({ state: 'loading' }, outcome, { filtered: true }));
    setChosen('');
  };
  const matches = found?.state === 'ready' ? records(found.value.matches) : [];
  return (
    <>
      <h1>Find a customer</h1>
      <Form name="Find a customer" onSend={search}>
        <ChoiceField label="Kind of value" value={kind} onChange={setKind} choices={choices('OpsSearchKind')} />
        <TextField label="One complete value" value={value} onChange={setValue} />
        <Button type="submit" variant="primary">
          Search
        </Button>
      </Form>
      {found && found.state !== 'ready' && <Empty title={sentence(found, 'No customer has this value.')} />}
      {matches.map((match) => (
        <Card key={String(match.partyId)}>
          <Plain text={String(match.maskedName ?? '')} />
          <Button variant="soft" onClick={() => setChosen(String(match.partyId))}>
            Open the customer
          </Button>
        </Card>
      ))}
      {chosen && (
        <ReasonForm
          signed={signed}
          partyId={chosen}
          onOpen={() => {
            setValue('');
            go(`/customers/${chosen}`);
          }}
        />
      )}
    </>
  );
}

function Entries({ signed, view, section }: { signed: Signed; view: View; section: string }) {
  const [part, setPart] = useState<Part>({ state: 'loading' });
  useEffect(() => {
    let current = true;
    const request = { viewId: view.viewId, section, reason: view.reason };
    clientFor(signed, 'OP-11')('ops.GetCustomerSection', request, crypto.randomUUID()).then((outcome) => {
      if (current) setPart(partOf({ state: 'loading' }, outcome, { filtered: false }));
    });
    return () => {
      current = false;
    };
  }, [signed, view, section]);
  if (part.state !== 'ready') return <Empty title={sentence(part, 'Nothing in this section.')} />;
  const reveal = (field: string) => async (reason: string) => {
    const call = clientFor(signed, 'OP-11');
    const found = await call('ops.RevealValue', { viewId: view.viewId, field, reason }, crypto.randomUUID());
    return found.kind === 'ok' && typeof found.value.value === 'string' ? found.value.value : null;
  };
  const mayReveal = signed.rights.has('wallet.party.reveal');
  return (
    <dl>
      {records(part.value.entries).map((entry) => (
        <div key={`${entry.label} ${entry.entryId ?? ''}`}>
          <dt>{wordsOf(String(entry.label ?? ''))}</dt>
          <dd>
            {mayReveal && typeof entry.value === 'string' && entry.value.includes('•') ? (
              <Reveal
                label={wordsOf(String(entry.label))}
                masked={entry.value}
                seconds={30}
                reasons={[
                  { code: view.reason.replace('OPS_VIEW_REASON_', '').toLowerCase(), label: wordsOf(view.reason) },
                ]}
                onReveal={reveal(String(entry.label))}
              />
            ) : (
              <Plain text={String(entry.value ?? entry.status ?? 'Not known')} />
            )}
          </dd>
        </div>
      ))}
    </dl>
  );
}

export function Dossier({ signed, partyId }: { signed: Signed; partyId: string }) {
  const [now, setNow] = useState(Date.now());
  const [section, setSection] = useState('OPS_SECTION_OVERVIEW');
  useEffect(() => {
    const tick = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(tick);
  }, []);
  const view = views.of(partyId, now);
  if (!view) {
    return (
      <>
        <h1>Customer</h1>
        <p>A view of this customer needs a reason of its own.</p>
        <ReasonForm signed={signed} partyId={partyId} onOpen={() => setNow(Date.now())} />
      </>
    );
  }
  const left = timeLeft(view, now);
  const close = async () => {
    views.close();
    setNow(Date.now());
    await clientFor(signed, 'OP-11')('ops.CloseCustomer', { viewId: view.viewId }, crypto.randomUUID());
  };
  return (
    <>
      <SubjectBar
        mark={<User size={20} aria-hidden="true" />}
        name="Customer"
        line={partyId}
        right={
          <Button variant="soft" onClick={close}>
            Close the view
          </Button>
        }
      />
      <p>{customerSees(view)}</p>
      {left !== null && <p role="status">The view ends in {left} s.</p>}
      {choices('OpsSection').map((s) => (
        <Button key={s.value} variant={s.value === section ? 'primary' : 'ghost'} onClick={() => setSection(s.value)}>
          {s.label}
        </Button>
      ))}
      <Entries key={`${view.viewId} ${section}`} signed={signed} view={view} section={section} />
    </>
  );
}
