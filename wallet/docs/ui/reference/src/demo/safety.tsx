/** Sample of the safety console: the state now, a second look, and the damage report of one incident. */
import { useState } from 'react';
import { Outlet } from 'react-router';
import { Activity, ArrowRight, FileCheck2, Gauge, History as HistoryIcon, KeyRound, OctagonX, RotateCcw, ScanSearch, ShieldAlert, ShieldCheck, Siren, Target } from 'lucide-react';
import { LevelScale, SafetyFrame, type SafetyItem } from '../app/safety';
import { Button, Card, StatusChip } from '../ui/primitives';
import { SidePanel, notify } from '../ui/kit';
import { CardHead, Kpi, LiveStamp, PageTitle } from '../ui/patterns';
import { AreaField, Combo } from '../ui/forms';
import { DataTable } from '../ui/table';
import { Diff, Facts, Quorum, StateTrack, type Voter } from '../ui/work';
import { TraceLanes } from '../ui/proof';
import { NeedNote, SignSheet } from '../ui/sign';
import { CapBar } from '../ui/viz';
import { states } from '../ui/states';

const ITEMS: SafetyItem[] = [
  { to: '/safety', label: 'Now', icon: Gauge, end: true },
  { to: '/safety/findings', label: 'Findings', icon: Siren, count: 2 },
  { to: '/safety/look/77', label: 'Second look', icon: ScanSearch, count: 1 },
  { to: '/safety/money', label: 'Money', icon: ShieldCheck },
  { to: '/safety/exits', label: 'Exits', icon: Activity },
  { to: '/safety/policy', label: 'Guard policy', icon: KeyRound },
  { to: '/safety/reports/12', label: 'Damage report', icon: ShieldAlert },
  { to: '/safety/recovery', label: 'Recovery', icon: RotateCcw },
  { to: '/safety/evidence', label: 'Evidence', icon: FileCheck2 },
  { to: '/safety/drills', label: 'Drills', icon: Target },
];

const SCOPES = ['Exit: other banks', 'Exit: abroad', 'Exit: agents’ cash', 'Part: messages', 'Part: files', 'Module: cards', 'Person of staff', 'Customer', 'Account', 'Key', 'Build', 'The whole cell'].map((l) => ({ value: l, label: l }));

export function Safety() {
  const [stop, setStop] = useState(false);
  const [what, setWhat] = useState<string | null>(null);
  const [why, setWhy] = useState('');
  return (
    <SafetyFrame institution="Example Bank, live" person="Signed in with a key: safety officer" items={ITEMS} onStop={() => setStop(true)}>
      <Outlet />
      <SidePanel open={stop} onOpenChange={setStop} title="Stop something" description="It acts within five seconds, everywhere. One person can stop alone; two are needed to start again.">
        <div className="flex flex-col gap-5 p-6">
          <Combo label="What stops" value={what} onChange={setWhat} options={SCOPES} placeholder="Exit, part, person, key, build" />
          <AreaField label="Reason" value={why} onChange={setWhy} max={280} placeholder="What was seen, and where" />
          <Button variant="danger" disabled={!what || why.trim().length < 10} onClick={() => { setStop(false); notify('warning', 'Stopped', `${what}. All four parts concerned have confirmed.`); }}>
            Stop now<OctagonX size={16} />
          </Button>
        </div>
      </SidePanel>
    </SafetyFrame>
  );
}

const EXITS = [
  { name: 'Other banks', minute: [41, 120], hour: [0.62, 1], day: [0.44, 1], refused: '3', open: true },
  { name: 'Abroad', minute: [2, 20], hour: [0.86, 1], day: [0.71, 1], refused: '11', open: true },
  { name: 'Agents’ cash', minute: [212, 600], hour: [0.35, 1], day: [0.38, 1], refused: '0', open: true },
  { name: 'Settlement', minute: [0, 4], hour: [0.1, 1], day: [0.52, 1], refused: '0', open: true },
];
const SOURCES = [
  ['Changes of the databases', '0.3 s'], ['Records of the parts', '0.1 s'], ['Guard', '0.1 s'], ['Use of keys', '0.8 s'],
  ['Refused connections', '1.2 s'], ['Messages that went out', '0.2 s'], ['Statements of the banks', '4 min'], ['Second place', 'signed 14:09'],
];

export function SafetyNow() {
  return (
    <>
      <PageTitle title="Now" sub="What is open, what is stopped, and how fresh the view is." right={<LiveStamp at="14:10:22" />} />
      <LevelScale value="normal" />
      <div className="mt-6 grid grid-cols-2 gap-px bg-ink-750 xl:grid-cols-4">
        <Kpi label="Movements proven today" value="418,193" note="of 418,204; the others are younger than 3 s" />
        <Kpi label="Proof missing" value="0" note="None in the last 6 days" />
        <Kpi label="Open findings" value="2" note="Oldest: 40 min" />
        <Kpi label="Active stops" value="1" note="One customer, by the own phone" />
      </div>
      <section className="mt-8">
        <CardHead title="Exits against their caps" sub="Money that has left the bank. Above 80 percent of a cap the bar changes its colour." />
        <DataTable
          caption="Exits against their caps"
          rows={EXITS}
          rowKey={(e) => e.name}
          empty={{ title: 'No exit is open' }}
          columns={[
            { key: 'n', head: 'Exit', role: 'title', cell: (e) => e.name },
            { key: 'm', head: 'This minute', role: 'wide', from: 480, align: 'end', cell: (e) => <CapBar used={e.minute[0]} cap={e.minute[1]} label={`${e.name}, this minute`} /> },
            { key: 'h', head: 'This hour', role: 'amount', cell: (e) => <CapBar used={e.hour[0]} cap={e.hour[1]} label={`${e.name}, this hour`} /> },
            { key: 'd', head: 'Today', role: 'wide', from: 480, align: 'end', cell: (e) => <CapBar used={e.day[0]} cap={e.day[1]} label={`${e.name}, today`} /> },
            { key: 'r', head: 'Refused today', role: 'detail', align: 'end', cell: (e) => <span className="tnum">{e.refused}</span> },
            { key: 's', head: 'State', role: 'state', cell: () => 'Open' },
          ]}
        />
      </section>
      <section className="mt-8">
        <CardHead title="Sources" sub="Eight independent ways bring the facts here. The figure is the age of the last one." />
        <ul className="grid grid-cols-1 gap-px bg-ink-750 sm:grid-cols-2 xl:grid-cols-4">
          {SOURCES.map(([l, v]) => (
            <li key={l} className="flex items-baseline justify-between gap-4 bg-ink-850 px-4 py-3 text-sm"><span className="text-mist-300">{l}</span><span className="tnum text-mist-100">{v}</span></li>
          ))}
        </ul>
      </section>
    </>
  );
}

export function SafetyLook() {
  const [open, setOpen] = useState(false);
  const [done, setDone] = useState(false);
  const voters: Voter[] = [
    { name: 'Hana B.', role: 'Product manager', state: 'asked', at: '11:20' },
    { name: 'Meron A.', role: 'Compliance officer', state: 'yes', at: '13:41' },
    { name: 'You', role: 'Safety officer', state: done ? 'yes' : 'waiting', at: done ? '14:10' : undefined, note: 'Second look, in this console' },
  ];
  const content = (
    <Diff
      caption="Old and new values, computed by this console"
      rows={[
        { label: 'Fee up to ETB 100', before: 'ETB 2.00', after: 'Free' },
        { label: 'Fee, ETB 100.01 to 1,000', before: 'ETB 5.00', after: 'ETB 3.00' },
        { label: 'Fee above ETB 1,000', note: 'Largest fee ETB 25.00, as before', before: '0.5%', after: '0.4%' },
        { label: 'Free transfers per month', after: '3', note: 'New' },
      ]}
    />
  );
  return (
    <>
      <PageTitle section="Second look" title="Fees, transfers inside" sub={<NeedNote need="wait" />} right={<StatusChip state={done ? 'approved' : 'waiting'} map={states('change')} />} />
      <div className="mb-6 bg-ink-850 px-4 py-4 sm:px-5">
        <StateTrack label="State of the change" steps={[{ key: 'a', label: 'Prepared', at: '11:20', state: 'done' }, { key: 'b', label: 'First signature', at: '13:41', state: 'done' }, { key: 'c', label: 'Second look', at: done ? '14:10' : 'Now', state: done ? 'done' : 'now' }, { key: 'd', label: 'In sight of all', at: done ? 'until 23 Dec, 14:10' : '24 hours', state: done ? 'now' : 'next' }, { key: 'e', label: 'In effect', state: 'next' }]} />
      </div>
      <div className="grid grid-cols-1 items-start gap-6 xl:grid-cols-[minmax(0,1fr)_340px]">
        <div className="min-w-0 space-y-6">
          <section>
            <CardHead title="What changes" sub="This page has fetched the content itself and written the values itself." />
            {content}
          </section>
          <Card className="px-4 pb-3 pt-4">
            <CardHead title="Why this counts as loosening" />
            <Facts rows={[['Fee', 'Lower for a group of customers'], ['Limits, waiting times', 'Not part of this change'], ['Effect, last 30 days', 'ETB 7.9 million less income']]} />
          </Card>
        </div>
        <Card className="p-4"><Quorum need={2} voters={voters} /></Card>
      </div>
      <div className="mt-6"><Button onClick={() => setOpen(true)} disabled={done} className="min-w-[220px]">{done ? 'Signed' : 'Look and sign'}<ArrowRight size={16} /></Button></div>
      <SignSheet open={open} onOpenChange={setOpen} title="Sign this change" says="The second of two signatures." digest="K4TN80VBQ2RC5W1D" effect="After your signature the change stays in sight of all who may sign for 24 hours. Any one of them can end it. Then it acts by itself." onObject={() => { setOpen(false); notify('info', 'Objected', 'The change has ended. The person who asked for it sees your reason.'); }} onSign={() => new Promise((ok) => setTimeout(() => { setDone(true); ok({ ok: true, at: '14:10:22' }); }, 900))}>
        {content}
      </SignSheet>
    </>
  );
}

const clock = (t: number) => `${String(Math.floor(t / 60)).padStart(2, '0')}:${String(t % 60).padStart(2, '0')}`;

export function SafetyReport() {
  return (
    <>
      <PageTitle section="Damage report" title="Part “messages”, 21 December" sub="A foreign program ran in one of four instances for 11 minutes. No money was moved." right={<Button size="sm" variant="soft" onClick={() => notify('info', 'The report is being made', 'It is signed and can be checked without this console.')}>Report as a file<HistoryIcon size={14} /></Button>} />
      <TraceLanes
        label="What happened, by part"
        from={800} to={880} trusted={821} ticks={[800, 820, 840, 860, 880]} clock={clock}
        lanes={[
          { key: 'm3', label: 'messages, instance 3', note: 'Machine 7', spans: [{ from: 822, to: 833, kind: 'taken', label: 'Unknown build' }, { from: 833, to: 849, kind: 'stopped', label: 'Stopped' }, { from: 849, to: 880, kind: 'clean', label: 'New instance' }], marks: [{ at: 822, kind: 'finding', label: 'Unknown build started' }, { at: 833, kind: 'system', label: 'Cut off by the watch' }] },
          { key: 'pe', label: 'people', note: 'Refused 214 requests', marks: [{ at: 826, kind: 'finding', label: '214 requests without a pass of a person' }] },
          { key: 'gu', label: 'guard', note: 'No permit asked', marks: [] },
          { key: 'wa', label: 'Persons', marks: [{ at: 838, kind: 'staff', label: 'Finding confirmed' }, { at: 849, kind: 'staff', label: 'Two people started a new instance' }] },
        ]}
      />
      <div className="mt-6 grid grid-cols-1 gap-6 xl:grid-cols-2">
        <Card className="px-4 pb-3 pt-4">
          <CardHead title="Movements from 13:41 to 14:09" sub="Each one was checked again with its own proof." />
          <Facts rows={[['Proven', <span className="tnum" key="p">11,902</span>], ['Proof missing', '0'], ['Does not fit', '0'], ['Stopped before they were sent', '0']]} />
        </Card>
        <Card className="px-4 pb-3 pt-4">
          <CardHead title="Data that could have been read" sub="Counted from the records of the part that holds the data." />
          <Facts rows={[['Texts of messages', '1,204 persons, last 11 minutes'], ['Telephone numbers', 'None: the part never sees them in clear'], ['Names, documents', 'None'], ['PIN, keys', 'None']]} />
        </Card>
      </div>
      <Card className="mt-6 px-4 py-4 sm:px-5">
        <CardHead title="Way back" sub="Everything up to 13:41 can be believed without a further check." />
        <StateTrack label="Recovery" steps={[{ key: '1', label: 'Stopped', at: '13:53', state: 'done' }, { key: '2', label: 'Measured', at: '14:02', state: 'done' }, { key: '3', label: 'New instance', at: '14:09', state: 'done' }, { key: '4', label: 'Persons told', at: 'until 24 Dec', state: 'now' }, { key: '5', label: 'Closed', state: 'next' }]} />
      </Card>
    </>
  );
}
