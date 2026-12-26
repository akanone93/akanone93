// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { describe, expect, test } from 'bun:test';
import { renderToStaticMarkup as html } from 'react-dom/server';
import { readModule, readWords, wordFaults } from '../../tools/words.ts';
import { StateTag, stateWord } from './StateTag';
import { ActorSign, DirectionSign } from './signs';

describe('words of the states', () => {
  // Verifies: UIX-013.
  test('every state of the module files has one word and every word a state', () => {
    expect(wordFaults()).toEqual([]);
  });

  // Verifies: UIX-013.
  // Example: UIX-013/a.
  test('a state without a word fails the check and is shown as not known in gray', () => {
    const added = (file: string) =>
      file === 'movement' ? readModule(file).replace('| `received` |', '| `parked` |') : readModule(file);
    expect(wordFaults(readWords(), added)).toContain('movement: the state parked has no word');
    const out = html(<StateTag entity="movement" state="parked" />);
    expect(out).toContain('Not known');
    expect(out).toContain('bg-ink-750');
    expect(out).not.toContain('parked');
  });

  // Verifies: UIX-013.
  test.each([
    ['movement', 'toString'],
    ['movement', '__proto__'],
    ['nothing', 'completed'],
    ['constructor', 'name'],
  ])('%s.%s has no word', (entity, code) => {
    expect(stateWord(entity, code)).toBeNull();
  });

  // Verifies: UIX-012.
  test('every sign has its word beside it, also when the eye does not see it', () => {
    for (const actor of ['customer', 'staff', 'software', 'look'] as const) {
      expect(html(<ActorSign actor={actor} hideWord />)).toContain('sr-only');
      expect(html(<ActorSign actor={actor} />).replace(/<[^>]+>/g, '')).not.toBe('');
    }
    expect(html(<DirectionSign direction="in" hideWord />)).toContain('Money in');
    expect(html(<StateTag entity="movement" state="completed" />)).toContain('Done');
  });
});
