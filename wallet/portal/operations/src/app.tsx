// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** The program: sign-in with the security key, lock after idle life, navigation, find box, pages. */
import { CommandPalette } from '@wallet/portal-kit/frame/CommandPalette';
import { PortalFrame } from '@wallet/portal-kit/frame/PortalFrame';
import { helpOf, PageHelp } from '@wallet/portal-kit/pages/Help';
import { Button } from '@wallet/portal-kit/ui/primitives';
import { Search } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { useLocation, useNavigate } from 'react-router';
import { supportNotice } from './action';
import { browserTransport } from './client';
import { useCounts } from './counts';
import { views } from './customer';
import { DESCRIPTIONS, opens, pagesOf } from './engine';
import { addressOf, addressOfPage, may, navigation, open, PORTAL_PAGES } from './guard';
import { places } from './lists';
import { looksPersonal } from './parts';
import { SECURITY_UNTIL } from './release';
import { addressOfSaved, useSaved } from './saved';
import { PageSwitch, Refused, SignInPage } from './screens';
import { IDLE_LIFE, RENEW_EVERY, renew, type Signed, same, securityKey, signIn } from './session';
import { useVersion } from './version';
import { Resume } from './view';

const resume = new Resume();
let lastPerson = '';

function useSession() {
  const [signed, setSigned] = useState<Signed | null>(null);
  const [notice, setNotice] = useState('');
  const [online, setOnline] = useState(true);
  useEffect(() => {
    const at = () => setOnline(navigator.onLine);
    addEventListener('online', at);
    addEventListener('offline', at);
    return () => {
      removeEventListener('online', at);
      removeEventListener('offline', at);
    };
  }, []);
  const active = useRef(Date.now());
  const busy = useRef(false);
  const end = (why: string) => {
    if (signed) resume.leave(signed.person, `${location.pathname}${location.search}`);
    signed?.client.forget();
    places.clear();
    // The page is emptied: no customer view outlives the session.
    views.close();
    setSigned(null);
    setNotice(why);
  };
  // Set up once for a session: a drawing of the page must not put the clock back.
  // biome-ignore lint/correctness/useExhaustiveDependencies: `end` reads only what `signed` holds
  useEffect(() => {
    if (!signed) return;
    const used = () => {
      active.current = Date.now();
    };
    const events = ['pointerdown', 'keydown'] as const;
    for (const event of events) addEventListener(event, used);
    const tick = setInterval(async () => {
      // The clock decides, so that a sleeping computer does not keep a session.
      if (Date.now() - active.current >= IDLE_LIFE) return end('The page is locked. Use your key again.');
      if (busy.current) return;
      busy.current = true;
      const found = await renew(signed);
      busy.current = false;
      if (found === 'ended') return end('The session has ended.');
      setOnline(found !== 'unknown');
      if (found !== 'unknown' && !same(found, signed.rights)) {
        setNotice('Your rights have changed.');
        setSigned({ ...signed, rights: found });
      }
    }, RENEW_EVERY);
    return () => {
      clearInterval(tick);
      for (const event of events) removeEventListener(event, used);
    };
  }, [signed]);
  const enter = async (): Promise<string | null> => {
    const found = await signIn(browserTransport, securityKey);
    if ('fault' in found) {
      setNotice(found.fault);
      return null;
    }
    active.current = Date.now();
    setNotice('');
    setSigned(found);
    const back = lastPerson === found.person ? resume.back(found.person) : null;
    lastPerson = found.person;
    return back;
  };
  return { signed, notice, online, enter };
}

export function App() {
  const { signed, notice, online, enter } = useSession();
  const version = useVersion();
  const ending = supportNotice(SECURITY_UNTIL, Date.now());
  if (signed) signed.client.frozen = version === 'refuses';
  const count = useCounts(signed, signed ? navigation(signed.rights).map((e) => e.label) : []);
  const saved = useSaved(signed);
  const [finding, setFinding] = useState(false);
  const { pathname, search } = useLocation();
  const go = useNavigate();
  if (!signed) {
    const signInNow = async () => {
      const back = await enter();
      if (back) go(back);
      else if (pathname === '/sign-in') go('/');
    };
    return <SignInPage notice={notice} onSignIn={signInNow} />;
  }
  const { rights } = signed;
  const entries = navigation(rights);
  const address = addressOfPage;
  // Every page that opens without a choice is found here, also one in no group (PRT-062, OPS-110).
  const commands = PORTAL_PAGES.filter((p) => p.who !== 'nobody' && p.addresses.some((a) => !a.includes(':')))
    .filter((p) => may(p, rights))
    .map((p) => ({
      key: p.id,
      group: 'go' as const,
      right: true,
      label: p.title,
      icon: Search,
      run: () => go(address(p.id)),
    }));
  const filters = saved.filters.flatMap((f) => {
    const to = addressOfSaved(f, rights);
    if (!to) return [];
    const note = PORTAL_PAGES.find((p) => p.id === f.page)?.title ?? '';
    const label = `Filter ${f.name}`;
    return [
      {
        key: `filter-${f.filterId}`,
        group: 'open' as const,
        right: true,
        label,
        note,
        icon: Search,
        run: () => go(to),
      },
    ];
  });
  const opening = open(pathname === '/sign-in' ? '/' : pathname, rights);
  const page = opening.kind === 'page' ? opening.match : null;
  const here = entries.find((e) => [e.page, ...e.tabs.map(([id]) => id)].includes(page?.card.id ?? ''));
  const find = (text: string) => {
    const to = addressOf(text.trim(), rights);
    // A value of a person never goes into an address: it is typed again in the search.
    if (to) go(to);
    else if (looksPersonal(text)) go('/customers');
  };
  // The wall is a screen for a room: nothing stands around it (PRT-073).
  if (page?.card.id === 'OP-09') {
    return (
      <main>
        <PageSwitch signed={signed} page={page} query={search} online={online} />
      </main>
    );
  }
  return (
    <PortalFrame
      name="Operations"
      label="Sections"
      entries={entries.map((e) => ({ group: e.group, label: e.label, to: address(e.page), count: count(e.label) }))}
      tabs={(here?.tabs ?? []).map(([id, label]) => ({ to: address(id), label }))}
      right={
        <Button variant="ghost" onClick={() => setFinding(true)}>
          <Search size={16} aria-hidden="true" /> Find
        </Button>
      }
    >
      <CommandPalette
        open={finding}
        onOpenChange={setFinding}
        onFind={find}
        onRecord={(id) =>
          pagesOf(id, rights).map((p) => ({
            key: p.page,
            group: 'open' as const,
            right: true,
            label: p.title,
            icon: Search,
            run: () => go(p.address),
          }))
        }
        commands={[...filters, ...commands]}
      />
      {notice && <p role="status">{notice}</p>}
      {ending && <p role="status">{ending}</p>}
      {version !== 'current' && (
        <div role="alert">
          <p>
            A new version of the portal is there.{' '}
            {version === 'refuses' ? 'This one changes nothing any more.' : 'Load it when your form is sent.'}
          </p>
          <Button variant="soft" onClick={() => location.reload()}>
            Load the new version
          </Button>
        </div>
      )}
      {page ? (
        <PageSwitch
          key={`${signed.sessionId}${pathname}`}
          signed={signed}
          page={page}
          query={search}
          online={online}
          {...(rights.has('wallet.ops.daily') ? { save: saved.save } : {})}
        />
      ) : (
        <Refused key={pathname} signed={signed} opening={opening} />
      )}
      {page && (
        <PageHelp
          key={page.card.id}
          help={helpOf(
            page.card.title,
            DESCRIPTIONS.find((d) => d.id === page.card.id),
            (op) => opens(op, rights),
          )}
        />
      )}
    </PortalFrame>
  );
}
