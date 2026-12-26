// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** One text or choice field with its fault, and a form that sends once per press. */
import { type FormEvent, type ReactNode, useId } from 'react';
import { Below, BOX, LABEL } from './field';

const Fault = ({ text }: { text: string | null | undefined }) =>
  text ? <p className="mt-1.5 text-xs leading-4 text-rose-400">{text}</p> : null;

export function TextField(props: {
  label: string;
  value: string;
  onChange: (value: string) => void;
  error?: string | null;
  area?: boolean;
}) {
  const id = useId();
  const common = {
    id,
    className: `${BOX} w-full`,
    value: props.value,
    autoComplete: 'off',
    'aria-invalid': props.error ? true : undefined,
  };
  return (
    <div>
      <label htmlFor={id} className={`block ${LABEL}`}>
        {props.label}
      </label>
      {props.area ? (
        <textarea {...common} rows={3} onChange={(e) => props.onChange(e.target.value)} />
      ) : (
        <input {...common} type="text" onChange={(e) => props.onChange(e.target.value)} />
      )}
      <Fault text={props.error} />
    </div>
  );
}

export function ChoiceField(props: {
  label: string;
  value: string;
  choices: readonly { value: string; label: string }[];
  onChange: (value: string) => void;
  error?: string | null;
}) {
  return (
    <label className="block">
      <span className={`block ${LABEL}`}>{props.label}</span>
      <select className={`${BOX} w-full`} value={props.value} onChange={(e) => props.onChange(e.target.value)}>
        <option value="">Choose</option>
        {props.choices.map((choice) => (
          <option key={choice.value} value={choice.value}>
            {choice.label}
          </option>
        ))}
      </select>
      <Fault text={props.error} />
    </label>
  );
}

export function Form({ name, onSend, children }: { name: string; onSend: () => void; children: ReactNode }) {
  const send = (event: FormEvent) => {
    event.preventDefault();
    onSend();
  };
  return (
    <form aria-label={name} onSubmit={send} noValidate className="max-w-xl space-y-3">
      {children}
    </form>
  );
}

/** The actions of a page. A long label takes a second line instead of widening a phone. */
export function ActRow({ children }: { children: ReactNode }) {
  return (
    <div className="flex flex-wrap gap-2 [&>button]:h-auto [&>button]:min-h-10 [&>button]:max-w-full [&>button]:whitespace-normal">
      {children}
    </div>
  );
}

/** A part keeps its size while it is read and after, so that a late answer moves nothing (PRT-010). */
export function PartFrame({ label, children }: { label: string; children: ReactNode }) {
  return (
    // biome-ignore lint/a11y/noNoninteractiveTabindex: a part that scrolls must be reachable by keyboard
    <section aria-label={label} tabIndex={0} className="h-64 overflow-auto p-4">
      {children}
    </section>
  );
}
