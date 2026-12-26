// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** One text or choice field with its fault, and a form that sends once per press. */
import { type FormEvent, type ReactNode, useId } from 'react';
import { Below, BOX, LABEL } from './field';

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
      <Below error={props.error} />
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
      <Below error={props.error} />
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
