// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** BP-11 and the word "Stop": it needs the session and a second press, and no other part (PRT-515). */
import { Button, Card } from '@wallet/portal-kit/ui/primitives';
import { useState } from 'react';
import { stopAll } from './stop';
import type { Client } from './tables';

export function Stop({ client, partyId, company }: { client: Client; partyId: string; company: string }) {
  const [step, setStep] = useState<'ready' | 'sure' | 'sending'>('ready');
  const [said, setSaid] = useState('');
  // One key for this intention, also when it is asked again.
  const [key] = useState(() => crypto.randomUUID());
  const press = async () => {
    if (step === 'ready') return setStep('sure');
    setStep('sending');
    const unsure = () => setSaid('Not confirmed yet. Call the help line. The portal keeps trying.');
    const answer = await stopAll(client, partyId, key, unsure);
    setSaid(answer === 'stopped' ? `All payments of ${company} are stopped. Money can still arrive.` : answer);
    setStep('ready');
  };
  return (
    <Card>
      <p>A stop ends payments out, files that wait, refunds and payouts of the shops. Incoming money still arrives.</p>
      <Button variant="primary" busy={step === 'sending'} disabled={step === 'sending'} onClick={press}>
        {step === 'sure' ? 'Press again to stop everything' : 'Stop all payments of the company'}
      </Button>
      {said && <p role="status">{said}</p>}
    </Card>
  );
}
