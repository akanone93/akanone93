// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

import { moneyText } from '../money/format';
import { BandChart } from './BandChart';
import { CalendarHeat } from './CalendarHeat';
import { ChartHead } from './ChartHead';
import { Funnel } from './Funnel';
import { MoneyStreams } from './MoneyStreams';
import { ShareBar } from './ShareBar';
import { CapBar, MinuteStrip, Spark } from './small';
import { Waterfall } from './Waterfall';

const etb = (minor: bigint) => moneyText({ minor, currency: 'ETB' }) ?? '';

export default function ChartsSample() {
  return (
    <div className="space-y-6">
      <ChartHead title="Where the money is" sub="Invented figures." />
      <ShareBar
        label="By place"
        format={etb}
        parts={[
          { n: 0, label: 'Banks', value: 300n },
          { n: 1, label: 'Cash', value: 100n },
        ]}
      />
      <Waterfall
        title="The day"
        format={etb}
        steps={[
          { label: 'Opening', value: 1000n, kind: 'level' },
          { label: 'In', value: 500n, kind: 'in' },
          { label: 'Out', value: 200n, kind: 'out' },
          { label: 'Now', value: 1300n, kind: 'level' },
        ]}
      />
      <BandChart
        title="Payments per minute"
        points={[
          { label: '10:00', value: 5, low: 2, high: 8 },
          { label: '11:00', value: 12, low: 2, high: 8 },
          { label: '12:00', value: null, low: 2, high: 8 },
        ]}
      />
      <Spark label="Last hours" values={[1, 3, 2]} />
      <MinuteStrip label="Requests" values={[1, 2, 3]} />
      <CapBar label="Day cap" used={90n} cap={100n} />
      <Funnel
        label="Sign-up"
        steps={[
          { label: 'Started', value: 100 },
          { label: 'Finished', value: 60 },
        ]}
      />
      <CalendarHeat
        label="Payments per day"
        rowLabels={['Mon']}
        format={etb}
        days={[
          { date: '5 January', row: 0, week: 0, value: 100n },
          { date: '12 January', row: 0, week: 1, value: null },
        ]}
      />
      <MoneyStreams
        title="Came and went"
        centre="Customer money"
        format={etb}
        sources={[{ key: 'a', label: 'Cash in', value: 500n }]}
        uses={[{ key: 'b', label: 'Cash out', value: 200n }]}
      />
    </div>
  );
}
