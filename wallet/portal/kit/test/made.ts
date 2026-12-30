// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** Makes an answer with every field of a message, always the same one, for the tests of the pages. */
import type { Record_, Value, Wire } from '../src/engine/wire';

const ID = '01m8qedc00e008000000000001';
const WORDS: Readonly<Record<string, string>> = {
  instant: '2026-12-01T09:30:00.000Z',
  'business date': '2026-12-01',
  'calendar date': '2026-12-01',
  uuid: '00000000-0000-4000-8000-000000000001',
  hash: 'ab'.repeat(32),
  base64: 'c2FtcGxl',
  language: 'en',
  country: 'XX',
  currency: 'XXA',
  decimal: '1.5',
  duration: '3600s',
  code: 'sample_code',
  token: '',
  masked: 'Sa* Per*',
  personal: 'Sample Person',
  'personal text': 'A sample text of a person',
  entity: `pty_${ID}`,
};
const DEEPEST = 6;

export function maker(wire: Wire, rows = 3) {
  function one(type: string, rule: string, deep: number): Value | undefined {
    if (type === 'string') return /^[a-z]{3}_$/.test(rule) ? `${rule}${ID}` : (WORDS[rule] ?? 'Sample');
    if (type === 'bytes') return 'c2FtcGxl';
    if (type === 'bool') return true;
    if (/^u?int32$/.test(type)) return 3;
    if (/^u?int64$/.test(type)) return '125000';
    if (type === 'google.protobuf.Timestamp') return WORDS.instant;
    if (type === 'google.protobuf.Duration') return WORDS.duration;
    if (type.startsWith('map<')) return {};
    const states = wire.statesOf(type).filter((s) => !s.endsWith('_UNSPECIFIED'));
    if (states.length > 0) return states[0];
    return deep < DEEPEST ? message(type, deep + 1) : undefined;
  }
  function message(name: string, deep = 0): Record_ {
    const out: Record_ = {};
    for (const [field, { type, repeated, rule }] of wire.fieldsOf(name) ?? []) {
      if (rule === 'token' && /[pP]ageToken$/.test(field)) continue;
      const value = one(type, rule, deep);
      if (value !== undefined) out[field] = repeated ? Array<Value>(deep === 0 ? rows : 1).fill(value) : value;
    }
    return out;
  }
  return message;
}
