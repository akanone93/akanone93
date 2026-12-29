// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { useState } from 'react';
import { ProofStrip } from './ProofStrip';
import { TraceLanes } from './TraceLanes';

const clock = (t: number) => `${String(Math.floor(t)).padStart(2, '0')}:00`;

export default function ProofSample() {
  const [opened, setOpened] = useState('');
  return (
    <div className="space-y-5">
      <output data-sample="opened" className="text-xs text-mist-400">
        {opened}
      </output>
      <ProofStrip
        proofs={[
          { key: 'a', label: 'Customer', by: 'Phone key', state: 'proven', onOpen: () => setOpened('a') },
          { key: 'b', label: 'Network', by: 'Signed answer', state: 'expected' },
        ]}
      />
      <TraceLanes
        label="What the taken part did"
        from={8}
        to={16}
        trusted={11}
        ticks={[9, 12, 15]}
        clock={clock}
        lanes={[
          {
            key: 'g',
            label: 'Gateway',
            spans: [{ from: 11, to: 13, kind: 'taken', label: 'Taken' }],
            marks: [{ at: 12, kind: 'finding', label: 'Entry does not fit' }],
          },
        ]}
      />
    </div>
  );
}
