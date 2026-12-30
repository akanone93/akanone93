// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** Draws the page of an address for the chosen company. */
import { describe } from '@wallet/portal-kit/engine/describe';
import type { Match } from '@wallet/portal-kit/engine/guard';
import { lost, type Part } from '@wallet/portal-kit/engine/parts';
import type { Record_ } from '@wallet/portal-kit/engine/wire';
import { type Lists, ListView } from '@wallet/portal-kit/pages/ListView';
import { type Looks, PageView } from '@wallet/portal-kit/pages/PageView';
import { PageTitle } from '@wallet/portal-kit/ui/patterns';
import { useEffect, useMemo, useRef, useState } from 'react';
import { Act } from './act';
import { DESCRIPTIONS } from './pages/all';
import { Stop } from './protection';
import { redacted } from './salary';
import { SendFile } from './send-file';
import type { Signed } from './session';
import { engine, guard, lists } from './tables';

const LOOKS: Looks = {
  opens: engine.opens,
  visibleReads: engine.visibleReads,
  addressOf: guard.addressOf,
  addressOfRecord: guard.addressOfRecord,
  ask: 'An administrator of the company gives it.',
  // An empty list is current: the first supplier or invoice is made on it.
};
const LISTS: Lists = { ...lists, addressOf: guard.addressOf, addressOfRecord: guard.addressOfRecord };

type Props = {
  signed: Signed;
  page: Match;
  query: string;
  online: boolean;
  current: () => boolean;
  onNotMe: () => void;
};

const ownOf = (signed: Signed): Record<string, string> => (signed.merchantId ? { merchantId: signed.merchantId } : {});

function useParts({ signed, page, query, online }: Props, round: number) {
  const [parts, setParts] = useState<ReadonlyMap<string, Part>>(new Map());
  const description = DESCRIPTIONS.find((d) => d.id === page.card.id);
  const fixed = JSON.stringify(page.params);
  const { client, organisation } = signed;
  const own = useMemo(() => ownOf(signed), [signed]);
  useEffect(() => {
    if (!online) setParts((all) => new Map([...all].map(([name, part]) => [name, lost(part)])));
  }, [online]);
  // biome-ignore lint/correctness/useExhaustiveDependencies: a new round reads again
  useEffect(() => {
    let current = true;
    if (!description || !online) return;
    // The merchant comes from the session, never from the address.
    const params = { ...Object.fromEntries(new URLSearchParams(query)), ...(JSON.parse(fixed) as object), ...own };
    engine.load(client, description, organisation.rights, params, (name, state) => {
      const safe = state.state === 'ready' ? { ...state, value: redacted(state.value, organisation.rights) } : state;
      if (current) setParts((all) => new Map(all).set(name, safe));
    });
    return () => {
      current = false;
    };
  }, [description, online, query, client, organisation, own, fixed, round]);
  return { parts, description };
}

export function Page(props: Props) {
  const { signed, page, query, online } = props;
  const { client, organisation } = signed;
  const [round, setRound] = useState(0);
  const [acting, setActing] = useState<string | null>(null);
  const { parts, description } = useParts(props, round);
  const record = useRef('');
  record.current = JSON.stringify([...parts].map(([name, p]) => [name, p.state === 'ready' ? p.value : null]));
  const act = description?.acts.find((a) => a.op === acting);
  const { card } = page;
  if (card.id === 'BP-11') {
    return (
      <>
        <PageTitle title={card.title} sub={organisation.name} />
        <Stop client={client} partyId={organisation.id} company={organisation.name} />
      </>
    );
  }
  const rows = (first: Record_) => (
    <ListView
      key={query}
      lists={LISTS}
      client={client.forPage(card)}
      op={description?.reads[0]?.op ?? ''}
      first={redacted(first, organisation.rights)}
      fixed={engine.requestOf(description?.reads[0]?.op ?? '', { ...page.params, ...ownOf(signed) })}
      columns={description?.columns ?? []}
      rights={organisation.rights}
      empty={description?.creates ?? ''}
    />
  );
  return (
    <>
      <PageView
        looks={LOOKS}
        title={card.title}
        description={description ?? describe(card.id, 'This page has no content.', '')}
        rights={organisation.rights}
        parts={parts}
        online={online}
        onAct={setActing}
        {...(card.layout === 'List' && description?.reads[0] ? { list: rows } : {})}
      />
      {card.id === 'BP-18' && <SendFile client={client} rights={organisation.rights} />}
      {act && (
        <Act
          key={act.op}
          label={act.label}
          op={act.op}
          client={client}
          company={organisation.name}
          known={engine.requestOf(act.op, { ...page.params, ...ownOf(signed) })}
          record={() => record.current}
          current={props.current}
          onNotMe={props.onNotMe}
          onClose={(done) => {
            setActing(null);
            if (done) setRound((n) => n + 1);
          }}
        />
      )}
    </>
  );
}
