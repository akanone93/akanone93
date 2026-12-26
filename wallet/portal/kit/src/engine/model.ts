// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** The shapes of the generated register and client tables. */

export type Card = {
  id: string;
  title: string;
  file: string;
  addresses: readonly string[];
  layout: string;
  who: 'nobody' | 'signedIn' | 'right';
  rights: readonly string[];
  all: boolean;
  calls: readonly { op: string; cls?: string }[];
};
export type Field = { type: string; repeated: boolean; optional: boolean; rule: string };
export type Operation = {
  input: string;
  output: string;
  service: string;
  approval: string;
  effect: string;
  rights: readonly string[];
};
