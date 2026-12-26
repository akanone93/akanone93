// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** Draws any described page. Every text of a customer is drawn as text, never as markup. */
import { ActRow, PartFrame } from '@wallet/portal-kit/forms/Fields';
import { Plain } from '@wallet/portal-kit/text';
import { PageTitle } from '@wallet/portal-kit/ui/patterns';
import { Button, Card, Empty } from '@wallet/portal-kit/ui/primitives';
import type { ReactNode } from 'react';
import { Link } from 'react-router';
import { whoSigns } from './action';
import type { Description } from './describe';
import { opens, visibleReads } from './engine';
import { addressOf, type Rights } from './guard';
import { actionsAllowed, type Part, sentence } from './parts';
import type { Record_, Value } from './wire';
import { wordsOf } from './words';

export type PageProps = {
  title: string;
  description: Description;
  rights: Rights;
  parts: ReadonlyMap<string, Part>;
  online: boolean;
  onAct: (op: string) => void;
  /** Draws the rows of a list in place of its first part. */
  list?: (value: Record_) => ReactNode;
};

function shown(value: Value, rights: Rights): ReactNode {
  if (value === null) return 'Not known';
  if (Array.isArray(value)) {
    return (
      <ol>
        {value.map((item) => (
          <li key={JSON.stringify(item)}>{shown(item, rights)}</li>
        ))}
      </ol>
    );
  }
  if (typeof value === 'object') {
    return (
      <dl>
        {Object.entries(value).map(([name, member]) => (
          <div key={name}>
            <dt>{name}</dt>
            <dd>{shown(member, rights)}</dd>
          </div>
        ))}
      </dl>
    );
  }
  const text = String(value);
  const to = addressOf(text, rights);
  return to ? (
    <Link to={to}>
      <Plain text={text} />
    </Link>
  ) : (
    <Plain text={text} />
  );
}

/** Which roles can still sign, and whether one is signed in, before the first signature (PRT-043). */
function Signers({ change }: { change: Value }) {
  if (typeof change !== 'object' || change === null || Array.isArray(change)) return null;
  const { signerRoleCodes: roles, signerSignedIn: present } = change;
  if (!Array.isArray(roles) || roles.length === 0) return null;
  return <p>{whoSigns(roles.map(String).map(wordsOf), typeof present === 'boolean' ? present : null)}</p>;
}

function PartBox({ name, part, rights, creates }: { name: string; part: Part; rights: Rights; creates: string }) {
  const value = part.state === 'ready' || part.state === 'stale' ? part.value : null;
  return (
    <Card>
      <PartFrame label={name}>
        <div data-state={part.state}>
          <h2>{name}</h2>
          {part.state === 'loading' || part.state === 'ready' ? null : <Empty title={sentence(part, creates)} />}
          {value ? shown(value, rights) : null}
          {value?.change ? <Signers change={value.change} /> : null}
          {part.state === 'ready' || part.state === 'stale' ? <p>{sentence(part, creates)}</p> : null}
        </div>
      </PartFrame>
    </Card>
  );
}

export function PageView({ title, description, rights, parts, online, onAct, list }: PageProps) {
  const ready = [...parts.values()].every((part) => actionsAllowed(online, part));
  return (
    <>
      <PageTitle title={title} sub={online ? '' : 'The connection is lost.'} />
      <ActRow>
        {description.acts
          .filter((act) => opens(act.op, rights))
          .map((act) => (
            <Button key={act.label} variant="soft" disabled={!ready} onClick={() => onAct(act.op)}>
              {act.label}
            </Button>
          ))}
      </ActRow>
      {description.reads
        .filter((read) => parts.has(read.part) || visibleReads(description, rights).includes(read))
        .map((read, i) => {
          const part = parts.get(read.part);
          if (i === 0 && list && (part?.state === 'ready' || (part?.state === 'empty' && part.why !== 'area'))) {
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
            />
          );
        })}
      {description.reads.length === 0 ? <Empty title={description.creates} /> : null}
    </>
  );
}
