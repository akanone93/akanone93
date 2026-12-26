// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { useState } from 'react';
import { Card } from '../ui/primitives';
import { StateReports, StateTag } from './StateTag';
import { ActorSign, DirectionSign } from './signs';

export default function StatesSample() {
  const [reports, setReports] = useState<string[]>([]);
  return (
    <StateReports onUnknown={(entity, code) => setReports((all) => [...new Set([...all, `${entity}.${code}`])])}>
      <div className="space-y-6">
        <Card className="flex flex-wrap gap-2 p-4">
          <StateTag entity="movement" state="completed" />
          <StateTag entity="movement" state="pending" />
          <StateTag entity="movement" state="held" />
          <StateTag entity="movement" state="refused" />
          <StateTag entity="movement" state="expired" />
          <StateTag entity="movement" state="parked" />
        </Card>
        <Card className="flex flex-wrap gap-6 p-4">
          <ActorSign actor="customer" />
          <ActorSign actor="staff" />
          <ActorSign actor="software" />
          <ActorSign actor="look" />
          <DirectionSign direction="in" />
          <DirectionSign direction="out" />
        </Card>
        <p data-sample="reports" className="text-xs text-mist-400">
          {reports.join(', ')}
        </p>
      </div>
    </StateReports>
  );
}
