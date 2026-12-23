// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { useState } from 'react';
import { BalanceBar } from './BalanceBar';
import { Exchange } from './Exchange';
import { Figure } from './Figure';
import { Journal } from './Journal';
import { LimitRows } from './Limits';
import { Masked } from './Masked';
import { ProofLine } from './ProofLine';
import type { ProofPart } from './proof';

const AT = Date.UTC(2026, 0, 5, 11, 10);
const MINUTE = 60_000;
const etb = (minor: bigint) => ({ minor, currency: 'ETB' });

function proof(networks: Partial<ProofPart>): ProofPart[] {
  return ['Ledger', 'Safeguarded money', 'Networks', 'Cards', 'Agents’ float'].map((label) => ({
    key: label,
    label,
    state: 'proven',
    provenAt: AT - MINUTE,
    provenText: '13:00',
    interval: 15 * MINUTE,
    detail: 'to 14:09',
    onOpen: () => {},
    ...(label === 'Networks' ? networks : {}),
  }));
}

export default function MoneySample() {
  const [opened, setOpened] = useState(false);
  return (
    <div className="space-y-6">
      <div data-sample="proven">
        <ProofLine parts={proof({})} checked="14:10" now={AT} />
      </div>
      <div data-sample="broken">
        <ProofLine parts={proof({ state: 'broken', difference: 'ETB 12,000.00' })} checked="14:10" now={AT} />
      </div>
      <div data-sample="stale">
        <ProofLine parts={proof({ provenAt: AT - 70 * MINUTE })} checked="14:10" now={AT} />
      </div>
      <div data-sample="balance" className="bg-ink-850 p-4">
        <BalanceBar available={etb(380000n)} held={etb(120000n)} holds="Two payments are held" />
      </div>
      <div className="grid gap-px bg-ink-750 sm:grid-cols-2 lg:grid-cols-4">
        <Figure
          label="Customer money held"
          asOf="14:10"
          value={etb(187_044_120_055n)}
          short
          onOpen={() => setOpened(true)}
        />
        <Figure label="Payments today" asOf="14:10" value={418204} />
        <Figure label="Waiting for a person" asOf="14:10" value={null} last={{ at: '13:52', value: '412' }} />
        <div className="flex flex-col items-start gap-3 bg-ink-850 p-4">
          <Masked label="Phone number" masked="+251 •• ••• 4471" />
          <Masked label="Account" masked={null} />
          {opened && <span className="text-xs text-mist-400">The records would open here.</span>}
        </div>
      </div>
      <Journal
        currency="ETB"
        debit={[{ id: '1', account: '2000', name: 'Customer wallets', minor: 4862075n }]}
        credit={[
          { id: '2', account: '2400', name: 'Owed to payment networks', minor: 4850000n },
          { id: '3', account: '4000', name: 'Fees', minor: 10500n },
          { id: '4', account: '2500', name: 'Taxes to pay', note: 'On the fee', minor: 1575n },
        ]}
      />
      <Exchange
        from={{ minor: 10000n, currency: 'USD' }}
        to={etb(1284500n)}
        rate="1 USD = 128.45 ETB"
        validFor="30 s"
      />
      <div className="bg-ink-850 p-4">
        <LimitRows
          currency="ETB"
          rows={[
            { id: 'day', label: 'Today', used: 6_000_000n, add: 4_862_075n, limit: 10_000_000n },
            { id: 'month', label: 'This month', used: 20_000_000n, add: 4_862_075n, limit: 100_000_000n },
            { id: 'year', label: 'This year', used: null, limit: 500_000_000n },
          ]}
        />
      </div>
    </div>
  );
}
