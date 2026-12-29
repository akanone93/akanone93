// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

import { useState } from 'react';
import { AsOfBar } from './AsOfBar';
import { Checklist } from './Checklist';
import { DocumentView } from './DocumentView';
import { EmergencyStop } from './EmergencyStop';
import { Explain } from './Explain';
import { LinkWheel } from './LinkWheel';
import { MatchTable } from './MatchTable';
import { UssdScreen } from './UssdScreen';

export default function EvidenceSample() {
  const [log, setLog] = useState('');
  return (
    <div className="space-y-5">
      <output data-sample="log" className="text-xs text-mist-400">
        {log}
      </output>
      <AsOfBar when="5 January" onNow={() => setLog('now')} />
      <MatchTable
        caption="Document and record"
        sources={[{ name: 'Record' }, { name: 'Document' }]}
        rows={[{ label: 'Name', values: ['A person', undefined], match: 'differs' }]}
      />
      <DocumentView views={[{ key: 'f', label: 'Front', picture: <span>Picture</span> }]} watermark="S-1042 14:10" />
      <LinkWheel
        centre="Customer"
        things={[
          { key: 'd', label: 'One phone', kind: 'Device', parties: [{ key: 'x', label: 'Other', flagged: true }] },
        ]}
      />
      <Explain title="Customer money" text="All wallets." rows={[['As of', '14:10']]} onOpen={() => setLog('open')}>
        ETB 10.00
      </Explain>
      <EmergencyStop
        name="Payments to outside"
        running
        since="08:00"
        stops="New payments"
        keeps="Reading"
        reasons={['Wrong payments']}
        onStop={(r) => setLog(`stop ${r}`)}
        onAskStart={() => {}}
      />
      <UssdScreen text={'1. Pay\n2. Balance'} limit={160} onKey={(k) => setLog(`key ${k}`)} />
      <Checklist items={[{ key: 'a', label: 'Books closed' }]} onConfirm={(k) => setLog(`confirm ${k}`)} />
    </div>
  );
}
