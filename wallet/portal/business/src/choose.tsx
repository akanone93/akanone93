// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** BP-01 and BP-02: sign-in with a passkey, then the company for which the person acts. */
import { wordsOf } from '@wallet/portal-kit/engine/words';
import { Plain } from '@wallet/portal-kit/text';
import { PageTitle } from '@wallet/portal-kit/ui/patterns';
import { Button, Card, Empty } from '@wallet/portal-kit/ui/primitives';
import { useEffect, useState } from 'react';
import { nameOf, type Person } from './session';

export function SignInPage({ notice, onSignIn }: { notice: string; onSignIn: () => Promise<void> }) {
  const [busy, setBusy] = useState(false);
  const press = async () => {
    setBusy(true);
    await onSignIn();
    setBusy(false);
  };
  return (
    <main>
      <title>Sign-in · Business</title>
      <PageTitle title="Business" sub="Sign-in" />
      {notice && <p role="alert">{notice}</p>}
      <Button variant="primary" busy={busy} disabled={busy} onClick={press}>
        Sign in with a passkey
      </Button>
      <p>The institution never asks for a PIN or a code.</p>
    </main>
  );
}

type Props = { person: Person; notice: string; onChoose: (role: string, actingFor: string) => void };

export function Choose({ person, notice, onChoose }: Props) {
  const [names, setNames] = useState<Record<string, string>>({});
  useEffect(() => {
    for (const { actingFor } of person.choices) {
      nameOf(person.client, actingFor).then((name) => setNames((all) => ({ ...all, [actingFor]: name })));
    }
  }, [person]);
  return (
    <main>
      <title>For whom · Business</title>
      <PageTitle title="For whom" />
      {notice && <p role="alert">{notice}</p>}
      {person.choices.length === 0 && <Empty title="No organisation" />}
      {person.choices.map(({ role, actingFor }) => (
        <Card key={`${role}${actingFor}`}>
          <h2>
            <Plain text={names[actingFor] || 'Name not known'} />
          </h2>
          <p>{wordsOf(role.replace('IDENTITY_ROLE_', ''))}</p>
          <Button variant="soft" disabled={!names[actingFor]} onClick={() => onChoose(role, actingFor)}>
            {`Act for ${names[actingFor] || '…'}`}
          </Button>
        </Card>
      ))}
    </main>
  );
}
