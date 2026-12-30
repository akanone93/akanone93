// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** Draws any described page. Every text of a customer is drawn as text, never as markup. */

import { type ReactNode, useState } from 'react';
import { Link, useLocation, useNavigate } from 'react-router';
import type { Description, Read } from '../engine/describe';
import type { Rights } from '../engine/guard';
import { filled, type Input } from '../engine/inputs';
import { actionsAllowed, type Part, sentence } from '../engine/parts';
import { amountOf, MOST_SHOWN, openChangeOf, readable } from '../engine/show';
import type { Record_, Value } from '../engine/wire';
import { wordsOf } from '../engine/words';
import { ActRow, ChoiceField, Form, PartFrame, TextField } from '../forms/Fields';
import { Plain } from '../text/Plain';
import { PageTitle } from '../ui/patterns';
import { Button, Card, Empty } from '../ui/primitives';

/** What differs between the portals. */
export type Looks = {
  opens: (op: string, rights: Rights) => boolean;
  visibleReads: (description: Description, rights: Rights) => Read[];
  addressOf: (text: string, rights: Rights) => string | null;
  /** The page of a record that is known by its fields. */
  addressOfRecord?: (record: Record_, rights: Rights) => string | null;
  /** Whom to ask for a missing right. */
  ask: string;
  /** Stands below a part that holds what it names. */
  below?: (value: Record_) => ReactNode;
};

export type PageProps = {
  looks: Looks;
  title: string;
  description: Description;
  rights: Rights;
  parts: ReadonlyMap<string, Part>;
  online: boolean;
  onAct: (op: string) => void;
  /** Draws the rows of a list in place of its first part. */
  list?: (value: Record_) => ReactNode;
};

function shown(value: Value, rights: Rights, looks: Pick<Looks, 'addressOf' | 'addressOfRecord'>): ReactNode {
  if (value === null) return 'Not known';
  if (Array.isArray(value)) {
    return (
      <ol>
        {value.slice(0, MOST_SHOWN).map((item) => (
          <li key={JSON.stringify(item)}>{shown(item, rights, looks)}</li>
        ))}
        {value.length > MOST_SHOWN ? <li>{`${value.length - MOST_SHOWN} more are not drawn here.`}</li> : null}
      </ol>
    );
  }
  const amount = amountOf(value);
  if (amount !== null) return <Plain text={amount} />;
  if (typeof value === 'object') {
    const record = looks.addressOfRecord?.(value, rights) ?? null;
    return (
      <dl>
        {record && (
          <div>
            <dt>Page</dt>
            <dd>
              <Link to={record}>Open</Link>
            </dd>
          </div>
        )}
        {Object.entries(value).map(([name, member]) => (
          <div key={name}>
            <dt>{wordsOf(name)}</dt>
            <dd>{shown(member, rights, looks)}</dd>
          </div>
        ))}
      </dl>
    );
  }
  const text = readable(String(value)).slice(0, 2000);
  const to = looks.addressOf(text, rights);
  return to ? (
    <Link to={to}>
      <Plain text={text} />
    </Link>
  ) : (
    <Plain text={text} />
  );
}

const NO_LINKS: Pick<Looks, 'addressOf' | 'addressOfRecord'> = { addressOf: () => null };

/** What an action brought. It stands here until the sheet closes, and nowhere else: some of it is shown once. */
export function Brought({ value }: { value: Record_ | undefined }) {
  if (!value || Object.keys(value).length === 0) return null;
  return <section aria-label="What came back">{shown(value, new Set(), NO_LINKS)}</section>;
}

type BoxProps = { name: string; part: Part; rights: Rights; creates: string; looks: Looks };

/** Each part says in its own words why it is empty (PRT-012). */
const wordsFor = (name: string, part: Part, creates: string, ask: string): string =>
  sentence(part, part.state === 'empty' && part.why === 'nothing' ? `${name}: none. ${creates}` : creates, ask);

/** The records of which one can stand in this part, or the fields that name it. Both are kept in the address. */
function Named({ name, part }: { name: string; part: Extract<Part, { why: 'unnamed' }> }) {
  const { search } = useLocation();
  const { choices, typed } = part;
  const to = (chosen: Readonly<Record<string, string>>) =>
    `?${new URLSearchParams({ ...Object.fromEntries(new URLSearchParams(search)), ...chosen })}`;
  if (choices.length === 0) return typed.length > 0 ? <Typed name={name} typed={typed} to={to} /> : null;
  return (
    <ul>
      {choices.map((choice) => (
        <li key={JSON.stringify(choice)}>
          <Link to={to(choice)}>
            <Plain text={Object.values(choice).join(' · ')} />
          </Link>
        </li>
      ))}
    </ul>
  );
}

type TypedProps = {
  name: string;
  typed: readonly Input[];
  to: (chosen: Readonly<Record<string, string>>) => string;
};

function Typed({ name, typed, to }: TypedProps) {
  const go = useNavigate();
  const [values, setValues] = useState<Readonly<Record<string, string>>>({});
  const [faults, setFaults] = useState<Readonly<Record<string, string>>>({});
  const send = () => {
    const found = filled(typed, values).faults;
    setFaults(found);
    if (Object.keys(found).length === 0) go(to(values));
  };
  return (
    <Form name={`${name}: what to show`} onSend={send}>
      {typed.map((input) => {
        const shared = {
          label: wordsOf(input.name),
          value: values[input.name] ?? '',
          error: faults[input.name],
          onChange: (value: string) => setValues((all) => ({ ...all, [input.name]: value })),
        };
        return input.choices.length > 0 ? (
          <ChoiceField
            key={input.name}
            {...shared}
            choices={input.choices.map((c) => ({ value: c, label: wordsOf(c) }))}
          />
        ) : (
          <TextField key={input.name} {...shared} />
        );
      })}
      <Button type="submit" variant="soft">
        Show
      </Button>
    </Form>
  );
}

function PartBox({ name, part, rights, creates, looks }: BoxProps) {
  const value = part.state === 'ready' || part.state === 'stale' ? part.value : null;
  return (
    <Card>
      <PartFrame label={name}>
        <div data-state={part.state}>
          <h2>{name}</h2>
          {part.state === 'loading' && <p>{sentence(part, creates)}</p>}
          {part.state === 'loading' || part.state === 'ready' ? null : (
            <Empty title={wordsFor(name, part, creates, looks.ask)} />
          )}
          {part.state === 'empty' && part.why === 'unnamed' && <Named name={name} part={part} />}
          {value ? shown(value, rights, looks) : null}
          {value ? looks.below?.(value) : null}
          {part.state === 'ready' || part.state === 'stale' ? <p>{sentence(part, creates)}</p> : null}
        </div>
      </PartFrame>
    </Card>
  );
}

export function PageView({ title, description, rights, parts, online, onAct, list, looks }: PageProps) {
  const ready = [...parts.values()].every((part) => actionsAllowed(online, part));
  const values = [...parts.values()].flatMap((part) => (part.state === 'ready' ? [part.value] : []));
  return (
    <>
      <PageTitle title={title} sub={online ? '' : 'The connection is lost.'} />
      <ActRow>
        {description.acts
          .filter((act) => looks.opens(act.op, rights))
          .map((act) => {
            const open = openChangeOf(values, act.op);
            return open ? (
              <p key={act.label}>{`${act.label}: ${open}`}</p>
            ) : (
              <Button key={act.label} variant="soft" disabled={!ready} onClick={() => onAct(act.op)}>
                {act.label}
              </Button>
            );
          })}
      </ActRow>
      {description.reads
        .filter((read) => parts.has(read.part) || looks.visibleReads(description, rights).includes(read))
        .map((read, i) => {
          const part = parts.get(read.part);
          if (
            i === 0 &&
            list &&
            (part?.state === 'ready' || (part?.state === 'empty' && part.why !== 'area' && part.why !== 'unnamed'))
          ) {
            const rows = list(part.state === 'ready' ? part.value : {});
            // Where other parts stand below, the list keeps the size of a part.
            return description.reads.length > 1 ? (
              <PartFrame key={read.part} label={read.part}>
                {rows}
              </PartFrame>
            ) : (
              <div key={read.part}>{rows}</div>
            );
          }
          return (
            <PartBox
              key={read.part}
              name={read.part}
              part={parts.get(read.part) ?? { state: 'loading' }}
              rights={rights}
              creates={description.creates}
              looks={looks}
            />
          );
        })}
      {description.reads.length === 0 ? <Empty title={description.creates} /> : null}
    </>
  );
}
