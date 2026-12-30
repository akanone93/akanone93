// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

import { useState } from 'react';
import { CheckLadder } from './CheckLadder';
import { Diff } from './Diff';
import { Facts } from './Facts';
import { History } from './History';
import { Impact } from './Impact';
import { KindTag } from './KindTag';
import { QueueList } from './QueueList';
import { Quorum } from './Quorum';
import { Ref } from './Ref';
import { StateTrack } from './StateTrack';
import { Workbench } from './Workbench';

export default function CaseSample() {
  const [at, setAt] = useState('a');
  return (
    <Workbench
      title="Cases"
      showList
      head={<KindTag kind="fraud">Fraud</KindTag>}
      list={
        <QueueList
          label="Open cases"
          value={at}
          onChange={setAt}
          items={[
            { id: 'a', kind: 'Fraud', title: 'First case', deadline: '2 h left' },
            { id: 'b', kind: 'Dispute', title: 'Second case', deadline: 'Late', urgency: 'late' },
          ]}
        />
      }
    >
      <CaseParts />
    </Workbench>
  );
}

function CaseParts() {
  return (
    <div className="space-y-5">
      <Quorum need={2} voters={[{ name: 'A person', role: 'Checker', state: 'yes', at: '14:10' }]} />
      <Diff caption="The change" same={3} rows={[{ label: 'Per payment', before: 'ETB 10.00', after: 'ETB 20.00' }]} />
      <Impact items={[{ label: 'Refused', value: '3', note: 'In 30 days', tone: 'watch' }]} />
      <StateTrack
        label="States"
        steps={[
          { key: 'a', label: 'Asked', state: 'done' },
          { key: 'b', label: 'Agreed', state: 'now' },
        ]}
      />
      <History entries={[{ at: '14:10', who: 'staff', title: 'Looked at the case' }]} />
      <CheckLadder rungs={[{ label: 'Limit', state: 'stopped' }]} />
      <Facts rows={[['Branch', 'North']]} />
      <Ref short>mov_01jfq6y8t2m4x9pcv7wd3nt2m4</Ref>
    </div>
  );
}
