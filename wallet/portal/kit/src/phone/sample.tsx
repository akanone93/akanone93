// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { useState } from 'react';
import { Button } from '../ui/primitives';
import { PhoneSheet, type PhoneState } from './PhoneSheet';

/** An invented payment. The buttons choose what the module would say. */
export default function PhoneSample() {
  const [state, setState] = useState<PhoneState | null>(null);
  const [answer, setAnswer] = useState<string | null>(null);
  const [cancelled, setCancelled] = useState(0);
  const ask = (next: PhoneState, said: string | null = null) => {
    setAnswer(said);
    setState(next);
  };
  return (
    <div className="flex flex-wrap gap-3">
      <Button variant="primary" onClick={() => ask('open')}>
        Hand in
      </Button>
      <Button variant="soft" onClick={() => ask('used')}>
        Answer missing
      </Button>
      <Button variant="soft" onClick={() => ask('used', 'Sent at 14:10')}>
        Answer there
      </Button>
      <output data-sample="cancelled" className="text-xs text-mist-400">
        {cancelled}
      </output>
      <PhoneSheet
        open={state !== null}
        title="Pay a supplier"
        company="Sample company"
        content={{ amount: 'ETB 12,000.00', receiver: '<b>Sample</b> receiver \u202Egnp', account: 'Account …4471' }}
        state={state ?? 'open'}
        sending={false}
        until={Date.now() + 120_000}
        answer={answer}
        helpAfter={1}
        onCancel={() => {
          setCancelled((n) => n + 1);
          setState(null);
        }}
        onAgain={() => ask('open')}
        onClose={() => setState(null)}
        onNotMe={() => setState(null)}
      />
    </div>
  );
}
