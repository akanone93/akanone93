// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { describe, expect, test } from 'bun:test';
import { complete } from '../app/workspace';
import { tamed } from '../text/Plain';
import { share } from '../viz/Chart';
import { held } from './LiveList';
import { typedMinor } from './SecondEntry';

describe('pure parts', () => {
  // Verifies: UIX-039.
  test('only an exact amount is read', () => {
    expect(typedMinor('12,000.00', 'ETB')).toBe(1_200_000n);
    expect(typedMinor('0.5', 'ETB')).toBe(50n);
    for (const bad of ['', '1.001', '-1', '1e3', '12,00', '1 000', 'x']) expect(typedMinor(bad, 'ETB')).toBeNull();
    expect(typedMinor('1', 'ZZZ')).toBeNull();
  });

  // Verifies: UIX-052.
  test('a part of a value is not a value', () => {
    const values = [{ kind: 'phone', pattern: /\+\d{12}/ }];
    expect(complete('+251910004471', values)).toBe('phone');
    expect(complete('+2519', values)).toBeNull();
    expect(complete('x +251910004471', values)).toBeNull();
  });

  // Verifies: UIX-043.
  test('signs that turn the direction are shown, not obeyed', () => {
    expect(tamed('a\u202eb\u2066c')).toBe('a⟨hidden direction sign⟩b⟨hidden direction sign⟩c');
  });

  // Verifies: UIX-046.
  test('rows keep their place; new ones are only counted', () => {
    const a = { id: 'a', text: 'a', value: '1' };
    const found = held(
      [a],
      [
        { ...a, id: 'b' },
        { ...a, value: '2' },
      ],
    );
    expect(found).toEqual({ rows: [{ ...a, value: '2' }], fresh: 1 });
  });

  // Verifies: UIX-066.
  test('bars are shares of the largest value', () => {
    expect([share(1n, 2n), share(0n, 0n), share(-1n, 2n)]).toEqual([50, 0, 0]);
  });
});
