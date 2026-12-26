// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { Eye } from 'lucide-react';
import { useState } from 'react';
import { BrowserRouter } from 'react-router';
import { Chart } from '../viz/Chart';
import { PageKeys } from './keys';
import { LevelScale } from './levels';
import { SafetyFrame } from './safety';
import { EnvMark, FindBox, LevelBar, PartBoundary, PastView, Watermarked } from './workspace';

let broken = false;
function Fragile() {
  if (broken) throw new Error('part');
  return <p>The part is back.</p>;
}

/** A blank page of a document, made here so that the sample loads nothing from elsewhere. */
const PAGE = `data:image/svg+xml,${encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="320" height="200"><rect width="320" height="200" fill="white"/></svg>')}`;

function Parts() {
  const [log, setLog] = useState<string[]>([]);
  const [round, setRound] = useState(0);
  const add = (line: string) => setLog((all) => [...all, line]);
  return (
    <div className="space-y-5">
      <output data-sample="log" className="block text-xs text-mist-400">
        {log.join(';')}
      </output>
      <EnvMark env="test" />
      <LevelScale value="safe" />
      <LevelBar level="safe" stopped="payments to outside" since="14:02" why="set by the watch" />
      <FindBox
        entries={[
          { id: 'today', label: 'Today', right: true },
          { id: 'books', label: 'Close the books', right: false },
        ]}
        values={[{ kind: 'phone', pattern: /\+\d{12}/ }]}
        onGo={(id) => add(`go ${id}`)}
        onFind={(kind) => add(`find ${kind}`)}
      />
      <PageKeys keys={[{ key: 'r', says: 'Release', act: () => add('key r') }]} />
      <button
        type="button"
        className="min-h-8 text-sm text-link"
        onClick={() => {
          broken = true;
          setRound((n) => n + 1);
        }}
      >
        Break the part
      </button>
      <PartBoundary safe>
        <Fragile key={round} />
      </PartBoundary>
      <button
        type="button"
        className="min-h-8 text-sm text-link"
        onClick={() => {
          broken = false;
        }}
      >
        Mend the part
      </button>
      <PastView day="5 January">
        <button type="button" className="min-h-8 text-sm text-mist-300">
          Release
        </button>
      </PastView>
      <Watermarked src={PAGE} alt="Page of a document" staff="S-1042" at="14:10" />
      <Chart
        says="Payments rose from Monday to Tuesday."
        currency="ETB"
        points={['Mon', 'Tue']}
        series={[
          { key: 'in', label: 'Money in', values: [1000n, 2000n] },
          { key: 'out', label: 'Money out', values: [500n, null] },
        ]}
      />
      <SafetyFrame
        institution="Sample institution"
        person="A person"
        items={[{ to: '/', label: 'Overview', icon: Eye }]}
        targets={[{ id: 'payouts', label: 'Payments to outside' }]}
        send={async (body) => {
          add(`stop ${body.target} ${body.reason}`);
          return { ok: true, text: '' };
        }}
      >
        <p className="p-4 text-sm text-mist-300">A page of the console.</p>
      </SafetyFrame>
    </div>
  );
}

export default function AppSample() {
  return (
    <BrowserRouter>
      <Parts />
    </BrowserRouter>
  );
}
