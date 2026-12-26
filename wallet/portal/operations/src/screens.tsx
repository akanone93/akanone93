// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** Sign-in, refusal and the described pages. */
import { PageTitle } from '@wallet/portal-kit/ui/patterns';
import { Button, Card, Empty } from '@wallet/portal-kit/ui/primitives';
import { useEffect, useState } from 'react';
import { cardOf, DESCRIPTIONS, load } from './engine';
import type { Match, Opening } from './guard';
import { type Part, sentence } from './parts';
import type { Signed } from './session';
import { PageView } from './view-page';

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

type Props = { signed: Signed; page: Match; query: string; online: boolean };

export function PageSwitch({ signed, page, query, online }: Props) {
  const [parts, setParts] = useState<ReadonlyMap<string, Part>>(new Map());
  const description = DESCRIPTIONS.find((d) => d.id === page.card.id);
  // As text, so that the same address does not read again on every drawing.
  const fixed = JSON.stringify(page.params);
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
  }, [description, online, query, signed.client, signed.rights, fixed]);
  const card = cardOf(page.card.id);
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
          onAct={() => {}}
        />
      ) : (
        <>
          <PageTitle title={page.card.title} />
          <Empty title="This page is not built yet." />
        </>
      )}
    </>
  );
}
