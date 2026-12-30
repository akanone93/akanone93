// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

// The TypeScript client reads and writes the sample that Rust and Dart read and write too.

import { expect, test } from 'bun:test';
import { readFileSync } from 'node:fs';
import {
  readWalletError,
  type WalletError,
  walletErrorCodes,
  walletErrors,
  writeWalletError,
} from '../gen/errors.ts';

interface Sample {
  valid: { name: string; answer: object; written?: object }[];
  refused: { name: string; answer: unknown }[];
}

const file = new URL('../sample/errors.json', import.meta.url);
const sample = JSON.parse(readFileSync(file, 'utf8')) as Sample;

function read(name: string): WalletError {
  const error = readWalletError(sample.valid.find((entry) => entry.name === name)?.answer);
  if (error === null) throw new Error(`not read: ${name}`);
  return error;
}

// Verifies: ARC-060, ARC-063.
test('every valid answer is read and written again', () => {
  expect(sample.valid.length).toBeGreaterThan(0);
  for (const { name, answer, written } of sample.valid) {
    expect(writeWalletError(read(name)), name).toEqual({ ...(written ?? answer) });
  }
});

// Verifies: ARC-060, ARC-063.
test('every malformed answer is refused', () => {
  expect(sample.refused.length).toBeGreaterThan(0);
  for (const { name, answer } of sample.refused) {
    expect(readWalletError(answer), name).toBeNull();
  }
});

// Verifies: ARC-063.
test('an unknown outcome names its movement', () => {
  const error = read('unknown outcome');
  expect(error.code).toBe(walletErrorCodes.connectors.OUTCOME_UNKNOWN);
  if (error.retry !== 'read_state') throw new Error('wrong advice');
  expect(error.movement_id).toStartWith('mov_');
});

// Verifies: ARC-063.
test('an unknown outcome outside a movement names its record', () => {
  const error = read('unknown outcome of a record');
  if (error.retry !== 'read_state') throw new Error('wrong advice');
  expect(error.record_id).toStartWith('crd_');
  expect(error.movement_id).toBeUndefined();
});

// Verifies: ARC-060.
test('a code that is not registered does not compile and is not taken for a known one', () => {
  const error = read('code and field of a later release');
  // @ts-expect-error The code is not registered.
  expect(error.code === 'WLT-9999').toBeFalse();
  // @ts-expect-error The reason is misspelled.
  expect(walletErrorCodes.general.NOT_FOUNDD).toBeUndefined();
  expect(error.code).toBeNull();
  expect(error.code_text).toBe('WLT-9999');
});

// Verifies: ARC-061.
test('a description of a text is no fallback', () => {
  expect(walletErrors.get('WLT-0012')?.fallback).toBeNull();
  expect(walletErrors.get('WLT-0004')?.fallback).toBe('This could not be found');
});
