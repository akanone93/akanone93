// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { RotateCw, ZoomIn, ZoomOut } from 'lucide-react';
import { type ReactNode, useState } from 'react';
import { en } from '../messages/en';
import { cx } from '../ui/primitives';

type View = { key: string; label: string; picture: ReactNode };

function Tabs({ views, now, choose }: { views: View[]; now?: string; choose: (key: string) => void }) {
  return (
    <div role="tablist" aria-label={en.evidence.pictures} className="flex">
      {views.map((v) => (
        <button
          key={v.key}
          type="button"
          role="tab"
          aria-selected={v.key === now}
          onClick={() => choose(v.key)}
          className={cx(
            'relative h-10 cursor-pointer px-4 text-sm outline-none hover:bg-ink-800 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white',
            v.key === now
              ? 'text-mist-100 after:absolute after:inset-x-0 after:bottom-0 after:h-[2px] after:bg-accent'
              : 'text-mist-400',
          )}
        >
          {v.label}
        </button>
      ))}
    </div>
  );
}

function Tools({
  zoom,
  setZoom,
  onTurn,
}: {
  zoom: number;
  setZoom: (f: (z: number) => number) => void;
  onTurn: () => void;
}) {
  const tool =
    'flex size-10 cursor-pointer items-center justify-center text-mist-300 outline-none hover:bg-ink-750 hover:text-white focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white disabled:text-ink-500';
  return (
    <div className="ms-auto flex">
      <button
        type="button"
        aria-label={en.evidence.smaller}
        className={tool}
        disabled={zoom <= 1}
        onClick={() => setZoom((z) => Math.max(1, z - 0.5))}
      >
        <ZoomOut size={16} />
      </button>
      <button
        type="button"
        aria-label={en.evidence.larger}
        className={tool}
        disabled={zoom >= 3}
        onClick={() => setZoom((z) => Math.min(3, z + 0.5))}
      >
        <ZoomIn size={16} />
      </button>
      <button type="button" aria-label={en.evidence.turn} className={tool} onClick={onTurn}>
        <RotateCw size={16} />
      </button>
    </div>
  );
}

function Marks({ watermark }: { watermark: string }) {
  return (
    <svg
      aria-hidden="true"
      data-part="watermark"
      className="pointer-events-none absolute inset-0 size-full overflow-hidden"
    >
      {[0, 1, 2, 3, 4].map((i) => (
        <text
          key={i}
          x={-40 + (i % 2) * 70}
          y={40 + i * 58}
          transform={`rotate(-14 ${-40 + (i % 2) * 70} ${40 + i * 58})`}
          fill="#ffffff"
          fillOpacity={0.25}
          className="whitespace-pre font-mono text-[11px]"
        >
          {Array(5).fill(watermark).join('     ')}
        </text>
      ))}
    </svg>
  );
}

/** A picture of a document. The viewer's own staff number and the time lie over it, in every copy and photo. */
export function DocumentView({ views, watermark }: { views: View[]; watermark: string }) {
  const [at, setAt] = useState(views[0]?.key);
  const [zoom, setZoom] = useState(1);
  const [turn, setTurn] = useState(0);
  const now = views.find((v) => v.key === at) ?? views[0];
  return (
    <div className="bg-ink-850">
      <div className="flex items-center border-b border-ink-750">
        <Tabs
          views={views}
          now={now?.key}
          choose={(key) => {
            setAt(key);
            setTurn(0);
            setZoom(1);
          }}
        />
        <Tools zoom={zoom} setZoom={setZoom} onTurn={() => setTurn((x) => x + 90)} />
      </div>
      <div className="scroll-thin relative h-[280px] overflow-auto bg-ink-900" data-private="document">
        <div
          className="flex min-h-full min-w-full items-center justify-center p-6 transition-transform duration-200"
          style={{ transform: `scale(${zoom}) rotate(${turn}deg)`, transformOrigin: zoom > 1 ? '0 0' : 'center' }}
        >
          {now?.picture}
        </div>
        <Marks watermark={watermark} />
      </div>
    </div>
  );
}
