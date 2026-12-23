import { useEffect, useMemo, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { MemoryRouter, Navigate, NavLink, Outlet, Route, Routes, useLocation, useNavigate } from 'react-router';
import { Activity, ArrowLeftRight, Bell, Blocks, Briefcase, Building2, ChartSpline, ClipboardCheck, Clock, FileClock, FileSpreadsheet, FileText, Gauge, HandCoins, Home, Layers, LifeBuoy, ListChecks, Mail, MonitorUp, OctagonX, PencilLine, Plug, ReceiptText, Scale, Settings2, ShieldAlert, ShieldCheck, Store, Truck, UserRound, Users, Vault, Wallet } from 'lucide-react';
import '@fontsource/ibm-plex-sans/latin-300.css';
import '@fontsource/ibm-plex-sans/latin-400.css';
import '@fontsource/ibm-plex-sans/latin-600.css';
import '@fontsource/ibm-plex-mono/latin-400.css';
import '../ui/index.css';
import '../ui/extensions.css';
import { EnvBadge, cx } from '../ui/primitives';
import { Tip, Toaster, TooltipProvider, notify } from '../ui/kit';
import { CommandPalette, FindButton, ScrollTop, WorkspaceLayout, WorkspaceSwitch, type Command, type NavGroup } from '../app/workspace';
import { Movements } from './list';
import { Safety, SafetyLook, SafetyNow, SafetyReport } from './safety';
import { Business, Waiting } from './company';
import { Change, Customer, Ledger, Movement, Parts, System, Today, Wall, Work } from './pages';

const SPACES = [
  { key: 'operations', name: 'Operations', line: 'Customers, payments, cases, limits and fees, the state of the system', icon: Gauge, to: '/operations' },
  { key: 'studio', name: 'Studio', line: 'Pages, texts and releases of the app. Own address, own rights', icon: Blocks, to: '#studio', outside: true },
];

function Mark() {
  return (
    <svg width="24" height="24" viewBox="0 0 32 32" aria-hidden>
      <rect width="32" height="32" fill="#0f62fe" />
      <path d="M5 21.5h22" stroke="#fff" strokeWidth="2.6" strokeLinecap="round" />
      <circle cx="10.5" cy="14" r="3.6" fill="none" stroke="#fff" strokeWidth="2.6" />
      <circle cx="21.5" cy="14" r="4.6" fill="#fff" />
    </svg>
  );
}

/** What a head of operations sees. The complete navigation stands in operations-portal.md §3. */
const OPS: NavGroup[] = [
  { items: [{ to: '/operations', end: true, label: 'Today', icon: Home }, { to: '/operations/work', label: 'Work', icon: ListChecks, count: 7, urgent: true }, { to: '/operations/changes/208', label: 'Changes', icon: ClipboardCheck, count: 3 }, { to: '/operations/shift', label: 'Shift', icon: Clock }] },
  { label: 'People', items: [{ to: '/operations/customers/1', label: 'Customers', icon: Users }, { to: '/operations/agents', label: 'Agents', icon: HandCoins }, { to: '/operations/merchants', label: 'Merchants', icon: Store }, { to: '/operations/companies', label: 'Companies', icon: Building2 }] },
  { label: 'Money', items: [{ to: '/operations/movements', label: 'Movements', icon: ArrowLeftRight }, { to: '/operations/ledger', label: 'Ledger', icon: Scale }, { to: '/operations/settlement', label: 'Settlement', icon: Layers, count: 2 }, { to: '/operations/safeguarding', label: 'Safeguarding', icon: Vault }, { to: '/operations/adjustments', label: 'Adjustments', icon: PencilLine }] },
  { label: 'Control', items: [{ to: '/operations/risk', label: 'Risk', icon: ShieldAlert, count: 9 }, { to: '/operations/reports', label: 'Reports', icon: FileText }, { to: '/operations/audit', label: 'Audit log', icon: FileClock }] },
  { label: 'System', items: [{ to: '/operations/system', label: 'State', icon: Activity }, { to: '/operations/connectors', label: 'Connectors', icon: Plug }] },
  { label: 'This sample', items: [{ to: '/parts', label: 'Parts', icon: Blocks }, { to: '/business', label: 'Business portal', icon: Briefcase }, { to: '/safety', label: 'Safety console', icon: ShieldCheck }] },
];
/** What an administrator sees who also approves. The complete navigation stands in business-portal.md §3. */
const BIZ: NavGroup[] = [
  { items: [{ to: '/business', end: true, label: 'Overview', icon: Home }, { to: '/business/waiting', label: 'Waiting for me', icon: ClipboardCheck, count: 3, urgent: true }] },
  { label: 'Payments', items: [{ to: '/business/payments', label: 'Payments', icon: ArrowLeftRight }, { to: '/business/files', label: 'Files', icon: FileSpreadsheet }, { to: '/business/suppliers', label: 'Suppliers', icon: Truck }] },
  { label: 'Income', items: [{ to: '/business/invoices', label: 'Invoices', icon: ReceiptText }, { to: '/business/collections', label: 'Collections', icon: HandCoins }] },
  { label: 'Money', items: [{ to: '/business/accounts', label: 'Accounts', icon: Wallet }, { to: '/business/position', label: 'Cash position', icon: ChartSpline }, { to: '/business/statements', label: 'Statements', icon: FileText }] },
  { label: 'Shops', items: [{ to: '/business/sales', label: 'Sales', icon: Store }, { to: '/business/settlement', label: 'Settlement', icon: Layers }] },
  { label: 'Company', items: [{ to: '/business/team', label: 'Team', icon: Users }, { to: '/business/rules', label: 'Approval rules', icon: Scale }, { to: '/business/record', label: 'Record of actions', icon: FileClock }, { to: '/business/protection', label: 'Protection', icon: ShieldCheck }] },
  { items: [{ to: '/business/messages', label: 'Messages', icon: Mail, count: 1 }, { to: '/business/help', label: 'Help', icon: LifeBuoy }] },
  { label: 'This sample', items: [{ to: '/operations', label: 'Operations', icon: Gauge }] },
];

/** The names of the sample's views in the address: #queue opens the queue. */
const VIEWS: Record<string, string> = {
  today: '/operations', list: '/operations/movements', queue: '/operations/work', change: '/operations/changes/208', customer: '/operations/customers/1', movement: '/operations/movements/1',
  ledger: '/operations/ledger', system: '/operations/system', wall: '/operations/wall', business: '/business', waiting: '/business/waiting', safety: '/safety', look: '/safety/look/77', report: '/safety/reports/12', parts: '/parts', studio: '/studio',
};
const fromHash = () => VIEWS[location.hash.slice(1)] ?? '/operations';

/** Keeps the address and the open view equal, in both directions. */
function HashSync() {
  const { pathname } = useLocation();
  const nav = useNavigate();
  useEffect(() => {
    const name = Object.keys(VIEWS).find((k) => VIEWS[k] === pathname);
    if (name && location.hash !== `#${name}`) location.hash = name;
  }, [pathname]);
  useEffect(() => {
    const f = () => nav(fromHash());
    window.addEventListener('hashchange', f);
    return () => window.removeEventListener('hashchange', f);
  }, [nav]);
  return null;
}

function Frame() {
  const { pathname } = useLocation();
  const nav = useNavigate();
  const biz = pathname.startsWith('/business');
  const work = pathname === '/operations/work' || pathname === '/business/waiting';
  const [fold, setFold] = useState<boolean | null>(null);
  const [find, setFind] = useState(false);
  const commands = useMemo<Command[]>(
    () => [
      ...[...OPS, ...BIZ].flatMap((g) => g.items).filter((x, i, a) => a.findIndex((y) => y.to === x.to) === i).map((i) => ({ key: i.to, group: 'Go to' as const, label: i.label, icon: i.icon, run: () => nav(i.to) })),
      { key: 'wall', group: 'Go to', label: 'Wall', note: 'For the large screen in the operations room', icon: MonitorUp, run: () => nav('/operations/wall') },
      { key: 'proof', group: 'Do', label: 'Prove the ledger now', note: 'Needs the right of a finance controller', icon: Scale, run: () => notify('info', 'The proof has started', 'The line on “Today” shows the result.') },
      { key: 'block', group: 'Do', label: 'Block a customer’s access', words: 'stop freeze', icon: ShieldAlert, run: () => nav('/operations/customers/1') },
      { key: 'limit', group: 'Do', label: 'Give a temporary limit', icon: Settings2, run: () => nav('/operations/customers/1') },
    ],
    [nav],
  );
  return (
    <TooltipProvider delay={400}>
      <Toaster>
        <ScrollTop />
        <HashSync />
        <header className="sticky top-0 z-40 h-12 border-b border-ink-750 bg-ink-900/95 backdrop-blur-md">
          <div className="grid h-full grid-cols-[minmax(max-content,1fr)_auto_minmax(max-content,1fr)] items-stretch">
            <div className="flex items-stretch">
              <NavLink to={biz ? '/business' : '/operations'} aria-label="Example Bank, home" className="flex items-center gap-2.5 border-e border-ink-750 px-4 hover:bg-ink-800">
                <Mark />
                <span className="hidden text-[15px] font-semibold text-mist-100 xl:inline">Example Bank</span>
              </NavLink>
              {biz ? (
                <Tip content="Act for another company"><button type="button" aria-label="Sample Trading PLC, act for another company" onClick={() => notify('info', 'Act for another company', 'The choice opens a new session, and other tabs stop.')} className="flex cursor-pointer items-center gap-2.5 px-4 text-sm text-mist-100 outline-none hover:bg-ink-800 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white"><Building2 size={16} strokeWidth={1.75} aria-hidden /><span className="hidden sm:inline">Sample Trading PLC</span></button></Tip>
              ) : (
                <WorkspaceSwitch items={SPACES} current="operations" />
              )}
            </div>
            <div className="flex items-center px-2"><FindButton onOpen={() => setFind(true)} /></div>
            <div className="flex items-center justify-end gap-1 pe-1">
              <span className="hidden lg:inline-flex"><EnvBadge text="Sample data" title="Every name, number and amount is invented." /></span>
              {biz && <button type="button" onClick={() => nav('/business/protection')} className="flex h-12 cursor-pointer items-center gap-2 px-3 text-sm text-mist-200 outline-none hover:bg-ink-800 hover:text-white focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white"><OctagonX size={16} strokeWidth={1.75} aria-hidden /><span className="max-sm:sr-only">Stop</span></button>}
              <Tip content="Messages to you"><button type="button" aria-label="Messages" className="flex size-12 cursor-pointer items-center justify-center text-mist-300 hover:bg-ink-800 hover:text-white"><Bell size={17} strokeWidth={1.75} /></button></Tip>
              <Tip content={biz ? 'Your profile and sign-ins' : 'Signed in as head of operations'}><button type="button" aria-label="Account" className="flex size-12 cursor-pointer items-center justify-center text-mist-300 hover:bg-ink-800 hover:text-white"><UserRound size={17} strokeWidth={1.75} /></button></Tip>
            </div>
          </div>
        </header>
        <WorkspaceLayout groups={biz ? BIZ : OPS} label={biz ? 'Company' : 'Operations'} folded={fold ?? work} onFold={setFold} flush={work || pathname.startsWith('/operations/customers')} foot={biz ? undefined : <>Your shift: until 18:00<br />Two colleagues are working</>}>
          <Outlet />
        </WorkspaceLayout>
        <CommandPalette open={find} onOpenChange={setFind} commands={commands} onFind={(_, k) => nav(k.startsWith('Customer') || k === 'Phone number' ? '/operations/customers/1' : k.startsWith('Movement') ? '/operations/movements/1' : '/operations/work')} />
      </Toaster>
    </TooltipProvider>
  );
}

/** The console has its own frame. In the sample it shares the page with the portals; in a cell it never does. */
function Console() {
  return (
    <TooltipProvider delay={400}>
      <Toaster>
        <ScrollTop />
        <HashSync />
        <Safety />
      </Toaster>
    </TooltipProvider>
  );
}

function Later({ title }: { title: string }) {
  return (
    <div className={cx('mx-auto max-w-lg py-24 text-center')}>
      <h1 className="text-2xl font-normal text-mist-100">{title}</h1>
      <p className="mt-2 text-sm text-mist-400">This page is described in the page specification. The sample shows Today, Work, Changes, Customers, Movements, Ledger, State, Parts, two pages of the business portal and the safety console.</p>
    </div>
  );
}

createRoot(document.getElementById('root')!).render(
  <MemoryRouter initialEntries={[fromHash()]}>
    <Routes>
      <Route element={<Frame />}>
        <Route path="/operations" element={<Today />} />
        <Route path="/operations/work" element={<Work />} />
        <Route path="/operations/movements" element={<Movements />} />
        <Route path="/operations/movements/:id" element={<Movement />} />
        <Route path="/operations/customers/:id" element={<Customer />} />
        <Route path="/operations/changes/:id" element={<Change />} />
        <Route path="/operations/ledger" element={<Ledger />} />
        <Route path="/operations/system" element={<System />} />
        <Route path="/operations/wall" element={<Wall />} />
        <Route path="/business" element={<Business />} />
        <Route path="/business/waiting" element={<Waiting />} />
        <Route path="/parts" element={<Parts />} />
        <Route path="/studio" element={<Later title="Studio is another system" />} />
        <Route path="*" element={<Later title="Not part of the sample" />} />
      </Route>
      <Route element={<Console />}>
        <Route path="/safety" element={<SafetyNow />} />
        <Route path="/safety/look/:id" element={<SafetyLook />} />
        <Route path="/safety/reports/:id" element={<SafetyReport />} />
        <Route path="/safety/*" element={<Later title="Not part of the sample" />} />
      </Route>
      <Route path="/" element={<Navigate to="/operations" replace />} />
    </Routes>
  </MemoryRouter>,
);
