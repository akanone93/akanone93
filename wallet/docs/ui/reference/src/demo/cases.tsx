/* The inside of a case, one for each kind of work. All data is invented. */
import type { ReactNode } from 'react';
import { Card } from '../ui/primitives';
import { notify } from '../ui/kit';
import { CardHead } from '../ui/patterns';
import { Amount, Journal, LimitRows } from '../ui/money';
import { CheckLadder, Diff, Facts, History, StateTrack } from '../ui/work';
import { DocumentView, LinkWheel, MatchTable } from '../ui/evidence';
import { Rekey } from '../ui/forms';
import { Onward } from '../app/workspace';
import { CUR } from './data';

const S = ({ title, sub, children }: { title: string; sub?: string; children: ReactNode }) => (
  <section className="mt-6">
    <CardHead title={title} sub={sub} />
    {children}
  </section>
);

function Payment() {
  return (
    <>
      <S title="Why it was stopped" sub="Signals of the rules, strongest first. A signal is a hint, not proof.">
        <div className="grid grid-cols-1 gap-px bg-ink-750 sm:grid-cols-3">
          {[
            ['New phone', '3 hours old', 'The usual limit is lower on the first day.'],
            ['New payee', 'Added 2 min before', 'Shared with three other customers.'],
            ['Amount', '19 times the usual', 'Usual payments: up to ETB 2,500.'],
          ].map(([a, b, c]) => (
            <div key={a} className="bg-ink-850 p-4">
              <div className="text-xs text-mist-400">{a}</div>
              <div className="mt-1 text-base text-mist-100">{b}</div>
              <div className="mt-1 text-xs leading-[18px] text-mist-400">{c}</div>
            </div>
          ))}
        </div>
      </S>
      <S title="Shared with others" sub="Blue squares are things, grey circles are other customers, red diamonds have an open case.">
        <Card className="p-4">
          <LinkWheel
            centre="This customer"
            onOpen={() => notify('info', 'The shared thing opens here', 'With everyone who uses it.')}
            things={[
              { key: 'p', label: 'Account •••• 4471', kind: 'Payee', parties: [{ key: 'a', label: '', flagged: true }, { key: 'b', label: '', flagged: true }, { key: 'c', label: '' }] },
              { key: 'd', label: 'New phone', kind: 'Device', parties: [{ key: 'd', label: '' }] },
              { key: 'n', label: 'Café network', kind: 'Internet connection', parties: Array.from({ length: 5 }, (_, i) => ({ key: `n${i}`, label: '' })) },
              { key: 'h', label: 'Home address', kind: 'Address', parties: [{ key: 'h1', label: '' }, { key: 'h2', label: '' }] },
            ]}
          />
        </Card>
      </S>
      <S title="Limits with this payment">
        <Card className="p-4">
          <LimitRows currency={CUR} rows={[{ label: 'Per payment', used: 0, add: 4_850_000, limit: 5_000_000 }, { label: 'Today', used: 1_200_000, add: 4_850_000, limit: 10_000_000 }, { label: 'First day on a new phone', used: 0, add: 4_850_000, limit: 2_500_000, note: 'Only staff can allow more, with a reason' }]} />
        </Card>
      </S>
      <S title="What happened before">
        <History
          entries={[
            { at: '14:03:10', who: 'system', title: 'Held for a person', detail: 'rules version 31' },
            { at: '14:03:09', who: 'customer', title: 'Approved the payment', detail: 'app, new phone' },
            { at: '14:01:22', who: 'customer', title: 'Added a payee' },
            { at: '11:02:47', who: 'customer', title: 'Signed in on a new phone', detail: 'with the recovery steps' },
            { at: '11:01:05', who: 'outside', name: 'Mobile operator', title: 'SIM card changed 2 days ago' },
          ]}
        />
      </S>
    </>
  );
}

function Screening() {
  return (
    <>
      <S title="Customer and list entry" sub="The comparison names what speaks for and against the same person.">
        <MatchTable
          caption="Customer compared with the list entry"
          sources={[{ name: 'Customer', note: 'Proven at level 2' }, { name: 'List entry', note: 'National list, 18 December' }]}
          rows={[
            { label: 'Name', values: ['S•••• T••••••', 'S•••h T••••••e'], match: 'close', why: 'Two letters differ, common spelling' },
            { label: 'Year of birth', values: ['1994', '1961'], match: 'differs', why: '33 years apart' },
            { label: 'Place of birth', values: ['Hawassa', undefined], match: 'missing' },
            { label: 'Nationality', values: ['Ethiopian', 'Ethiopian'], match: 'equal', why: 'Weak sign: most customers' },
            { label: 'Identity number', values: ['•••• •••• ••12', '•••• •••• ••90'], match: 'differs' },
          ]}
        />
      </S>
      <S title="What each answer does">
        <Card className="px-4 py-1"><Facts rows={[['Not the same person', 'The same pair is not asked again until one of them changes.'], ['Same person', 'All services stop at once. The compliance officer takes over.'], ['Not sure', 'The case goes to a second person with the question.']]} /></Card>
      </S>
    </>
  );
}

function Difference() {
  return (
    <>
      <S title="Two records of the same half hour">
        <MatchTable
          caption="Ledger compared with the statement of the network"
          sources={[{ name: 'Ledger', note: '13:00 to 13:30' }, { name: 'Network statement', note: 'File 0471' }]}
          rows={[
            { label: 'Payments', values: ['1,204', '1,205'], match: 'differs', why: 'One more in the statement' },
            { label: 'Sum', values: [<Amount key="a" minor={914_220_000} currency={CUR} />, <Amount key="b" minor={915_420_000} currency={CUR} />], match: 'differs', why: 'ETB 12,000.00' },
            { label: 'Fees', values: [<Amount key="a" minor={602_000} currency={CUR} />, <Amount key="b" minor={602_000} currency={CUR} />], match: 'equal' },
          ]}
        />
      </S>
      <S title="Proposed journal" sub="The money belongs to somebody, so it waits on its own account until the owner is found.">
        <Journal currency={CUR} debit={[{ account: '1110', name: 'Settlement account at the network', minor: 1_200_000 }]} credit={[{ account: '2900', name: 'Money without an owner yet', note: 'Reference IPS-…-8790', minor: 1_200_000 }]} />
      </S>
      <S title="Second entry" sub="Adjustments need the amount from the source document, typed by the person who agrees. In this sample it is 12,000.">
        <Card className="max-w-lg p-4"><Rekey currency={CUR} check={async (v) => ({ equal: v === 1_200_000, left: 2 })} onEqual={() => {}} /></Card>
      </S>
    </>
  );
}

function Approval() {
  return (
    <>
      <S title="What changes"><Diff caption="Values before and after" same={41} rows={[{ label: 'Fee up to ETB 100', before: 'ETB 2.00', after: 'Free' }, { label: 'Fee, ETB 100.01 to 1,000', before: 'ETB 5.00', after: 'ETB 3.00' }]} /></S>
      <S title="Everything about it"><div className="bg-ink-750"><Onward to="/operations/changes/208" title="Open the full change" note="All four values, trial run, checks, reason and signatures" /></div></S>
    </>
  );
}

function Dispute() {
  return (
    <>
      <S title="Where it stands">
        <Card className="p-4"><StateTrack label="State of the dispute" steps={[{ key: 'a', label: 'Opened', at: '18 Dec, 09:12', state: 'done' }, { key: 'b', label: 'With the shop', at: '19 Dec, 10:40', state: 'done' }, { key: 'c', label: 'Decision', at: 'was due 21 Dec', state: 'bad' }, { key: 'd', label: 'Money back', state: 'next' }]} /></Card>
      </S>
      <S title="Both payments">
        <MatchTable
          caption="The two payments compared"
          sources={[{ name: 'First payment' }, { name: 'Second payment' }]}
          rows={[
            { label: 'Amount', values: [<Amount key="a" minor={64_500} currency={CUR} />, <Amount key="b" minor={64_500} currency={CUR} />], match: 'equal' },
            { label: 'Time', values: ['18 Dec, 08:55:02', '18 Dec, 08:55:41'], match: 'close', why: '39 seconds apart' },
            { label: 'Till', values: ['Till 2', 'Till 2'], match: 'equal' },
            { label: 'Receipt number', values: ['A-4471', undefined], match: 'missing', why: 'The shop printed one receipt' },
          ]}
        />
      </S>
      <S title="Answer of the shop"><Card className="px-4 py-3 text-sm leading-6 text-mist-200">“The first payment did not show on the till, so the customer paid again. Please return one.”</Card></S>
    </>
  );
}

const Paper = ({ back }: { back?: boolean }) => (
  <svg width="300" height="190" viewBox="0 0 300 190" aria-label="Sample document" role="img">
    <rect width="300" height="190" fill="#c6c6c6" />
    <rect width="300" height="34" fill="#8d8d8d" />
    {back ? <rect x="20" y="60" width="260" height="60" fill="#8d8d8d" /> : <><rect x="20" y="54" width="76" height="96" fill="#8d8d8d" /><circle cx="58" cy="90" r="16" fill="#c6c6c6" /><path d="M32 150q0-34 26-34t26 34z" fill="#c6c6c6" /></>}
    {(back ? [138, 156] : [60, 82, 104, 126]).map((y, i) => <rect key={y} x={back ? 20 : 116} y={y} width={[150, 118, 134, 90][i]} height="8" fill="#6f6f6f" />)}
    <text x="20" y="22" fontSize="12" fill="#161616" fontFamily="monospace">SAMPLE</text>
  </svg>
);

function Application() {
  return (
    <>
      <S title="Documents" sub="The staff number and the time lie over every picture.">
        <DocumentView watermark="STAFF 1042  22 DEC 14:10" views={[{ key: 'f', label: 'Licence', picture: <Paper /> }, { key: 'b', label: 'Back', picture: <Paper back /> }]} />
      </S>
      <S title="Three sources">
        <MatchTable
          caption="Typed data, document and register"
          sources={[{ name: 'Typed' }, { name: 'Document' }, { name: 'Register' }]}
          rows={[
            { label: 'Business name', values: ['Sample Kiosk', 'Sample Kiosk', 'Sample Kiosk PLC'], match: 'close', why: 'Legal form is missing' },
            { label: 'Licence number', values: ['14/112/88', '14/112/88', '14/112/88'], match: 'equal' },
            { label: 'Valid until', values: ['7 July 2027', '7 July 2027', '7 July 2027'], match: 'equal' },
          ]}
        />
      </S>
      <S title="Checks"><CheckLadder rungs={[{ label: 'Owner proven at level 3', state: 'passed' }, { label: 'Place at least 200 m from the next outlet', state: 'passed', detail: '640 m' }, { label: 'Deposit for the float', state: 'stopped', detail: 'ETB 20,000 expected, nothing received' }]} /></S>
    </>
  );
}

export function CaseBody({ id }: { id: string }) {
  const kind = id.endsWith('7f2m') ? 'screening' : id.startsWith('exc') ? 'difference' : id.startsWith('chg') ? 'approval' : id.startsWith('dsp') ? 'dispute' : id.startsWith('app') ? 'application' : 'payment';
  return { screening: <Screening />, difference: <Difference />, approval: <Approval />, dispute: <Dispute />, application: <Application />, payment: <Payment /> }[kind];
}
