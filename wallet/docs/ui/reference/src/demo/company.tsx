/** The business portal in the sample: the overview of a company and the page on which an approver decides. */
import { useEffect, useRef, useState, type ReactNode } from 'react';
import { useNavigate } from 'react-router';
import { ArrowRight, KeyRound, Plus, Upload, UserRound } from 'lucide-react';
import { Button, Card } from '../ui/primitives';
import { Notice, Select, notify } from '../ui/kit';
import { CardHead, Footnote, Mini, MiniStrip, PageTitle } from '../ui/patterns';
import { Amount, BalanceBar } from '../ui/money';
import { CheckLadder, Deadline, DecisionDock, DockAction, Facts, History, KindTag, Quorum, QueueList, Ref, Workbench, useKeys, type HistoryEntry, type Rung, type Urgency, type Voter } from '../ui/work';
import { MatchTable } from '../ui/evidence';
import { Waterfall } from '../ui/viz';
import { DataTable } from '../ui/table';
import { PhoneSheet, type PhoneState } from '../ui/phone';
import { Actions } from '../app/workspace';
import { CUR, company, id } from './data';

const NAME = 'Sample Trading PLC';
const million = (minor: number) => `${(minor / 1e8).toFixed(2)}m`;

type Item = {
  id: string; kind: string; tag: string; title: string; who: string; minor: number; deadline: string; urgency: Urgency;
  receiver: string; account: string; facts: [ReactNode, ReactNode][]; need: number; voters: Voter[]; checks: Rung[]; notes: HistoryEntry[]; body?: ReactNode;
};

const LINES = [
  { line: 14, person: 'A•••• G••••', account: '•••• 2210', minor: 1_820_000, note: 'The name at the bank is different', bad: false },
  { line: 87, person: 'M•••• H•••••', account: '•••• 7716', minor: 4_950_000, note: 'Twice the amount of November', bad: false },
  { line: 131, person: 'T••••• W••', account: '•••• 0402', minor: 1_460_000, note: 'Paid to another person before', bad: false },
];

const ITEMS: Item[] = [
  {
    id: id('mov', 't2m4'), kind: 'New bank details', tag: 'fraud', title: 'Highland Fuel PLC', who: 'Prepared by Samuel D., 11:42', minor: 18_450_000, deadline: 'Due today', urgency: 'soon',
    receiver: 'Highland Fuel PLC', account: 'Savanna Sample Bank, •••• 4471',
    facts: [['From', 'Main account •••• 1180'], ['For', 'Invoice 2026-1188, diesel, November'], ['Charges', <Amount key="c" minor={1500} currency={CUR} />], ['Arrives', 'Today, within minutes']],
    need: 2, voters: [{ name: 'Samuel D.', role: 'Bookkeeper', state: 'asked', at: '11:42' }, { name: 'Liya M.', role: 'Group B', state: 'yes', at: '12:05' }, { name: 'You', role: 'Group A, up to ETB 500,000', state: 'waiting' }],
    checks: [{ label: 'Name at the bank', state: 'passed', detail: 'Fits' }, { label: 'Bank details', state: 'look', detail: 'Changed 2 days ago' }, { label: 'Same payment before', state: 'passed', detail: 'None in 90 days' }, { label: 'Rules of the company', state: 'passed', detail: 'Two persons, one of group A' }],
    notes: [{ at: '12:05', who: 'team', name: 'Liya M.', title: 'Agreed', detail: 'invoice compared with the delivery note' }, { at: '11:42', who: 'team', name: 'Samuel D.', title: 'Prepared' }],
    body: (
      <>
        <MatchTable caption="Bank details before and now" sources={[{ name: 'Until 20 December', note: 'Paid 14 times' }, { name: 'Now', note: 'Entered by Samuel D.' }]} rows={[{ label: 'Name', values: ['Highland Fuel PLC', 'Highland Fuel PLC'], match: 'equal' }, { label: 'Bank', values: ['Lake Sample Bank', 'Savanna Sample Bank'], match: 'differs' }, { label: 'Account', values: ['•••• 0915', '•••• 4471'], match: 'differs' }]} />
        <Notice kind="warning" title="Call the supplier." className="mt-px">Use a number that was known before, not the one in the letter. Changed bank details are the most frequent fraud against companies.</Notice>
      </>
    ),
  },
  {
    id: id('blk', '8w1c'), kind: 'Salaries', tag: 'approval', title: 'Salaries, December', who: 'File with 212 people, by Liya M.', minor: 318_640_000, deadline: 'Pay day 24 Dec', urgency: 'calm',
    receiver: '212 people', account: 'Salaries, December',
    facts: [['From', 'Main account •••• 1180'], ['Pay day', '24 December 2026, 08:00'], ['Charges', <Amount key="c" minor={318_000} currency={CUR} />], ['Left out', 'No line']],
    need: 2, voters: [{ name: 'Liya M.', role: 'Payroll', state: 'asked', at: '09:12' }, { name: 'Hana B.', role: 'Group A', state: 'yes', at: '10:30' }, { name: 'You', role: 'Group A, up to ETB 5,000,000', state: 'waiting' }],
    checks: [{ label: 'File', state: 'passed', detail: 'Read completely, 212 lines' }, { label: 'Accounts', state: 'passed', detail: 'All exist' }, { label: 'Names and amounts', state: 'look', detail: '3 lines, shown above' }, { label: 'Same file before', state: 'passed', detail: 'None' }],
    notes: [{ at: '10:30', who: 'team', name: 'Hana B.', title: 'Agreed' }, { at: '09:12', who: 'team', name: 'Liya M.', title: 'Handed in', detail: 'started from November' }],
    body: (
      <DataTable
        dense
        caption="Lines of the file to look at"
        rows={LINES}
        rowKey={(r) => String(r.line)}
        empty={{ title: 'No line needs a look' }}
        columns={[
          { key: 'l', head: 'Line', role: 'detail', cell: (r) => <span className="tnum"><span className="md:hidden">Line </span>{r.line}</span>, width: '72px' },
          { key: 'p', head: 'Person', role: 'title', cell: (r) => r.person },
          { key: 'a', head: 'Account', role: 'detail', cell: (r) => <span className="ltr">{r.account}</span> },
          { key: 'm', head: 'Amount', role: 'amount', cell: (r) => <Amount minor={r.minor} currency={CUR} /> },
          { key: 'c', head: 'Look at', role: 'detail', cell: (r) => r.note },
        ]}
      />
    ),
  },
  {
    id: id('sch', '5k0p'), kind: 'Standing order', tag: 'application', title: 'Office rent', who: 'Every month, by Samuel D.', minor: 6_500_000, deadline: 'From 28 Dec', urgency: 'calm',
    receiver: 'Blue Nile Properties', account: 'Abay Sample Bank, •••• 2093',
    facts: [['From', 'Main account •••• 1180'], ['Largest amount', <Amount key="c" minor={6_500_000} currency={CUR} />], ['Rhythm', 'Every month on the 28th, until December 2027'], ['One approval', 'Holds for every later run up to this amount']],
    need: 1, voters: [{ name: 'Samuel D.', role: 'Bookkeeper', state: 'asked', at: 'Yesterday' }, { name: 'You', role: 'Group A', state: 'waiting' }],
    checks: [{ label: 'Name at the bank', state: 'passed', detail: 'Fits' }, { label: 'Supplier', state: 'passed', detail: 'Known since March' }],
    notes: [{ at: 'Yesterday', who: 'team', name: 'Samuel D.', title: 'Prepared' }],
  },
];

/* ---- Overview ------------------------------------------------------------------------------- */

export function Business() {
  const nav = useNavigate();
  const [main, wallet, shops] = company;
  return (
    <>
      <PageTitle
        title={NAME}
        sub="The salaries of 24 December are covered only when the money that customers owe has arrived."
        right={<Actions><Button size="sm" variant="soft">Pay from a file<Upload size={14} /></Button><Button size="sm">New payment<Plus size={14} /></Button></Actions>}
      />
      <section>
        <CardHead title="Waiting for me" sub="Your phone gives the approval, with receiver and amount." right={<Button size="sm" variant="ghost" onClick={() => nav('/business/waiting')}>All three<ArrowRight size={14} /></Button>} />
        <ul className="divide-y divide-ink-750 bg-ink-850">
          {ITEMS.map((x) => (
            <li key={x.id}>
              <button type="button" onClick={() => nav('/business/waiting')} className="flex w-full cursor-pointer flex-wrap items-center gap-x-6 gap-y-2 px-4 py-4 text-start outline-none hover:bg-ink-800 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white sm:px-5">
                <span className="min-w-[180px] flex-1">
                  <span className="flex items-center gap-2 text-xs text-mist-400"><KindTag kind={x.tag}>{x.kind}</KindTag></span>
                  <span className="mt-1.5 block text-base text-mist-100">{x.title}</span>
                  <span className="block text-xs text-mist-400">{x.who}</span>
                </span>
                <span className="w-full sm:w-auto sm:text-end">
                  <Amount minor={x.minor} currency={CUR} className="!text-base" />
                  <span className="mt-0.5 flex items-center gap-3 text-xs text-mist-400 sm:justify-end"><span>{x.voters.filter((v) => v.state === 'yes').length} of {x.need} agreed</span><Deadline text={x.deadline} urgency={x.urgency} /></span>
                </span>
              </button>
            </li>
          ))}
        </ul>
      </section>
      <div className="mt-8 grid grid-cols-1 items-start gap-8 xl:grid-cols-2">
        <section>
          <CardHead title="Money" sub="Two accounts. Shop sales arrive tomorrow at 09:30." />
          <Card className="p-4 sm:p-5">
            <BalanceBar available={main.value + wallet.value} held={shops.value} currency={CUR} />
            <ul className="mt-4 divide-y divide-ink-750 border-t border-ink-750 text-sm">
              {company.map((c) => (
                <li key={c.name} className="flex items-center gap-3 py-2.5">
                  <c.icon size={15} strokeWidth={1.75} aria-hidden className="shrink-0 text-mist-400" />
                  <span className="min-w-0 flex-1 text-mist-200">{c.name}<span className="block text-xs text-mist-500">{c.no}</span></span>
                  <Amount minor={c.value} currency={CUR} />
                </li>
              ))}
            </ul>
          </Card>
        </section>
        <section>
          <CardHead title="Next 14 days" sub="Known payments and expected income, in millions of ETB." />
          <Card className="p-4">
            <Waterfall height={248} title="Next 14 days" format={million} steps={[{ label: 'Now', value: 197.13e6, kind: 'level' }, { label: 'Expected', value: 214e6, kind: 'in' }, { label: 'Salaries', value: 318.64e6, kind: 'out' }, { label: 'Suppliers', value: 41.2e6, kind: 'out' }, { label: '5 Jan', value: 51.29e6, kind: 'level' }]} />
          </Card>
        </section>
      </div>
      <div className="mt-8">
        <MiniStrip>
          <Mini label="Failed payments, 7 days" value={1} tone="bad" onClick={() => nav('/business/payments')} />
          <Mini label="Files being paid" value={0} onClick={() => nav('/business/files')} />
          <Mini label="Invoices overdue" value={4} onClick={() => nav('/business/invoices')} />
          <Mini label="Payments without an invoice" value={2} onClick={() => nav('/business/invoices')} />
          <Mini label="Changes that wait" value={1} onClick={() => nav('/business/rules')} />
        </MiniStrip>
      </div>
      <section className="mt-8">
        <CardHead title="Protection of the company" sub="One sentence and one step for each point. No score." />
        <ul className="divide-y divide-ink-750 bg-ink-850 text-sm">
          {[
            { icon: UserRound, text: 'Samuel D. can enter a supplier and pay it alone up to ETB 50,000.00', step: 'Look at the rules' },
            { icon: KeyRound, text: 'The key of the accounting software is 14 months old', step: 'Renew' },
          ].map((p) => (
            <li key={p.text} className="flex flex-wrap items-center gap-x-4 gap-y-2 px-4 py-3 sm:px-5">
              <p.icon size={16} strokeWidth={1.75} aria-hidden className="shrink-0 text-amber-400" />
              <span className="min-w-[200px] flex-1 text-mist-200">{p.text}</span>
              <Button size="sm" variant="ghost">{p.step}<ArrowRight size={14} /></Button>
            </li>
          ))}
        </ul>
      </section>
      <Footnote>This portal never asks for a PIN, a password or a code. Money leaves only after your phone has shown receiver and amount.</Footnote>
    </>
  );
}

/* ---- Waiting for me ------------------------------------------------------------------------- */

type Reply = 'yes' | 'no' | 'silent';
/** The real question holds two minutes; the sample does not let anybody wait that long. */
const LIFE = 120;

export function Waiting() {
  const [done, setDone] = useState<Record<string, string>>({});
  const [at, setAt] = useState(ITEMS[0].id);
  const [phoneList, setPhoneList] = useState(false);
  const [reply, setReply] = useState<Reply>('yes');
  const [asked, setAsked] = useState<{ state: PhoneState; until: number } | null>(null);
  const timers = useRef<number[]>([]);
  const it = ITEMS.find((x) => x.id === at) ?? ITEMS[0];
  const open = ITEMS.filter((x) => !done[x.id]);
  const after = (ms: number, f: () => void) => timers.current.push(window.setTimeout(f, ms));
  const quiet = () => { timers.current.forEach(clearTimeout); timers.current = []; };
  useEffect(() => quiet, []);
  const to = (state: PhoneState) => setAsked((a) => a && { ...a, state });
  const ask = () => {
    if (done[it.id]) return;
    quiet();
    // For the silent phone the sample starts near the end of the question, so that the end can be seen.
    setAsked({ state: 'open', until: Date.now() + (reply === 'silent' ? 6 : LIFE) * 1000 });
    if (reply === 'yes') { after(2200, () => to('granted')); after(3300, () => to('used')); }
    if (reply === 'no') after(2200, () => to('refused'));
    if (reply === 'silent') after(6000, () => to('expired'));
  };
  const close = () => {
    quiet();
    if (asked?.state === 'used') {
      setDone((d) => ({ ...d, [it.id]: 'Approved' }));
      const next = open.find((x) => x.id !== it.id);
      if (next) setAt(next.id);
    }
    setAsked(null);
  };
  const decline = () => {
    if (done[it.id]) return;
    setDone((d) => ({ ...d, [it.id]: 'Declined' }));
    const next = open.find((x) => x.id !== it.id);
    if (next) setAt(next.id);
    notify('success', 'Declined', 'Nothing was sent. The person who prepared it reads your reason.');
  };
  useKeys({ a: ask, x: decline }, !asked);
  const last = it.voters.filter((v) => v.state === 'yes').length + 1 >= it.need;
  return (
    <>
      <Workbench
        title="Waiting for me"
        showList={phoneList}
        head={
          <>
            <h2 className="text-xl font-normal leading-7 text-mist-100">Waiting for me</h2>
            <p className="mt-0.5 text-xs text-mist-400">{open.length} waiting, urgent first</p>
            <Select compact ariaLabel="What the phone of the sample answers" value={reply} onChange={setReply} items={[{ value: 'yes', label: 'Sample: the phone says yes' }, { value: 'no', label: 'Sample: the phone refuses' }, { value: 'silent', label: 'Sample: nobody answers' }]} className="mt-3 w-full" />
          </>
        }
        list={<QueueList label="Waiting for me" value={at} onChange={(v) => { setAt(v); setPhoneList(false); }} items={ITEMS.map((x) => ({ id: x.id, kind: x.kind, title: x.title, meta: done[x.id] ?? x.who, deadline: done[x.id] ? 'Decided' : x.deadline, urgency: done[x.id] ? 'calm' : x.urgency, done: !!done[x.id], amount: <Amount minor={x.minor} currency={CUR} className="!text-xs" /> }))} />}
        side={
          <div className="space-y-7">
            <Quorum need={it.need} voters={done[it.id] === 'Approved' ? it.voters.map((v) => (v.name === 'You' ? { ...v, state: 'yes', at: '14:10' } : v)) : it.voters} />
            <section>
              <h2 className="mb-3 text-base text-mist-100">History</h2>
              <History entries={it.notes} />
            </section>
          </div>
        }
        dock={
          <DecisionDock question={done[it.id] ?? 'Agree to this payment?'} effect={done[it.id] ? 'The decision is in the history of the payment.' : last ? 'Yours is the last approval. The money leaves after it.' : 'One more person has to agree after you.'}>
            <DockAction label="Comment" variant="ghost" onClick={() => notify('info', 'Comment', 'Everybody who decides on this payment reads it.')} />
            <DockAction label="Decline" k="X" onClick={decline} disabled={!!done[it.id]} />
            <DockAction label="Ask my phone" k="A" variant="primary" onClick={ask} disabled={!!done[it.id]} />
          </DecisionDock>
        }
      >
        <button type="button" onClick={() => setPhoneList(true)} className="mb-4 text-sm text-link lg:hidden">← All items</button>
        <div className="flex flex-wrap items-center gap-3">
          <KindTag kind={it.tag}>{it.kind}</KindTag>
          <Ref short>{it.id}</Ref>
          <Deadline text={done[it.id] ? 'Decided' : it.deadline} urgency={done[it.id] ? 'calm' : it.urgency} className="ms-auto" />
        </div>
        <h2 className="mt-3 text-2xl font-normal leading-8 text-mist-100">{it.title}</h2>
        <p className="mt-1 text-sm text-mist-300">{it.who}</p>
        <Card className="mt-5 grid gap-x-8 gap-y-4 p-4 sm:p-5 md:grid-cols-2">
          <div>
            <div className="text-sm text-mist-300">Would leave the company</div>
            <Amount minor={it.minor} currency={CUR} size="tile" className="mt-1" />
            <div className="mt-3 text-sm text-mist-100">{it.receiver}</div>
            <div className="ltr text-xs text-mist-400">{it.account}</div>
          </div>
          <Facts rows={it.facts} />
        </Card>
        {it.body && <div className="mt-6">{it.body}</div>}
        <section className="mt-6">
          <h2 className="mb-3 text-base text-mist-100">Checks</h2>
          <CheckLadder rungs={it.checks} />
        </section>
      </Workbench>
      <PhoneSheet
        open={!!asked}
        title="Agree to a payment"
        company={NAME}
        state={asked?.state ?? 'open'}
        until={asked?.until ?? 0}
        life={LIFE}
        answer={last ? 'Approved. Everyone needed has agreed, and the payment is on its way.' : 'Approved. One more person has to agree.'}
        facts={<Facts rows={it.facts.slice(0, 2)} />}
        onCancel={() => { quiet(); to('cancelled'); }}
        onAgain={ask}
        onClose={close}
        onNotMe={() => { quiet(); setAsked(null); notify('info', 'Report a fraud', 'The page to report it opens here, with this question attached.'); }}
      >
        <Amount minor={it.minor} currency={CUR} size="tile" />
        <div className="mt-2 text-lg leading-6 text-mist-100">{it.receiver}</div>
        <div className="ltr text-sm text-mist-300">{it.account}</div>
      </PhoneSheet>
    </>
  );
}

/** The sheet alone, in each state that needs an answer or an explanation. */
export function PhoneSamples() {
  const [state, setState] = useState<PhoneState | null>(null);
  const [until, setUntil] = useState(0);
  const show = (s: PhoneState) => { setUntil(Date.now() + 72_000); setState(s); };
  return (
    <>
      <div className="flex flex-wrap gap-2">
        {([['open', 'Waiting'], ['partial', 'One more proof'], ['used', 'Answered'], ['refused', 'Refused'], ['expired', 'No answer']] as [PhoneState, string][]).map(([s, label]) => (
          <Button key={s} size="sm" variant="soft" onClick={() => show(s)}>{label}</Button>
        ))}
      </div>
      <PhoneSheet open={state != null} title="Hand in a payment" company={NAME} state={state ?? 'open'} until={until} life={LIFE} answer="Handed in. Two persons have to agree." onCancel={() => setState('cancelled')} onAgain={() => show('open')} onClose={() => setState(null)} onNotMe={() => setState(null)}>
        <Amount minor={18_450_000} currency={CUR} size="tile" />
        <div className="mt-2 text-lg leading-6 text-mist-100">Highland Fuel PLC</div>
        <div className="ltr text-sm text-mist-300">Savanna Sample Bank, •••• 4471</div>
      </PhoneSheet>
    </>
  );
}
