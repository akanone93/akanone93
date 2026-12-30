// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** The program: sign-in, company, session in one tab and across tabs, navigation and pages. */
import { places } from '@wallet/portal-kit/engine/lists';
import { sentence } from '@wallet/portal-kit/engine/parts';
import { CommandPalette } from '@wallet/portal-kit/frame/CommandPalette';
import { PortalFrame } from '@wallet/portal-kit/frame/PortalFrame';
import { helpOf, PageHelp } from '@wallet/portal-kit/pages/Help';
import { Plain } from '@wallet/portal-kit/text';
import { Button, Card, Empty } from '@wallet/portal-kit/ui/primitives';
import { Search } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { useLocation, useNavigate } from 'react-router';
import { Choose, SignInPage } from './choose';
import { Page } from './page';
import { DESCRIPTIONS } from './pages/all';
import { PAGES } from './pages.gen';
import { choose, type Person, RENEW_EVERY, renew, type Signed, securityKey, signIn, timeOf } from './session';
import { engine, guard } from './tables';
import { browserChannel, heard } from './tabs';
import { RIGHT_WORDS } from './words.gen';

const channel = browserChannel();
const transport = (path: string, init: { headers: Record<string, string>; body: string }) =>
  fetch(path, {
    method: 'POST',
    ...init,
    cache: 'no-store',
    credentials: 'omit',
    referrerPolicy: 'no-referrer',
    signal: AbortSignal.timeout(10_000),
  });

type State = { person: Person | null; signed: Signed | null; notice: string; other: string | null };
const OUT: State = { person: null, signed: null, notice: '', other: null };

type Watch = {
  end: (next: Partial<State>) => void;
  setLeft: (left: number | null) => void;
  setOnline: (online: boolean) => void;
};

/** Idle end, renewal and the word of other tabs, for as long as one session lasts. */
function useWatch(signed: Signed | null, live: { current: Signed | null }, { end, setLeft, setOnline }: Watch) {
  const used = useRef(Date.now());
  // biome-ignore lint/correctness/useExhaustiveDependencies: `end` reads only refs and this session
  useEffect(() => {
    if (!signed) return;
    used.current = Date.now();
    const use = () => {
      used.current = Date.now();
    };
    const events = ['pointerdown', 'keydown'] as const;
    for (const event of events) addEventListener(event, use);
    const stopListening = channel.listen((message) => {
      const found = heard(message, signed.organisation.id);
      if (found?.kind === 'ended') end({ notice: 'The session has ended.' });
      if (found?.kind === 'other') end({ other: found.name });
    });
    const tick = setInterval(async () => {
      const time = timeOf(used.current, Date.now());
      setLeft(time.left);
      if (time.ended) return end({ notice: 'The session has ended for lack of use.' });
    }, 1_000);
    const renewing = setInterval(async () => {
      const found = await renew(signed);
      if (live.current !== signed) return;
      if (found === 'ended') return end({ notice: 'The session has ended.' });
      setOnline(found !== 'unknown');
    }, RENEW_EVERY);
    return () => {
      clearInterval(tick);
      clearInterval(renewing);
      stopListening();
      for (const event of events) removeEventListener(event, use);
    };
  }, [signed]);
}

function useSession() {
  const [state, setState] = useState<State>(OUT);
  const [left, setLeft] = useState<number | null>(null);
  const [online, setOnline] = useState(true);
  const live = useRef<Signed | null>(null);
  live.current = state.signed;
  const { signed, person } = state;
  /** Nothing of the session stays on the page or in memory (PRT-512, PRT-514). */
  const end = (next: Partial<State>) => {
    (live.current ?? person)?.client.forget();
    live.current = null;
    places.clear();
    setLeft(null);
    setState({ ...OUT, ...next });
  };
  useWatch(signed, live, { end, setLeft, setOnline });
  const enter = async () => {
    const found = await signIn(transport, securityKey);
    if ('fault' in found) setState({ ...OUT, notice: found.fault });
    else setState({ ...OUT, person: found });
  };
  const act = async (role: string, actingFor: string) => {
    if (!person) return;
    const found = await choose(person, role, actingFor);
    if ('fault' in found) return setState({ ...OUT, person, notice: found.fault });
    channel.say({ organisation: found.organisation.id, name: found.organisation.name });
    setState({ ...OUT, person, signed: found });
  };
  const change = () => setState({ ...OUT, person });
  const current = (of: Signed) => () => live.current === of;
  return { ...state, left, online, enter, act, change, current };
}

/** Every page that opens without a choice is found here, so that the keyboard reaches it (PRT-062). */
function useCommands(rights: ReadonlySet<string>) {
  const go = useNavigate();
  return PAGES.filter((p) => p.who !== 'nobody' && p.addresses.some((a) => !a.includes(':')))
    .filter((p) => guard.open(guard.addressOfPage(p.id), rights).kind === 'page')
    .map((p) => ({
      key: p.id,
      group: 'go' as const,
      right: true,
      label: p.title,
      icon: Search,
      run: () => go(guard.addressOfPage(p.id)),
    }));
}

function Tools({ stop, find, change }: { stop: boolean; find: () => void; change: () => void }) {
  const go = useNavigate();
  return (
    <>
      {stop && (
        <Button variant="primary" onClick={() => go('/protection')}>
          Stop
        </Button>
      )}
      <Button variant="ghost" onClick={find}>
        <Search size={16} aria-hidden="true" /> Find
      </Button>
      <Button variant="ghost" onClick={change}>
        Change company
      </Button>
    </>
  );
}

function Refused({ need }: { need: readonly string[] | null }) {
  const right = need?.map((name) => RIGHT_WORDS[name] ?? name);
  const title = right
    ? sentence({ state: 'missing', right }, '', 'An administrator of the company gives it.')
    : 'This address leads to no page.';
  return (
    <Card>
      <Empty title={title} />
    </Card>
  );
}

function Shell({ signed, session }: { signed: Signed; session: ReturnType<typeof useSession> }) {
  const [finding, setFinding] = useState(false);
  const { pathname, search } = useLocation();
  const go = useNavigate();
  const { rights, name } = signed.organisation;
  const entries = guard.navigation(rights);
  const opening = guard.open(pathname === '/sign-in' || pathname === '/choose' ? '/' : pathname, rights);
  const page = opening.kind === 'page' ? opening.match : null;
  const here = entries.find((e) => [e.page, ...e.tabs.map(([id]) => id)].includes(page?.card.id ?? ''));
  const commands = useCommands(rights);
  return (
    <PortalFrame
      name={name}
      label="Sections"
      entries={entries.map((e) => ({ group: e.group, label: e.label, to: guard.addressOfPage(e.page), count: null }))}
      tabs={(here?.tabs ?? []).map(([id, label]) => ({ to: guard.addressOfPage(id), label }))}
      right={<Tools stop={rights.has('company.manage')} find={() => setFinding(true)} change={session.change} />}
    >
      <CommandPalette
        open={finding}
        onOpenChange={setFinding}
        onFind={(text) => {
          const to = guard.addressOf(text.trim(), rights);
          if (to) go(to);
        }}
        onRecord={(id) =>
          engine.pagesOf(id, rights).map((p) => ({
            key: p.page,
            group: 'open' as const,
            right: true,
            label: p.title,
            icon: Search,
            run: () => go(p.address),
          }))
        }
        commands={commands}
      />
      <title>{`${page?.card.title ?? 'Not open'} · Business`}</title>
      {session.left !== null && (
        <p role="alert">{`The session ends in ${Math.floor(session.left / 60)}:${String(session.left % 60).padStart(2, '0')}.`}</p>
      )}
      {page ? (
        <Page
          key={`${signed.sessionId}${pathname}`}
          signed={signed}
          page={page}
          query={search}
          online={session.online}
          current={session.current(signed)}
          onNotMe={() => go('/help/fraud')}
        />
      ) : (
        <Refused need={opening.kind === 'refused' ? opening.need : null} />
      )}
      {page && (
        <PageHelp
          key={page.card.id}
          help={helpOf(
            page.card.title,
            DESCRIPTIONS.find((d) => d.id === page.card.id),
            (op) => engine.opens(op, rights),
          )}
        />
      )}
    </PortalFrame>
  );
}

export function App() {
  const session = useSession();
  const { person, signed, notice, other } = session;
  if (other !== null) {
    return (
      <main>
        <p role="alert">
          This browser now acts for <Plain text={other} />
        </p>
      </main>
    );
  }
  if (signed) return <Shell signed={signed} session={session} />;
  if (person) return <Choose person={person} notice={notice} onChoose={session.act} />;
  return <SignInPage notice={notice} onSignIn={session.enter} />;
}
