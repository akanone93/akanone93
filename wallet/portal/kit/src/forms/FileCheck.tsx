// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { FileUp, X } from 'lucide-react';
import { type DragEvent, type ReactNode, useId, useRef, useState } from 'react';
import { en } from '../messages/en';
import { cx } from '../ui/primitives';
import { LABEL } from './field';

export type FileState =
  | { step: 'none' }
  | { step: 'sending'; name: string; done: number }
  | { step: 'checking'; name: string; lines: number; checked: number }
  | { step: 'ready'; name: string; lines: number; errors: number; warnings: number };

function says(state: Chosen): string {
  if (state.step === 'sending') return en.forms.sending(Math.round(state.done * 100));
  if (state.step === 'checking') return en.forms.checking(state.checked, state.lines);
  return en.forms.lines(state.lines, state.errors, state.warnings);
}

type Chosen = Exclude<FileState, { step: 'none' }>;

function Bar({ state }: { state: Chosen }) {
  const total = state.step === 'sending' ? 1 : state.lines;
  const good =
    state.step === 'sending'
      ? state.done
      : state.step === 'checking'
        ? state.checked / total
        : (total - state.errors - state.warnings) / total;
  return (
    <div className="flex h-1 gap-[2px]" aria-hidden>
      <span className="bg-accent transition-[width] duration-300" style={{ width: `${good * 100}%` }} />
      {state.step === 'ready' ? (
        <>
          {state.warnings > 0 && (
            <span className="min-w-1 bg-amber-400" style={{ width: `${(state.warnings / total) * 100}%` }} />
          )}
          {state.errors > 0 && (
            <span className="min-w-1 bg-rose-500" style={{ width: `${(state.errors / total) * 100}%` }} />
          )}
        </>
      ) : (
        <span className="hatch flex-1 [--hatch:#6f6f6f]" />
      )}
    </div>
  );
}

type Props = {
  label: string;
  accept: string;
  limit: string;
  state: FileState;
  onFile: (f: File) => void;
  onRemove: () => void;
  children?: ReactNode;
};

function Choose({ label, accept, limit, onFile }: Props) {
  const input = useRef<HTMLInputElement>(null);
  const [over, setOver] = useState(false);
  const id = useId();
  const drop = (e: DragEvent) => {
    e.preventDefault();
    setOver(false);
    const f = e.dataTransfer.files[0];
    if (f) onFile(f);
  };
  return (
    <div>
      <div id={id} className={LABEL}>
        {label}
      </div>
      <button
        type="button"
        aria-describedby={id}
        onClick={() => input.current?.click()}
        onDragOver={(e) => {
          e.preventDefault();
          setOver(true);
        }}
        onDragLeave={() => setOver(false)}
        onDrop={drop}
        className={cx(
          'flex min-h-24 w-full cursor-pointer items-center gap-4 border border-dashed px-5 text-start text-sm outline-none focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white',
          over ? 'border-accent bg-ink-800' : 'border-ink-500 bg-ink-850 hover:bg-ink-800',
        )}
      >
        <FileUp size={24} strokeWidth={1.5} aria-hidden className="shrink-0 text-mist-400" />
        <span>
          <span className="block text-mist-100">{en.forms.choose}</span>
          <span className="mt-0.5 block text-xs text-mist-400">{limit}</span>
        </span>
      </button>
      <input
        ref={input}
        type="file"
        accept={accept}
        hidden
        onChange={(e) => e.target.files?.[0] && onFile(e.target.files[0])}
      />
    </div>
  );
}

/** A file from choosing to the result of its check. Solid lines are fine, hatched ones wait, diamonds need a look. */
export function FileCheck(props: Props) {
  const { state, onRemove, children } = props;
  if (state.step === 'none') return <Choose {...props} />;
  return (
    <div className="bg-ink-850">
      <div className="flex items-center gap-3 px-4 py-3 text-sm">
        <span className="min-w-0 flex-1">
          <span className="block truncate text-mist-100">{state.name}</span>
          <span role="status" className="tnum block text-xs text-mist-400">
            {says(state)}
          </span>
        </span>
        <button
          type="button"
          aria-label={en.forms.remove}
          onClick={onRemove}
          className="flex size-8 cursor-pointer items-center justify-center text-mist-400 outline-none hover:bg-ink-750 hover:text-white focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white"
        >
          <X size={16} />
        </button>
      </div>
      <Bar state={state} />
      {children}
    </div>
  );
}
