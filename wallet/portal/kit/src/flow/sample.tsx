// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { Landmark, Wallet } from 'lucide-react';
import { useState } from 'react';
import { DayRail } from './DayRail';
import { MoneyPath } from './MoneyPath';

export default function FlowSample() {
  const [done, setDone] = useState(false);
  return (
    <div className="space-y-5">
      <button type="button" className="min-h-8 text-sm text-link" onClick={() => setDone(true)}>
        Let the network answer
      </button>
      <MoneyPath
        label="Road of the money"
        stops={[
          { key: 'a', icon: Wallet, title: 'Wallet', amount: 'ETB 10.00' },
          { key: 'b', icon: Landmark, title: 'Bank', held: !done },
        ]}
        legs={[{ state: done ? 'done' : 'running', label: done ? 'Arrived' : 'On the way' }]}
      />
      <DayRail
        label="Business day"
        now={14.5}
        nowLabel="14:30"
        windows={[{ from: 20, to: 22, label: 'Closing window' }]}
        marks={[
          { at: 8, label: 'Opening', time: '08:00', state: 'done' },
          { at: 17, label: 'Cut-off', time: '17:00', state: 'next' },
        ]}
      />
    </div>
  );
}
