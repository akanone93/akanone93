// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** Sign-in, refusal and the described pages. */
import { Wall } from '@wallet/portal-kit/pages/Wall';
import { PageTitle } from '@wallet/portal-kit/ui/patterns';
import { Button, Card, Empty } from '@wallet/portal-kit/ui/primitives';
import { useEffect, useState } from 'react';
import { ActSheet } from './act-sheet';
import { Dossier, Search } from './customer';
import { cardOf, DESCRIPTIONS, load, requestOf, visibleReads } from './engine';
import type { Match, Opening } from './guard';
import { ListView } from './list-view';
import { lost, type Part, sentence } from './parts';
import type { Saved } from './saved';
import type { Signed } from './session';
import { ChangeActions } from './signing';
import { PageView } from './view-page';

import type { Record_ } from './wire';
import { WorkCase } from './work-case';

/** What the parts show, as one record, to notice a change. */
const recordOf = (parts: ReadonlyMap<string, Part>): Record_ =>
  Object.fromEntries([...parts].flatMap(([name, p]) => (p.state === 'ready' ? [[name, p.value]] : [])));

const changeOf = (parts: ReadonlyMap<string, Part>): Record_ | null => {
  const part = parts.get('Change');
  const change = part?.state === 'ready' ? part.value.change : null;
  return change && typeof change === 'object' && !Array.isArray(change) ? change : null;
};

/** One button: no field, no name of a person, no hint whether a person is known. */
export function SignInPage({ notice, onSignIn }: { notice: string; onSignIn: () => Promise<void> }) {
  const [busy, setBusy] = useState(false);
  const press = async () => {
    setBusy(true);
    await onSignIn();
    setBusy(false);
  };
  return (
    <main>
      <title>Sign-in · Operations</title>
      <PageTitle title="Operations" sub="Sign-in" />
      {notice && <p role="alert">{notice}</p>}
      <Button variant="primary" busy={busy} disabled={busy} onClick={press}>
        Sign in with your key
      </Button>
    </main>
  );
}

export function Refused({ signed, opening }: { signed: Signed; opening: Opening }) {
  const probe = opening.kind === 'refused' ? opening.probe : null;
  useEffect(() => {
    // The module refuses and records it; the answer is never shown.
    if (probe) signed.client.call(probe, {});
  }, [probe, signed.client]);
  const need = opening.kind === 'refused' ? opening.need : [];
  return (
    <Card>
      <title>Not open · Operations</title>
      <Empty
        title={
          opening.kind === 'refused'
            ? sentence({ state: 'missing', right: need }, '')
            : 'This address leads to no page.'
        }
      />
    </Card>
  );
}

type Props = { signed: Signed; page: Match; query: string; online: boolean; save?: Saved['save'] };

export function PageSwitch({ signed, page, query, online, save }: Props) {
  const [parts, setParts] = useState<ReadonlyMap<string, Part>>(new Map());
  const [round, setRound] = useState(0);
  const description = DESCRIPTIONS.find((d) => d.id === page.card.id);
  // As text, so that the same address does not read again on every drawing.
  const fixed = JSON.stringify(page.params);
  // A lost connection leaves every value with its time; the next read comes by itself (PRT-014).
  useEffect(() => {
    if (!online) setParts((all) => new Map([...all].map(([name, part]) => [name, lost(part)])));
  }, [online]);
  // biome-ignore lint/correctness/useExhaustiveDependencies: a new round reads again
  useEffect(() => {
    let current = true;
    if (!description || !online) return;
    const params = {
      ...Object.fromEntries(new URLSearchParams(query)),
      ...(JSON.parse(fixed) as Record<string, string>),
    };
    load(signed.client, description, signed.rights, params, (name, state) => {
      if (current) setParts((all) => new Map(all).set(name, state));
    });
    return () => {
      current = false;
    };
  }, [description, online, query, signed.client, signed.rights, fixed, round]);
  const card = cardOf(page.card.id);
  // The queue is filtered and saved as every list, until one item is open.
  const queue = page.card.id === 'OP-03' && Object.keys(page.params).length === 0;
  const [acting, setActing] = useState<string | null>(null);
  // While an action is prepared the record is read again, so that a change is seen (PRT-033).
  useEffect(() => {
    if (!acting && page.card.id !== 'OP-06') return;
    const tick = setInterval(() => setRound((n) => n + 1), 5_000);
    return () => clearInterval(tick);
  }, [acting, page.card.id]);
  const act = description?.acts.find((a) => a.op === acting);
  const record = recordOf(parts);
  if (page.card.id === 'OP-10') return <Search signed={signed} />;
  if (page.card.id === 'OP-11') return <Dossier signed={signed} partyId={page.params.id ?? ''} />;
  if (page.card.id === 'OP-09') {
    const shows = description ? visibleReads(description, signed.rights).map((read) => read.part) : [];
    return <Wall parts={parts} shows={shows} />;
  }
  return (
    <>
      <title>{`${page.card.title}${page.params.id ? ` ${page.params.id}` : ''} · Operations`}</title>
      {description && card ? (
        <PageView
          title={card.title}
          description={description}
          rights={signed.rights}
          parts={parts}
          online={online}
          onAct={setActing}
          {...((card.layout === 'List' || queue) && description.reads[0]
            ? {
                list: (first: Record_) => (
                  <ListView
                    key={query}
                    client={signed.client.forPage(card)}
                    op={description.reads[0]?.op ?? ''}
                    first={first}
                    fixed={requestOf(description.reads[0]?.op ?? '', { ...page.params })}
                    columns={description.columns}
                    rights={signed.rights}
                    empty={description.creates}
                    {...(save && Object.keys(page.params).length === 0
                      ? { save: (name, chosen) => save(page.card.id, name, chosen) }
                      : {})}
                  />
                ),
              }
            : {})}
        />
      ) : (
        <>
          <PageTitle title={page.card.title} />
          <Empty title="This page is not built yet." />
        </>
      )}
      {page.card.id === 'OP-06' && changeOf(parts) && (
        <ChangeActions
          client={signed.client}
          change={changeOf(parts) ?? {}}
          rights={signed.rights}
          onDone={() => setRound((n) => n + 1)}
        />
      )}
      {page.card.id === 'OP-03' && page.params.kind && page.params.item && card && (
        <WorkCase
          signed={signed}
          call={signed.client.forPage(card)}
          kind={page.params.kind}
          itemId={page.params.item}
          online={online}
        />
      )}
      {act && card && (
        <ActSheet
          key={act.op}
          label={act.label}
          op={act.op}
          cls={card.calls.find((c) => c.op === act.op)?.cls}
          client={signed.client}
          known={requestOf(act.op, { ...page.params })}
          record={record}
          online={online}
          onClose={(done) => {
            setActing(null);
            if (done) setRound((n) => n + 1);
          }}
        />
      )}
    </>
  );
}
