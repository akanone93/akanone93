import { useEffect, useRef, useState, type ReactNode } from 'react';
import { useNavigate } from 'react-router';
import { AlertTriangle, ArrowRight, Ban, Check, Download, FileSpreadsheet, MessageSquare, MonitorUp, Phone, Plus, RotateCcw, Scale, ShieldCheck, Upload, UserRound } from 'lucide-react';
import { Button, Card, EnvBadge, SeriesChip, SERIES, StatusChip, Tag } from '../ui/primitives';
import { Notice, Select, TabPanel, Tabs, notify } from '../ui/kit';
import { CardHead, Footnote, Kpi, LiveStamp, Mini, MiniStrip, PageTitle } from '../ui/patterns';
import { Amount, BalanceBar, Exchange, Journal, LimitRows, ProofLine, formatMinor, type ProofPart } from '../ui/money';
import { CheckLadder, Deadline, DecisionDock, Diff, DockAction, Facts, History, Impact, KindTag, Quorum, QueueList, Ref, Reveal, StateTrack, Workbench, shortId, useKeys, type Voter } from '../ui/work';
import { DayRail, MoneyPath } from '../ui/flow';
import { BandChart, CalendarHeat, ChartHead, Funnel, MinuteStrip, MoneyStreams, SeriesMark, ShareBar, Spark, Waterfall } from '../ui/viz';
import { AccountTree, DataTable, type AccountNode, type Column } from '../ui/table';
import { ProofStrip } from '../ui/proof';
import { states } from '../ui/states';
import { NeedNote, SignSheet } from '../ui/sign';
import { AreaField, CheckRow, Combo, FileCheck, MoneyField, type FileState } from '../ui/forms';
import { AsOfBar, Checklist, EmergencyStop, Explain, UssdScreen } from '../ui/evidence';
import { Actions, Onward, SubjectBar } from '../app/workspace';
import { CaseBody } from './cases';
import { CUR, amounts, band, company, fall, heat, id, journals, legsDone, legsPending, marks, minutes, networks, queue, stops, streams, voters } from './data';

const m = (n: number) => `${formatMinor(n, CUR).whole}`;
const mn = (n: number) => `${(n / 1e6).toFixed(n >= 1e9 ? 0 : 1)}m`;

/* ---- Today ---------------------------------------------------------------------------- */

const PROOF: ProofPart[] = [
  { key: 'ledger', label: 'Ledger', state: 'proven', detail: '4,218,903 lines' },
  { key: 'safe', label: 'Safeguarded money', state: 'proven', detail: '3 bank accounts' },
  { key: 'net', label: 'Networks', state: 'proven', detail: 'to 14:00' },
  { key: 'cards', label: 'Cards', state: 'proven', detail: 'to 13:45' },
  { key: 'float', label: 'Agents’ float', state: 'proven', detail: '6,104 outlets' },
];

export function Today() {
  const nav = useNavigate();
  const [mode, setMode] = useState<'proven' | 'running' | 'broken'>('proven');
  const parts = PROOF.map((p) => (p.key !== 'net' ? p : mode === 'running' ? { ...p, state: 'running' as const, detail: '13:30 to 14:00' } : mode === 'broken' ? { ...p, state: 'broken' as const, detail: 'ETB 12,000.00, one payment', onOpen: () => nav('/operations/work') } : p));
  return (
    <>
      <PageTitle
        title="Today"
        sub="Tuesday 22 December 2026. The business day is open until 23:30."
        right={
          <Actions>
            <LiveStamp at="14:10:22" />
            <Button size="sm" variant="ghost" onClick={() => nav('/operations/wall')}>Wall<MonitorUp size={14} /></Button>
            <Select compact ariaLabel="State of the sample" value={mode} onChange={setMode} items={[{ value: 'proven', label: 'Sample: balanced' }, { value: 'running', label: 'Sample: checking' }, { value: 'broken', label: 'Sample: difference' }]} className="w-44" />
          </Actions>
        }
      />
      <ProofLine parts={parts} at="14:10" />
      <DayRail label="Business day" marks={marks} now={14.17} nowLabel="14:10" windows={[{ from: 12, to: 13.6, label: 'Peak hours' }]} />
      <div className="mt-6 grid grid-cols-2 gap-px bg-ink-750 xl:grid-cols-4">
        <Kpi label={`Customer money held, ${CUR}`} value="1.87bn" note={<Explain title="Customer money held" text="The sum of all wallets of customers, agents and merchants. It is never the bank’s own money." rows={[['Source', 'Ledger, accounts 2000 to 2200'], ['As of', '22 December 2026, 14:10:22'], ['Compared', 'Three bank accounts, equal']]} onOpen={() => nav('/operations/ledger')}>Covered 100% at three banks</Explain>} />
        <Kpi label="Payments today" value="418,204" note="12% more than last Tuesday" />
        <Kpi label="Completed at the first try" value="99.12%" note="Target 99.0%" />
        <Kpi label="Waiting for a person" value="37" note="Oldest: 1 day late" onClick={() => nav('/operations/work')} />
      </div>
      <MiniStrip>
        <Mini label="Held for review" value={9} onClick={() => nav('/operations/work')} />
        <Mini label="Outcome unknown" value={4} tone="bad" onClick={() => nav('/operations/movements/1')} />
        <Mini label="Differences" value={2} />
        <Mini label="Changes to sign" value={3} onClick={() => nav('/operations/changes/208')} />
        <Mini label="Applications" value={19} />
      </MiniStrip>
      <Card className="mt-6 p-4 sm:p-5">
        <ChartHead title="Where the money came from and went to" sub={`${CUR}, today until 14:10. The width of a stream is its amount. In is filled, out is outlined.`} right={<Button size="sm" variant="ghost" onClick={() => nav('/operations/ledger')}>Ledger<ArrowRight size={14} /></Button>} />
        <MoneyStreams sources={streams.in} uses={streams.out} centre="Customer money" title="Customer money today" format={mn} height={300} />
      </Card>
      <div className="mt-6 grid grid-cols-1 gap-6 xl:grid-cols-[minmax(0,1fr)_minmax(0,1.25fr)]">
        <Card className="p-4">
          <ChartHead title="Refused payments per 1,000" sub="By hour. The band is what the last six Tuesdays were like." right={<Tag color="yellow">Two hours outside</Tag>} />
          <BandChart points={band} title="Refused payments per 1,000" height={230} />
        </Card>
        <div className="min-w-0 bg-ink-850">
          <div className="px-4 pt-4"><CardHead title="Connections" sub="The last ten minutes. Time is what 99 of 100 answers needed." /></div>
          <DataTable
            dense
            caption="Connections and how they answer"
            rows={networks}
            rowKey={(n) => n.name}
            empty={{ title: 'No connection is set up' }}
            columns={[
              { key: 'n', head: 'Connection', role: 'title', cell: (n) => <span className="flex items-center gap-2.5 whitespace-nowrap"><n.icon size={15} strokeWidth={1.75} aria-hidden className="shrink-0" />{n.name}</span> },
              { key: 's', head: 'State', role: 'state', cell: (n) => (n.bad ? <span className="inline-flex items-center gap-1.5 text-amber-200"><AlertTriangle size={13} aria-hidden />Slow</span> : 'Normal') },
              { key: 'p', head: 'Answered', role: 'detail', align: 'end', cell: (n) => n.p },
              { key: 't', head: 'Time', role: 'detail', align: 'end', cell: (n) => n.t },
              { key: 'h', head: 'Last hour', role: 'wide', from: 480, cell: (n) => <Spark values={n.spark} label={`${n.name}, answer time in the last hour`} bad={n.bad} /> },
            ]}
          />
        </div>
      </div>
      <Footnote>Every figure opens the records behind it. Amounts come from the ledger, not from reports.</Footnote>
    </>
  );
}

/* ---- The wall ------------------------------------------------------------------------------ */

/** The same day on a large screen in the operations room: no names, no controls, readable from five metres. */
export function Wall() {
  const nav = useNavigate();
  return (
    <div className="fixed inset-0 z-[70] flex flex-col overflow-auto bg-ink-950" onDoubleClick={() => nav('/operations')}>
      <div className="relative">
        <span aria-hidden className="horizon-glow !h-[38vh]" />
        <div className="horizon !h-[2px]" aria-hidden>{PROOF.map((p) => <span key={p.key} data-state="proven" className="!h-[2px]" />)}</div>
        <span aria-hidden className="flare" style={{ left: '50%', top: 1, ['--flare-size' as string]: 1 }} />
      </div>
      <div className="relative flex flex-wrap items-baseline justify-between gap-6 px-6 pt-8 lg:px-16 lg:pt-12">
        <div className="text-2xl font-light text-mist-100 lg:text-[32px]">The books balance</div>
        <div className="tnum text-2xl font-light text-mist-300 lg:text-[32px]">14:10</div>
      </div>
      <div className="relative grid flex-1 grid-cols-1 items-center gap-10 px-6 py-10 lg:grid-cols-[minmax(0,1.2fr)_minmax(0,1fr)] lg:px-16">
        <div>
          <div className="text-lg text-mist-300 lg:text-2xl">Payments today</div>
          <div className="tnum text-[88px] font-light leading-none tracking-[-0.02em] text-mist-100 lg:text-[176px]">418,204</div>
          <div className="mt-6"><MinuteStrip values={minutes} label="Payments per minute in the last hour" height={88} /></div>
        </div>
        <ul className="grid gap-px bg-ink-750">
          {[['Completed at the first try', '99.12%', false], ['Outcome unknown', '4', true], ['Waiting for a person', '37', false], ['Slow connection', 'Instant network', true]].map(([l, v, bad]) => (
            <li key={String(l)} className="flex items-baseline justify-between gap-6 bg-ink-950 py-5">
              <span className="text-lg text-mist-300 lg:text-2xl">{l}</span>
              <span className={bad ? 'tnum flex items-center gap-4 text-3xl font-light text-amber-200 lg:text-5xl' : 'tnum text-3xl font-light text-mist-100 lg:text-5xl'}>{bad && <AlertTriangle size={32} strokeWidth={1.25} aria-label="Needs a look" />}{v}</span>
            </li>
          ))}
        </ul>
      </div>
      <div className="px-6 pb-8 text-sm text-mist-500 lg:px-16">Example Bank · sample data · no personal data on this screen</div>
    </div>
  );
}

/* ---- One movement -------------------------------------------------------------------------- */

export function Movement() {
  const [done, setDone] = useState(false);
  const total = 4_862_075;
  return (
    <>
      <PageTitle
        section="Money"
        title="K7QF-2M9D-81X"
        sub={<span className="inline-flex flex-wrap items-center gap-x-3 gap-y-1"><StatusChip state={done ? 'completed' : 'pending'} map={states('movement')} /><span>Transfer to another bank, 22 December 2026, 14:07</span></span>}
        right={<Button variant="soft" size="sm" onClick={() => setDone((d) => !d)}>{done ? 'Back to waiting' : 'Let the network answer'}<RotateCcw size={14} /></Button>}
      />
      <Card className="px-4 pb-6 pt-5 sm:px-6">
        <div className="mb-6 flex flex-wrap items-end justify-between gap-4">
          <div>
            <div className="text-sm text-mist-300">{done ? 'Arrived' : 'On its way'}</div>
            <Amount minor={4_850_000} currency={CUR} size="hero" />
          </div>
          <div className="text-xs leading-5 text-mist-400 sm:text-end">
            {done ? 'Arrived after 1 min 33 s' : <>The network has not answered. The money stays held.<br />Nothing is sent a second time.</>}
          </div>
        </div>
        <MoneyPath stops={stops.map((s) => (s.key === 'h' && done ? { ...s, held: false, title: 'Taken from hold', sub: '14:09:04' } : s))} legs={done ? legsDone : legsPending} label="The road of this payment" />
      </Card>
      <div className="mt-6">
        <ProofStrip
          proofs={[
            { key: 'c', label: 'Confirmed', by: 'Own phone, fingerprint', at: '14:07:31', state: 'proven', onOpen: () => notify('info', 'What was signed', 'Amount, payee, charges and time, as the phone showed them.') },
            { key: 'i', label: 'Ordered', by: 'Money engine', at: '14:07:31', state: 'proven' },
            { key: 'p', label: 'Permitted', by: 'Guard', at: '14:07:32', state: 'proven', note: 'number 88,412' },
            { key: 's', label: 'Answered', by: 'Gate of the network', at: done ? '14:09:04' : undefined, state: done ? 'proven' : 'expected' },
            { key: 'w', label: 'Second check', by: 'The watch', at: done ? '14:09:05' : undefined, state: done ? 'proven' : 'expected' },
          ]}
        />
      </div>
      <div className="mt-6 grid grid-cols-1 items-start gap-6 xl:grid-cols-[minmax(0,1.35fr)_minmax(0,1fr)]">
        <div className="min-w-0 space-y-6">
          <section>
            <CardHead title="Journal" sub={done ? 'Posted at 14:09:04 as one journal.' : 'This is what will be posted when the network confirms.'} />
            <Journal
              currency={CUR}
              debit={[{ account: '2000', name: 'Customer wallets', owner: shortId(id('wal', 'n8kq')), minor: total }]}
              credit={[
                { account: '2400', name: 'Owed to payment networks', note: 'Instant network', minor: 4_850_000 },
                { account: '4000', name: 'Fees', note: 'Transfer to another bank', minor: 10_500 },
                { account: '2500', name: 'Taxes to pay', note: '15% on the fee', minor: 1_575 },
              ]}
            />
          </section>
          <section>
            <CardHead title="Checks before sending" sub="In the order they ran. The first refusal would have ended the payment." />
            <CheckLadder
              rungs={[
                { label: 'Service and channel', state: 'passed' },
                { label: 'Customer and account', state: 'passed', detail: 'Name check: match' },
                { label: 'Approval', state: 'passed', detail: 'Signed on the phone, for this amount and payee' },
                { label: 'Limits', state: 'passed', detail: 'ETB 51,379.25 left today' },
                { label: 'Risk and screening', state: 'passed', detail: 'Score 212 of 1,000' },
                { label: 'Money', state: 'passed', detail: 'ETB 48,620.75 held' },
              ]}
            />
          </section>
        </div>
        <div className="min-w-0 space-y-6">
          <Card className="px-4 pb-3 pt-4">
            <CardHead title="Details" />
            <Facts
              rows={[
                ['Movement', <Ref key="a" short>{id('mov', 't2m4')}</Ref>],
                ['Network reference', <Ref key="b">IPS-20261222-884120</Ref>],
                ['Customer pays', <Amount key="c" minor={total} currency={CUR} />],
                ['Receiver gets', <Amount key="d" minor={4_850_000} currency={CUR} />],
                ['Route', 'Instant network, chosen for speed'],
                ['Price from', 'Fees version 14, limits version 9'],
              ]}
            />
          </Card>
          <Card className="px-4 pb-4 pt-4">
            <CardHead title="History" sub="Circle: customer. Square: staff. Hollow: system. Diamond: outside." />
            <History
              entries={[
                ...(done ? [{ at: '14:09:04', who: 'outside' as const, name: 'Instant network', title: 'Confirmed', detail: 'answer to the fourth question' }] : [{ at: '14:09:02', who: 'system' as const, title: 'Asked again', detail: 'next time in 5 min' }]),
                { at: '14:08:02', who: 'system', title: 'Customer told that it takes longer' },
                { at: '14:07:32', who: 'system', title: 'Sent to the instant network' },
                { at: '14:07:31', who: 'customer', title: 'Approved with fingerprint', detail: 'app, own phone' },
                { at: '14:07:12', who: 'customer', title: 'Asked for the price' },
              ]}
            />
          </Card>
        </div>
      </div>
    </>
  );
}

/* ---- The workbench ----------------------------------------------------------------------------- */

const ASK: Record<string, { question: string; effect: string; context: string; yes: [string, string]; no: [string, string] }> = {
  'Held payment': { question: 'Send this payment?', effect: 'Release: the money leaves at once. Do not send: the money is free again and the customer is told.', context: 'The payment waits. The customer sees “We are checking this payment” and a time.', yes: ['Release', 'Released'], no: ['Do not send', 'Not sent'] },
  'Screening hit': { question: 'Is this the same person?', effect: 'Both answers need a second person before they count.', context: 'The account works as before until there is an answer.', yes: ['Not the same', 'Not the same person'], no: ['Same person', 'Same person'] },
  Difference: { question: 'Book the money as unclear?', effect: 'The journal is posted when a second person has typed the amount and agreed.', context: 'The bank statement has one payment more than the ledger.', yes: ['Propose', 'Proposed'], no: ['Ask the network', 'Question sent'] },
  'Change to sign': { question: 'Look at this change?', effect: 'It is signed on its own page, where every value and every signature stands.', context: 'Fees for transfers between customers. It needs two people, one of them in the safety console.', yes: ['Open the change', ''], no: ['Object', 'Objected'] },
  Dispute: { question: 'Give one payment back?', effect: 'The shop pays. The customer sees the money at once.', context: 'The customer says that one purchase was paid twice.', yes: ['Give back', 'Given back'], no: ['Reject', 'Rejected'] },
  'Agent application': { question: 'Accept this outlet?', effect: 'It can work when the deposit has arrived.', context: 'An agent with one outlet asks for a second one.', yes: ['Accept', 'Accepted'], no: ['Ask for more', 'Question sent'] },
};

export function Work() {
  const [items, setItems] = useState(queue);
  const [at, setAt] = useState(queue[0].id);
  const [phoneList, setPhoneList] = useState(false);
  const it = items.find((q) => q.id === at) ?? items[0];
  const held = it.kind === 'Held payment';
  const ask = ASK[it.kind] ?? ASK['Held payment'];
  const nav = useNavigate();
  const [signing, setSigning] = useState<{ says: ReactNode; onStop: () => void } | null>(null);
  const wait = useRef(0);
  const stop = () => {
    clearTimeout(wait.current);
    setSigning(null);
  };
  useEffect(() => () => clearTimeout(wait.current), []);
  /** The key signs one sentence: the answer, the amount and the number of the case. */
  const ask1 = ([label, word]: [string, string]) => {
    if (it.done || signing) return;
    if (!word) return nav('/operations/changes/208');
    setSigning({ says: <>{label}{amounts[it.id] ? <>, <Amount minor={amounts[it.id]} currency={CUR} className="!text-xs" /></> : null}, case <span className="ltr font-mono">{shortId(it.id)}</span></>, onStop: stop });
    wait.current = window.setTimeout(() => decide(word), 1100);
  };
  const decide = (word: string) => {
    setSigning(null);
    const i = items.findIndex((q) => q.id === at);
    setItems((l) => l.map((q) => (q.id === at ? { ...q, done: true, meta: word, deadline: 'Decided' , urgency: 'calm' } : q)));
    const next = items.slice(i + 1).find((q) => !q.done) ?? items.find((q) => !q.done && q.id !== at);
    if (next) setAt(next.id);
    notify('success', word, 'The next item is open.');
  };
  useKeys({ r: () => ask1(ask.yes), x: () => ask1(ask.no), c: () => notify('info', 'Call the customer', 'Numbers from the record, never from the case.') });
  return (
    <Workbench
      title="My queue"
      showList={phoneList}
      head={
        <div className="flex items-end justify-between gap-3">
          <div>
            <h2 className="text-xl font-normal leading-7 text-mist-100">My queue</h2>
            <p className="mt-0.5 text-xs text-mist-400">{items.filter((q) => !q.done).length} waiting, sorted by time left</p>
          </div>
          <span className="flex gap-1" aria-hidden><kbd className="key">J</kbd><kbd className="key">K</kbd></span>
        </div>
      }
      list={
        <QueueList
          label="My queue"
          items={items.map((q) => ({ ...q, amount: amounts[q.id] ? <Amount minor={amounts[q.id]} currency={CUR} className="!text-xs" /> : undefined }))}
          value={at}
          onChange={(id) => {
            stop();
            setAt(id);
            setPhoneList(false);
          }}
        />
      }
      side={
        <div className="space-y-6">
          <section>
            <h2 className="mb-1 text-base text-mist-100">Customer</h2>
            <Facts rows={[['Since', 'March 2024'], ['Level', 'Level 2, proven'], ['Phone', 'New phone, 3 h ago'], ['Payments', '214, none disputed'], ['Usual', 'ETB 400 to 2,500']]} />
          </section>
          <section className="space-y-3">
            <h2 className="text-base text-mist-100">Contact</h2>
            <Reveal label="Phone number" masked="+251 9•• ••• •47" value="+251 911 000 047" reasons={['To call about this case', 'To check a request', 'Audit']} seconds={30} />
            <Reveal label="Full name" masked="S•••• T••••••" value="Sample Person" reasons={['To call about this case', 'To check a request', 'Audit']} seconds={30} />
          </section>
          <section>
            <h2 className="mb-3 text-base text-mist-100">Earlier decisions</h2>
            <History entries={[{ at: '4 Sep', who: 'staff', name: 'Dawit K.', title: 'Released', detail: 'customer confirmed by call' }, { at: '2 May', who: 'system', title: 'Released', detail: 'known payee' }]} />
          </section>
        </div>
      }
      dock={
        <DecisionDock signing={signing} question={it.done ? 'Decided' : ask.question} effect={it.done ? 'The decision is in the history of the case.' : ask.effect}>
          <DockAction label="Call" k="C" variant="ghost" onClick={() => notify('info', 'Call the customer', 'Numbers from the record, never from the case.')} />
          <DockAction label={ask.no[0]} k="X" variant={held ? 'danger' : 'soft'} onClick={() => ask1(ask.no)} disabled={it.done} />
          <DockAction label={ask.yes[0]} k="R" variant="primary" onClick={() => ask1(ask.yes)} disabled={it.done} />
        </DecisionDock>
      }
    >
      <button type="button" onClick={() => setPhoneList(true)} className="mb-4 text-sm text-link lg:hidden">← All items</button>
      <div className="flex flex-wrap items-center gap-3">
        <KindTag kind={it.id.startsWith('exc') ? 'difference' : it.id.startsWith('dsp') ? 'dispute' : it.id.startsWith('chg') ? 'approval' : it.id.startsWith('app') ? 'application' : it.id.endsWith('7f2m') ? 'screening' : 'fraud'}>{it.kind}</KindTag>
        <Ref short>{it.id}</Ref>
        <Deadline text={it.deadline} urgency={it.urgency} className="ms-auto" />
      </div>
      <h2 className="mt-3 text-2xl font-normal leading-8 text-mist-100">{it.title}</h2>
      <p className="mt-1 max-w-2xl text-sm text-mist-300">{ask.context}</p>
      {held && <Card className="mt-5 p-4 sm:p-5">
        <div className="flex flex-wrap items-end justify-between gap-4">
          <div>
            <div className="text-sm text-mist-300">Would be sent</div>
            <Amount minor={amounts[it.id] ?? 640_000} currency={CUR} size="tile" className="mt-1" />
          </div>
          <div className="text-sm text-mist-300 sm:text-end">to an account at another bank<div className="ltr text-xs text-mist-500">•••• 4471, name check: match</div></div>
        </div>
      </Card>}
      <CaseBody key={it.id} id={it.id} />
    </Workbench>
  );
}

/* ---- A change to sign ---------------------------------------------------------------------------- */

export function Change() {
  const [v, setV] = useState<Voter[]>(voters);
  const signed = v.some((x) => x.name === 'You' && x.state === 'yes');
  const [sheet, setSheet] = useState(false);
  const vote = (state: 'yes' | 'no') => setV((l) => l.map((x) => (x.name === 'You' ? { ...x, state, at: '14:10' } : x)));
  const rows = [
    { label: 'Fee up to ETB 100', before: 'ETB 2.00', after: 'Free' },
    { label: 'Fee, ETB 100.01 to 1,000', before: 'ETB 5.00', after: 'ETB 3.00' },
    { label: 'Fee above ETB 1,000', note: 'Largest fee ETB 25.00, as before', before: '0.5%', after: '0.4%' },
    { label: 'Free transfers per month', after: '3', note: 'New. The receipt shows how many are left' },
  ];
  return (
    <div className="-mb-12">
      <PageTitle section="Changes" title="Fees, transfers inside" sub={<NeedNote need="wait" />} right={<StatusChip state="waiting" map={states('change')} />} />
      <div className="mb-6 bg-ink-850 px-4 py-4 sm:px-5">
        <StateTrack
          label="State of the change"
          steps={[
            { key: 'prepared', label: 'Prepared', at: '22 Dec, 11:20', state: 'done' },
            { key: 'first', label: 'First signature', at: signed ? '22 Dec, 14:10' : 'Now', state: signed ? 'done' : 'now' },
            { key: 'look', label: 'Second look', at: signed ? 'Now' : undefined, state: signed ? 'now' : 'next' },
            { key: 'sight', label: 'In sight of all', at: '24 hours', state: 'next' },
            { key: 'active', label: 'In effect', at: '5 Jan, 00:00', state: 'next' },
          ]}
        />
      </div>
      <div className="grid grid-cols-1 items-start gap-6 xl:grid-cols-[minmax(0,1fr)_340px]">
        <div className="min-w-0 space-y-6">
          <section>
            <CardHead title="What changes" sub="Fees, transfer between customers, level 1 and 2." />
            <Diff
              caption="Values before and after the change"
              same={41}
              rows={rows}
            />
          </section>
          <section>
            <CardHead title="What it would have done" sub="Trial run over the 9.4 million payments of the last 30 days." />
            <Impact
              items={[
                { label: 'Payments affected', value: '3.1m', note: '33% of all' },
                { label: 'Income per month', value: '−7.9m', note: 'ETB, 11% less', tone: 'watch' },
                { label: 'New refusals', value: '0', note: 'No customer loses a service' },
                { label: 'Agents’ commission', value: '±0', note: 'Not part of this change' },
              ]}
            />
          </section>
          <section>
            <CardHead title="Checks" />
            <CheckLadder rungs={[{ label: 'Every amount has exactly one fee', state: 'passed' }, { label: 'Not above the largest fee of the country', state: 'passed', detail: 'Country pack 2026.4' }, { label: 'Texts exist in all languages', state: 'passed', detail: 'Amharic, Afaan Oromo, Tigrinya, Somali, English' }, { label: 'Notice to customers', state: 'passed', detail: '14 days, required: 10' }]} />
          </section>
        </div>
        <div className="min-w-0 space-y-6">
          <Card className="p-4"><Quorum need={2} voters={v} title="Signatures" /></Card>
          <Card className="px-4 pb-3 pt-4">
            <CardHead title="Reason" />
            <p className="text-sm leading-6 text-mist-200">Small transfers are the first thing new customers try. One in four stops at the fee.</p>
            <p className="mt-2 text-xs text-mist-400">Hana B., 22 December 2026</p>
          </Card>
        </div>
      </div>
      <div className="-mx-4 mt-8 sm:-mx-6 lg:-mx-8">
        <DecisionDock question={signed ? 'Your signature is given' : 'Sign this change?'} effect={signed ? 'The second look comes next, in the safety console. Until 5 January every person who may sign can object.' : 'It then needs the second look in the safety console and stays in sight of all who may sign for 24 hours.'}>
          <DockAction label="Object" variant="soft" onClick={() => vote('no')} />
          <DockAction label="Sign" variant="primary" onClick={() => setSheet(true)} disabled={signed} />
        </DecisionDock>
      </div>
      <SignSheet open={sheet} onOpenChange={setSheet} title="Fees, transfers inside" says="The first of two signatures." digest="K4TN80VBQ2RC5W1D" effect="Your signature counts for exactly these values. If one of them changes, it is void. The earliest start is 5 January 2027, 00:00." onSign={() => new Promise((ok) => setTimeout(() => { vote('yes'); ok({ ok: true, at: '14:10:22' }); }, 900))}>
        <Diff caption="Values before and after the change" rows={rows} />
      </SignSheet>
    </div>
  );
}

/* ---- One customer ---------------------------------------------------------------------------------------- */

export function Customer() {
  const [tab, setTab] = useState('overview');
  return (
    <>
      <SubjectBar
        mark={<UserRound size={18} strokeWidth={1.6} />}
        name="S•••• T••••••"
        line="Customer since March 2024 · Hawassa · Amharic · opened for case cas_…7f3k"
        chips={<><Tag>Level 2</Tag><Tag color="green">Active</Tag><Tag color="orange">New phone</Tag></>}
        right={<><Button size="sm" variant="ghost">Message<MessageSquare size={14} /></Button><Button size="sm" variant="ghost">Call<Phone size={14} /></Button><Button size="sm" variant="danger">Block access<Ban size={14} /></Button></>}
      />
      <div className="px-4 pb-12 pt-2 sm:px-6 lg:px-8">
        <Tabs label="Customer" value={tab} onChange={setTab} tabs={['Overview', 'Accounts', 'Payments', 'Security', 'Agreements', 'Cases'].map((l) => ({ value: l.toLowerCase(), label: l }))}>
          <TabPanel value="overview" className="pt-6 outline-none">
            <div className="grid grid-cols-1 items-start gap-6 xl:grid-cols-[minmax(0,1.3fr)_minmax(0,1fr)]">
              <div className="space-y-6">
                <Card className="p-4 sm:p-5">
                  <CardHead title="Main wallet" sub="Solid: free to use. Hatched: held for payments on their way." />
                  <BalanceBar available={5_137_925} held={4_862_075} currency={CUR} holds="ETB 48,620.75 for a transfer to another bank, until it has an outcome" />
                </Card>
                <Card className="p-4 sm:p-5">
                  <CardHead title="Limits today" right={<Button size="sm" variant="soft">Give a temporary limit<ArrowRight size={14} /></Button>} />
                  <LimitRows currency={CUR} rows={[{ label: 'Transfers', used: 4_850_000, limit: 10_000_000 }, { label: 'Cash out', used: 300_000, limit: 2_000_000 }, { label: 'Balance', used: 10_000_000, limit: 30_000_000, note: 'Largest balance at level 2' }]} />
                </Card>
              </div>
              <div className="space-y-6">
                <Card className="px-4 pb-4 pt-4">
                  <CardHead title="Contact" sub="Masked until there is a reason. Every view is recorded." />
                  <div className="grid grid-cols-1 gap-4 sm:grid-cols-2 xl:grid-cols-1 2xl:grid-cols-2">
                    <Reveal label="Full name" masked="S•••• T••••••" value="Sample Person" reasons={['To call the customer', 'To check a request', 'Audit']} seconds={20} />
                    <Reveal label="Phone number" masked="+251 9•• ••• •47" value="+251 911 000 047" reasons={['To call the customer', 'To check a request', 'Audit']} seconds={20} />
                    <Reveal label="Identity number" masked="•••• •••• ••12" value="0000 0000 0012" reasons={['To check a request', 'Audit']} seconds={20} />
                    <Reveal label="Address" masked="Hawassa, ••••••••" value="Hawassa, sample street 1" reasons={['To send a card', 'Audit']} seconds={20} />
                  </div>
                </Card>
                <Card className="px-4 pb-4 pt-4">
                  <CardHead title="Last events" />
                  <History entries={[{ at: '14:07', who: 'customer', title: 'Transfer to another bank', detail: 'waits for the network' }, { at: '11:02', who: 'customer', title: 'Signed in on a new phone' }, { at: '11:01', who: 'system', title: 'Limits lowered for one day' }, { at: '20 Dec', who: 'staff', name: 'Dawit K.', title: 'Answered a question about fees' }]} />
                </Card>
              </div>
            </div>
          </TabPanel>
        </Tabs>
      </div>
    </>
  );
}

const SALARY = [
  { line: 14, person: 'A•••• G••••', account: '•••• 2210', minor: 1_820_000, note: 'The name does not match the account', bad: false },
  { line: 87, person: 'M•••• H•••••', account: '•••• 7716', minor: 4_950_000, note: 'Twice the amount of November', bad: false },
  { line: 131, person: 'T••••• W••', account: '•••• 0402', minor: 1_460_000, note: 'The account number is not correct', bad: true },
];

/* ---- The ledger ----------------------------------------------------------------------------------------- */

const A = (n: number, normal: 'debit' | 'credit') => <Amount key={normal} minor={n} currency={CUR} />;
const TREE: AccountNode[] = [
  { code: '1000', name: 'Money at banks and networks', normal: 'debit', amount: A(191_640_000_000, 'debit'), children: [
    { code: '1100', name: 'Safeguarded money', note: 'Three accounts at three banks', normal: 'debit', amount: A(187_230_000_000, 'debit') },
    { code: '1110', name: 'Settlement accounts', normal: 'debit', amount: A(3_190_000_000, 'debit') },
    { code: '1300', name: 'Owed by networks and partners', normal: 'debit', amount: A(1_220_000_000, 'debit') },
  ] },
  { code: '2000', name: 'Money of customers', normal: 'credit', amount: A(187_230_000_000, 'credit'), children: [
    { code: '2010', name: 'Customer wallets', note: '2,418,006 wallets', normal: 'credit', amount: A(151_120_000_000, 'credit') },
    { code: '2100', name: 'Agents’ float', note: '6,104 outlets', normal: 'credit', amount: A(27_940_000_000, 'credit') },
    { code: '2200', name: 'Merchants', note: '38,211 shops', normal: 'credit', amount: A(8_170_000_000, 'credit') },
  ] },
  { code: '2400', name: 'Owed to networks and partners', normal: 'credit', amount: A(2_940_000_000, 'credit') },
  { code: '4000', name: 'Fees and commission', normal: 'credit', amount: A(1_470_000_000, 'credit') },
];

type J = (typeof journals)[number];
const JCOLS: Column<J>[] = [
  { key: 'ref', head: 'Reference', role: 'title', cell: (j) => <span className="font-mono text-xs">{j.ref}</span> },
  { key: 'what', head: 'What', role: 'detail', cell: (j) => j.what },
  { key: 'time', head: 'Posted', role: 'detail', cell: (j) => <span className="tnum">{j.at}</span>, sortable: true },
  { key: 'state', head: 'State', role: 'state', cell: (j) => <Tag color={j.kind === 'Adjustment' ? 'orange' : 'gray'}>{j.kind}</Tag> },
  { key: 'minor', head: 'Sum', role: 'amount', cell: (j) => <Amount minor={j.minor} currency={CUR} />, sortable: true },
];

export function Ledger() {
  const nav = useNavigate();
  const [past, setPast] = useState(false);
  const [sort, setSort] = useState<{ key: string; dir: 'asc' | 'desc' }>({ key: 'time', dir: 'desc' });
  const [picked, setPicked] = useState<string[]>([]);
  const rows = [...journals].sort((a, b) => (sort.key === 'minor' ? a.minor - b.minor : a.at.localeCompare(b.at)) * (sort.dir === 'asc' ? 1 : -1));
  return (
    <>
      <PageTitle section="Money" title="Ledger" sub="Every account with its balance. The two sides are always equal." right={<Actions><Button size="sm" variant="soft" onClick={() => setPast((p) => !p)}>{past ? 'Back to now' : 'Show an earlier day'}<RotateCcw size={14} /></Button><Button size="sm">Prove now<Scale size={14} /></Button></Actions>} />
      {past && <AsOfBar when="30 November 2026, end of the day" onNow={() => setPast(false)}>Closed and signed. Nothing can be changed here.</AsOfBar>}
      <AccountTree label="Accounts" nodes={TREE} open={['1000', '2000']} />
      <div className="horizon" aria-hidden><span data-state="proven" /></div>
      <div className="grid grid-cols-[minmax(0,1fr)_auto] items-center gap-4 bg-ink-850 py-3 text-sm md:grid-cols-[minmax(0,1fr)_190px_190px]">
        <span className="px-4 text-mist-100">Both sides</span>
        <span className="pe-4 text-end"><Amount minor={191_640_000_000} currency={CUR} /></span>
        <span className="hidden pe-4 text-end md:block"><Amount minor={191_640_000_000} currency={CUR} /></span>
      </div>
      <div className="mt-8">
        <CardHead title="Last journals" sub="A journal is never changed. A mistake is put right by a second one." />
        <DataTable rows={rows} columns={JCOLS} rowKey={(j) => j.ref} to={() => '/operations/movements/1'} caption="Last journals" empty={{ title: 'No journal in this time' }} sort={sort} onSort={setSort} selected={picked} onSelect={setPicked} bulk={() => <button type="button" onClick={() => notify('info', 'The export is being made', 'It appears under “Reports” when it is ready.')} className="h-8 cursor-pointer px-3 hover:bg-white/10">Export</button>} more onMore={() => nav('/operations/ledger')} />
      </div>
    </>
  );
}

/* ---- The system ---------------------------------------------------------------------------------------------- */

export function System() {
  const [stopped, setStopped] = useState(false);
  const [list, setList] = useState([
    { key: 'a', label: 'Yesterday is closed and proven', by: 'Dawit K.', at: '07:52' },
    { key: 'b', label: 'Bank statements have arrived', by: 'Dawit K.', at: '08:04' },
    { key: 'c', label: 'Cash requests of agents are answered', note: 'Four are open' },
    { key: 'd', label: 'Next settlement can start', blocked: 'Waits for the answer of the instant network' },
  ] as { key: string; label: string; note?: string; by?: string; at?: string; blocked?: string }[]);
  return (
    <>
      <PageTitle section="Control" title="System" sub="What runs, what is slow, and what can be stopped." right={<LiveStamp at="14:10:22" />} />
      <div className="grid grid-cols-1 items-start gap-6 xl:grid-cols-2">
        <section>
          <CardHead title="Services" sub="Stopping needs one person and a reason. Starting again needs two." />
          <div className="space-y-px bg-ink-750">
            <EmergencyStop name="Transfers to other banks" running={!stopped} since={stopped ? 'at 14:10 by you, for: outcome unknown at the network' : '3 December 2026'} stops="New transfers to other banks" keeps="Transfers between wallets, cards, bills, balance" reasons={['Outcome unknown at the network', 'Suspected attack', 'Wrong fee or limit', 'Order of the authority']} onStop={() => setStopped(true)} onAskStart={() => { setStopped(false); notify('success', 'Asked for a second person', 'In this sample the service starts at once.'); }} />
            <EmergencyStop name="Cash-out at agents" running since="12 November 2026" stops="New cash-out at every agent" keeps="Cash-in, transfers, bills" reasons={['Suspected attack', 'Shortage of cash', 'Order of the authority']} onStop={() => notify('warning', 'Not in this sample')} onAskStart={() => {}} />
          </div>
        </section>
        <section>
          <CardHead title="Morning checklist" sub="Each line is confirmed by the person who looked." />
          <Checklist items={list} onConfirm={(k) => setList((l) => l.map((x) => (x.key === k ? { ...x, by: 'You', at: '14:10', note: undefined } : x)))} />
        </section>
      </div>
    </>
  );
}

/* ---- Business portal ------------------------------------------------------------------------------------------- */

export function Business() {
  const [left, setLeft] = useState([
    { id: 1, what: 'Salaries, December', who: 'File with 212 people, by Liya M.', minor: 318_640_000, due: 'Pay day: 24 December', soon: false, need: '1 of 2 agreed' },
    { id: 2, what: 'Fuel supplier', who: 'Bank account changed 2 days ago', minor: 18_450_000, due: 'Due today', soon: true, need: '0 of 1 agreed' },
    { id: 3, what: 'Office rent', who: 'Every month, by Samuel D.', minor: 6_500_000, due: 'Due 28 December', soon: false, need: '0 of 1 agreed' },
  ]);
  return (
    <>
      <PageTitle title="Sample Trading PLC" sub="Three payments wait for your approval." right={<Actions><Button size="sm" variant="soft">Pay from a file<Upload size={14} /></Button><Button size="sm">New payment<Plus size={14} /></Button></Actions>} />
      <div className="grid grid-cols-1 gap-px bg-ink-750 md:grid-cols-3">
        {company.map((c) => (
          <button key={c.name} type="button" className="cursor-pointer bg-ink-850 p-4 text-start outline-none hover:bg-ink-800 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white sm:p-5">
            <span className="flex items-center gap-2 text-sm text-mist-300"><c.icon size={15} strokeWidth={1.75} aria-hidden />{c.name}</span>
            <Amount minor={c.value} currency={CUR} size="tile" className="mt-3" />
            <span className="mt-2 block text-xs text-mist-400">{c.no}</span>
          </button>
        ))}
      </div>
      <div className="mt-8 grid grid-cols-1 items-start gap-8 xl:grid-cols-[minmax(0,1.5fr)_minmax(0,1fr)]">
        <section>
          <CardHead title="Waiting for your approval" sub="The approval is given on your phone, with the amount and the receiver." />
          <ul className="divide-y divide-ink-750 bg-ink-850">
            {left.map((x) => (
              <li key={x.id} className="flex flex-wrap items-center gap-x-6 gap-y-3 px-4 py-4 sm:px-5">
                <span className="min-w-[180px] flex-1">
                  <span className="block text-base text-mist-100">{x.what}</span>
                  <span className="mt-0.5 flex items-center gap-1.5 text-xs text-mist-400">{x.id === 2 && <AlertTriangle size={12} className="text-amber-400" aria-hidden />}{x.who}</span>
                </span>
                <span className="w-full sm:w-auto sm:text-end">
                  <Amount minor={x.minor} currency={CUR} className="!text-base" />
                  <span className="mt-0.5 flex items-center gap-3 text-xs text-mist-400 sm:justify-end"><span>{x.need}</span><Deadline text={x.due} urgency={x.soon ? 'soon' : 'calm'} /></span>
                </span>
                <span className="flex gap-2">
                  <Button size="sm" variant="soft">Look</Button>
                  <Button size="sm" variant="tertiary" onClick={() => { setLeft((l) => l.filter((y) => y.id !== x.id)); notify('success', 'Approved', x.what); }}>Approve<Check size={14} /></Button>
                </span>
              </li>
            ))}
            {left.length === 0 && (
              <li className="relative px-4 py-12 text-center">
                <div className="horizon sweep absolute inset-x-0 top-0"><span data-state="proven" /></div>
                <ShieldCheck size={24} strokeWidth={1.5} className="mx-auto text-mist-400" aria-hidden />
                <div className="mt-3 text-base text-mist-100">Nothing waits for you</div>
                <div className="mt-1 text-xs text-mist-400">New payments appear here and on your phone.</div>
              </li>
            )}
          </ul>
        </section>
        <section>
          <CardHead title="Next 14 days" sub="Known payments and expected income." />
          <Card className="p-4">
            <Waterfall height={230} title="Next 14 days" format={mn} steps={[{ label: 'Now', value: 197.1e6, kind: 'level' }, { label: 'Expected', value: 214e6, kind: 'in' }, { label: 'Salaries', value: 318.6e6, kind: 'out' }, { label: 'Suppliers', value: 41.2e6, kind: 'out' }, { label: '5 Jan', value: 51.3e6, kind: 'level' }]} />
          </Card>
        </section>
      </div>
      <section className="mt-8">
        <CardHead title="Salaries, December" sub="Checked before anyone can approve. Three lines need a look." right={<Button size="sm" variant="ghost">Open the file<FileSpreadsheet size={14} /></Button>} />
        <DataTable
          dense
          caption="Lines of the file that need a look"
          rows={SALARY}
          rowKey={(r) => String(r.line)}
          empty={{ title: 'No line needs a look' }}
          columns={[
            { key: 'l', head: 'Line', role: 'detail', cell: (r) => <span className="tnum"><span className="md:hidden">Line </span>{r.line}</span>, width: '72px' },
            { key: 'p', head: 'Person', role: 'title', cell: (r) => r.person },
            { key: 'a', head: 'Account', role: 'detail', cell: (r) => <span className="ltr">{r.account}</span> },
            { key: 'm', head: 'Amount', role: 'amount', cell: (r) => <Amount minor={r.minor} currency={CUR} /> },
            { key: 'c', head: 'Check', role: 'detail', cell: (r) => <span className={r.bad ? 'inline-flex items-center gap-1.5 text-rose-300' : 'inline-flex items-center gap-1.5 text-amber-200'}><AlertTriangle size={13} aria-hidden />{r.note}</span> },
          ]}
        />
      </section>
    </>
  );
}

/* ---- All parts ----------------------------------------------------------------------------------------------------- */

function Part({ id, title, note, children }: { id: string; title: string; note: string; children: ReactNode }) {
  return (
    <section id={id} className="scroll-mt-16 border-t border-ink-600 pt-4">
      <h2 className="font-mono text-sm text-mist-100">{title}</h2>
      <p className="mb-4 mt-1 max-w-3xl text-sm text-mist-400">{note}</p>
      {children}
    </section>
  );
}

function Fields() {
  const [money, setMoney] = useState<number | null>(4_850_000);
  const [bank, setBank] = useState<string | null>(null);
  const [text, setText] = useState('Customer confirmed the payment by phone.');
  const [tick, setTick] = useState(true);
  const [file, setFile] = useState<FileState>({ step: 'ready', name: 'salaries-december.xlsx', lines: 212, errors: 1, warnings: 2 });
  useEffect(() => {
    if (file.step === 'sending') {
      const t = setTimeout(() => setFile(file.done >= 1 ? { step: 'checking', name: file.name, lines: 212, checked: 20 } : { ...file, done: Math.min(1, file.done + 0.25) }), 220);
      return () => clearTimeout(t);
    }
    if (file.step === 'checking') {
      const t = setTimeout(() => setFile(file.checked >= file.lines ? { step: 'ready', name: file.name, lines: 212, errors: 1, warnings: 2 } : { ...file, checked: Math.min(file.lines, file.checked + 48) }), 260);
      return () => clearTimeout(t);
    }
  }, [file]);
  return (
    <div className="grid grid-cols-1 gap-6 md:grid-cols-2">
      <div className="space-y-6">
        <MoneyField label="Amount" value={money} onChange={setMoney} currency={CUR} helper="Largest payment: ETB 50,000" error={money != null && money > 5_000_000 ? 'Above the largest payment of ETB 50,000.' : null} />
        <Combo label="Bank" value={bank} onChange={setBank} placeholder="Type a name" options={['Abay', 'Awash', 'Blue Nile', 'Highland', 'Lake', 'Rift Valley', 'Savanna', 'Sunrise'].map((n, i) => ({ value: String(i), label: `${n} Sample Bank`, note: i % 3 ? 'Instant and batch' : 'Batch only' }))} />
        <CheckRow checked={tick} onChange={setTick} note="The customer gets a message with the reason.">Tell the customer</CheckRow>
      </div>
      <div className="space-y-6">
        <AreaField label="Reason" value={text} onChange={setText} max={200} helper="It is stored as a note and is not part of any export." />
        <FileCheck label="Payment file" accept=".csv,.xlsx,.xml" limit="CSV, XLSX or ISO 20022, up to 50,000 lines" state={file} onFile={(f) => setFile({ step: 'sending', name: f.name, done: 0 })} onRemove={() => setFile({ step: 'none' })} />
      </div>
    </div>
  );
}

const MENU: Record<string, string> = {
  start: 'Example Bank\n1 Balance\n2 Send money\n3 Pay a shop or bill\n4 Buy airtime\n5 Cash out\n9 Language',
  send: 'Send money\nPhone number of the receiver:',
  sure: 'Send ETB 500.00 to S. T******\nFee ETB 3.00\nTotal ETB 503.00\nPIN to confirm, 0 to go back',
};
function Ussd() {
  const [at, setAt] = useState('start');
  return (
    <div className="flex flex-wrap gap-8">
      <UssdScreen text={MENU[at]} limit={160} page="Page 1.0, English" onKey={(k) => setAt(k === '2' ? 'send' : 'start')} />
      <UssdScreen text={MENU.sure} limit={160} page="Page 2.3, English" onKey={() => setAt('start')} />
    </div>
  );
}

export function Parts() {
  const [on, setOn] = useState(0);
  useEffect(() => {
    const t = setInterval(() => setOn((x) => (x + 1) % 4), 2600);
    return () => clearInterval(t);
  }, []);
  const parts: ProofPart[] = PROOF.map((p, i) => ({ ...p, state: on > 2 || i < on * 2 ? 'proven' : 'running' }));
  return (
    <>
      <PageTitle title="Parts" sub="Everything this extension adds to the standard, with sample data." right={<EnvBadge text="Sample data" />} />
      <div className="space-y-12">
        <Part id="proof" title="ProofLine" note="Light means proven. The line fills as the checks finish; the last one sends one light along it."><ProofLine parts={parts} at="14:10" /></Part>
        <Part id="amount" title="Amount" note="Code and small units are one step quieter. The arrow says the direction; red and green are not used for direction.">
          <Card className="flex flex-wrap items-end gap-x-10 gap-y-4 p-5"><Amount minor={4_850_000} currency="ETB" size="hero" /><Amount minor={4_850_000} currency="ETB" size="tile" /><Amount minor={120_000} currency="ETB" direction="in" /><Amount minor={64_500} currency="ETB" direction="out" /><Amount minor={12000} currency="RWF" /><Amount minor={-1500} currency="ETB" /></Card>
        </Part>
        <Part id="exchange" title="Exchange" note="What leaves, what arrives, and what the exchange costs, before anybody approves."><Exchange from={{ minor: 1_000_000, currency: 'ETB' }} to={{ minor: 7_812, currency: 'USD' }} rate="1 USD = ETB 128.01" margin="ETB 98.40" validFor="1 min 42 s" /></Part>
        <Part id="share" title="ShareBar" note="One total in up to four parts, with a shape and words for each.">
          <Card className="p-5"><ShareBar label="Payments by route" parts={[{ n: 0, label: 'Between wallets', value: 214_000 }, { n: 1, label: 'Instant network', value: 121_000 }, { n: 2, label: 'Batch network', value: 38_000 }, { n: 3, label: 'Card processor', value: 45_204 }]} /></Card>
        </Part>
        <Part id="heat" title="CalendarHeat" note="Eight weeks of daily sums: salary days and closed days stand out without a second colour."><Card className="p-5"><CalendarHeat label="Money moved per day" rowLabels={['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun']} days={heat} format={(v) => `${CUR} ${mn(v)}`} /></Card></Part>
        <Part id="funnel" title="Funnel" note="Filled went on, hatched stopped there."><Card className="p-5"><Funnel label="Registration" steps={[{ label: 'Started', value: 12_480 }, { label: 'Phone number proven', value: 11_902 }, { label: 'Identity checked', value: 9_640, note: 'Most stop at the photo of the document' }, { label: 'PIN set', value: 9_512 }, { label: 'First payment', value: 7_318 }]} /></Card></Part>
        <Part id="track" title="StateTrack" note="Past, present and expected states with their times."><Card className="p-5"><StateTrack label="Dispute" steps={[{ key: 'a', label: 'Opened', at: '18 Dec', state: 'done' }, { key: 'b', label: 'With the shop', at: '19 Dec', state: 'done' }, { key: 'c', label: 'Decision', at: 'until 28 Dec', state: 'now' }, { key: 'd', label: 'Money back', state: 'next' }]} /></Card></Part>
        <Part id="quorum" title="Quorum" note="The ring closes with the last person needed."><Card className="max-w-xl p-5"><Quorum need={3} voters={[{ name: 'Hana B.', role: 'Product manager', state: 'asked', at: '11:20' }, { name: 'Meron A.', role: 'Compliance officer', state: 'yes', at: '13:41' }, { name: 'Dawit K.', role: 'Fraud analyst', state: 'yes', at: '13:52' }, { name: 'You', role: 'Finance controller', state: 'waiting' }]} /></Card></Part>
        <Part id="fall" title="Waterfall" note="How one balance became another. The axis says when it does not start at zero."><Card className="p-5"><Waterfall steps={fall} title="Customer money since yesterday" format={(v) => (v >= 1e9 ? `${(v / 1e9).toFixed(2)}bn` : mn(v))} /></Card></Part>
        <Part id="fields" title="Fields" note="Money, long lists, long text, ticks and files, in the shapes of the standard."><Fields /></Part>
        <Part id="ussd" title="UssdScreen" note="The page as a simple phone shows it. Lines with a number can be pressed; the count is what the network allows."><Ussd /></Part>
        <Part id="series" title="Series" note="The standard’s four colours, each with a shape. Where series touch, their order is 1, 3, 2, 4."><div className="flex flex-wrap items-center gap-6">{['Wallet', 'Instant', 'Batch', 'Card'].map((l, i) => <span key={l} className="flex items-center gap-2 text-sm text-mist-200"><SeriesMark n={i} size={12} />{l}<SeriesChip color={SERIES[i]} label={l} /></span>)}<StatusChip state="SETTLED" raw /></div></Part>
        <Part id="next" title="Onward" note="From one record to the next."><div className="grid max-w-xl gap-px bg-ink-750"><Onward to="/operations/movements/1" title="The payment behind this case" note="K7QF-2M9D-81X, waits for the network" /><Onward to="/operations/customers/1" title="The customer" note="Level 2, one open case" /></div></Part>
      </div>
      <Notice kind="info" title="Sample." className="mt-12">All names, numbers and amounts on these pages are invented.</Notice>
    </>
  );
}
