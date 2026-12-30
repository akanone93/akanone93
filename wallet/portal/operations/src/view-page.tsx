// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** The described pages as the operations portal draws them. */
import { PageView as KitPage, type Looks, type PageProps } from '@wallet/portal-kit/pages/PageView';
import { whoSigns } from './action';
import { opens, visibleReads } from './engine';
import { addressOf, addressOfRecord } from './guard';
import type { Record_, Value } from './wire';
import { wordsOf } from './words';

/** Which roles can still sign, and whether one is signed in, before the first signature (PRT-043). */
function Signers({ change }: { change: Value }) {
  if (typeof change !== 'object' || change === null || Array.isArray(change)) return null;
  const { signerRoleCodes: roles, signerSignedIn: present } = change;
  if (!Array.isArray(roles) || roles.length === 0) return null;
  return <p>{whoSigns(roles.map(String).map(wordsOf), typeof present === 'boolean' ? present : null)}</p>;
}

const LOOKS: Looks = {
  opens,
  visibleReads,
  addressOf,
  addressOfRecord,
  ask: 'Ask your head of unit.',
  below: (value: Record_) => (value.change ? <Signers change={value.change} /> : null),
};

export const PageView = (props: Omit<PageProps, 'looks'>) => <KitPage looks={LOOKS} {...props} />;
