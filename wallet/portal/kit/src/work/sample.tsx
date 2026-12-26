// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { useState } from 'react';
import { Session } from '../app/Session';
import vector from '../sign/vector.json';
import { Button } from '../ui/primitives';
import { Action } from './Action';
import { ChangeList } from './ChangeList';
import { DecisionDock } from './DecisionDock';
import { LiveList } from './LiveList';
import { Reveal } from './Reveal';
import { SecondEntry } from './SecondEntry';

const NOTE = 'Note <img src=x onerror=alert(1)> https://example.invalid';
const rows = (n: number) =>
  Array.from({ length: n }, (_, i) => ({ id: `r${n - i}`, text: `Movement ${n - i}`, value: 'ETB 10.00' }));

export default function WorkSample() {
  const [count, setCount] = useState(3);
  const [ended, setEnded] = useState(false);
  const naming = { labels: { per_payment: 'Per payment' }, amounts: ['per_payment'] };
  return (
    <div className="space-y-6">
      <Session ended={ended}>
        {() => (
          <div data-sample="case" className="space-y-3">
            <Reveal
              label="Phone number"
              masked="+251 •• ••• 4471"
              seconds={2}
              reasons={[{ code: 'call', label: 'Phone call' }]}
              onReveal={async (reason) => (reason === 'call' ? '+251 91 000 4471' : null)}
            />
            <ChangeList
              changes={[{ id: 'a', kind: 'policy', subject: NOTE, at: '14:10' }]}
              kinds={{ policy: 'Policy' }}
              onOpen={() => {}}
            />
          </div>
        )}
      </Session>
      <Button variant="soft" onClick={() => setEnded(true)}>
        End the session
      </Button>
      <Button variant="soft" onClick={() => setTimeout(() => setCount((n) => n + 12), 100)}>
        Twelve arrive
      </Button>
      <LiveList latest={rows(count)} />
      <SecondEntry
        currency="ETB"
        onCompare={async (minor) => (minor === 1_200_000n ? { equal: true } : { equal: false, left: 1 })}
      />
      <div className="flex flex-wrap gap-3">
        <Action right blocked="Safe mode: only payments inside." onPress={() => {}}>
          Pay out at once
        </Action>
        <Action right={false} onPress={() => {}}>
          Close the books
        </Action>
      </div>
      {(['S1', 'S2'] as const).map((level) => (
        <div key={level} data-sample={level}>
          <DecisionDock
            level={level}
            statement={vector.statement}
            content={vector.content}
            {...naming}
            keys={{ credentials: [], domain: 'localhost', patience: 1000 }}
            send={async () => ({ ok: true, text: '14:10' })}
            onReview={() => {}}
          />
        </div>
      ))}
    </div>
  );
}
