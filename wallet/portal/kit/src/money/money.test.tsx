// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { describe, expect, test } from 'bun:test';
import { renderToStaticMarkup as html } from 'react-dom/server';
import { Amount } from './Amount';
import { BalanceBar } from './BalanceBar';
import { Figure } from './Figure';
import { decimals, moneyText, shortText, units } from './format';
import { Journal } from './Journal';
import { LimitRows } from './Limits';
import { Masked } from './Masked';
import { ProofLine } from './ProofLine';
import { type ProofPart, shownState } from './proof';

const etb = (minor: bigint | number | string) => ({ minor, currency: 'ETB' });

/** A fixed stream of whole numbers, so that every run checks the same ones. */
function numbers(count: number): bigint[] {
  let state = 0x9e3779b97f4a7c15n;
  return Array.from({ length: count }, (_, i) => {
    state = (state * 6364136223846793005n + 1442695040888963407n) % 2n ** 64n;
    const n = state >> BigInt(i % 60);
    return i % 2 ? -n : n;
  });
}

describe('amounts', () => {
  // Verifies: UIX-014.
  test('every amount keeps every unit and every decimal of its currency', () => {
    for (const currency of ['ETB', 'JPY', 'KWD']) {
      const d = decimals(currency) ?? -1;
      for (const n of [0n, 1n, -1n, ...numbers(2000)]) {
        const text = moneyText({ minor: n, currency }) ?? '';
        const digits = text.replace(/[^0-9]/g, '');
        expect(BigInt(digits) * (text.startsWith('−') ? -1n : 1n)).toBe(n);
        expect(text.split('.')[1]?.length ?? 0).toBe(d);
      }
    }
  });

  // Verifies: UIX-014.
  test.each([1.5, Number.NaN, 2 ** 53, '1e3', '1.00', '', ' 1', null, undefined])('%p is not an amount', (minor) => {
    expect(units(minor)).toBeNull();
    expect(html(<Amount money={{ minor: minor as number, currency: 'ETB' }} />)).toContain('Not known');
  });

  // Verifies: UIX-014.
  test('a code that is no currency is refused', () => {
    expect(moneyText({ minor: 1n, currency: 'ZZZ' })).toBeNull();
    expect(moneyText({ minor: 1n, currency: 'etb' })).toBeNull();
  });

  // Verifies: UIX-014.
  test('a shortened figure is never rounded up and offers the exact one', () => {
    expect(shortText(etb(187_999_999_999n))).toBe('ETB 1.87bn');
    const out = html(<Figure label="Held" asOf="14:10" value={etb(187_999_999_999n)} short />);
    expect(out).toContain('aria-expanded="false"');
    expect(out).toContain('ETB 1.87bn');
  });

  // Verifies: UIX-015.
  test('a missing value is not known with its last time, never zero or empty', () => {
    for (const out of [
      html(<Amount money={null} last={{ at: '13:52', value: '412' }} />),
      html(<Figure label="Waiting" asOf="14:10" value={null} last={{ at: '13:52', value: '412' }} />),
    ]) {
      expect(out).toContain('Not known, last value 13:52: 412');
      expect(out).not.toContain('>0<');
    }
    const bar = html(<BalanceBar available={etb(1n)} held={null} />);
    expect(bar).toContain('Not known');
    expect(bar).not.toContain('role="img"');
    const limits = html(<LimitRows currency="ETB" rows={[{ id: 'y', label: 'Year', used: null, limit: 5 }]} />);
    expect(limits).toContain('Not known');
    expect(limits).not.toContain('left of');
  });

  // Verifies: UIX-016.
  test('a figure says what it counts and as of when, and opens records only with the right', () => {
    const out = html(<Figure label="Payments today" asOf="14:10" value={418204} />);
    expect(out).toContain('Payments today');
    expect(out).toContain('As of 14:10');
    expect(out).not.toContain('Open the records');
    expect(html(<Figure label="x" asOf="1" value={1} onOpen={() => {}} />)).toContain('Open the records');
  });

  // Verifies: UIX-011.
  // Example: UIX-011/a.
  test('available is solid, held is hatched, both are named', () => {
    const out = html(<BalanceBar available={etb(380000n)} held={etb(120000n)} />);
    expect(out).toContain('data-part="solid" class="bg-accent" style="width:76%"');
    expect(out).toMatch(/data-part="hatched" class="hatch [^"]*" style="width:24%"/);
    expect(out).toContain('Available ETB 3,800.00, Held ETB 1,200.00');
  });

  // Verifies: UIX-011.
  test('expected money and an open outcome are hatched and named too', () => {
    const out = html(<BalanceBar available={etb(1n)} held={etb(1n)} expected={etb(1n)} open={etb(1n)} />);
    expect(out.match(/data-part="hatched"/g)).toHaveLength(3);
    expect(out).toContain('Expected');
    expect(out).toContain('Outcome open');
  });

  // Verifies: UIX-017.
  test('money in and out differ by fill and word, not by green and red', () => {
    for (const direction of ['in', 'out'] as const) {
      const out = html(<Amount money={etb(5n)} direction={direction} />);
      expect(out).toContain(`data-direction="${direction}"`);
      expect(out).toContain(direction === 'in' ? 'Money in' : 'Money out');
      expect(out).not.toMatch(/emerald|rose|green|red-/);
    }
  });

  test('a masked value refuses a text that is not masked', () => {
    expect(html(<Masked label="Phone" masked="0911223344" />)).not.toContain('0911223344');
  });
});

const part = (over: Partial<ProofPart>): ProofPart => ({
  key: over.label ?? 'a',
  label: 'Ledger',
  state: 'proven',
  provenAt: 1000,
  provenText: '13:00',
  interval: 500,
  ...over,
});

describe('light means proven', () => {
  // Verifies: UIX-010.
  test.each([
    [part({}), 1500, 'proven'],
    [part({}), 1501, 'stale'],
    [part({ provenAt: undefined }), 1000, 'stale'],
    [part({ provenAt: Number.NaN }), 1000, 'stale'],
    [part({ provenAt: 9000 }), 1000, 'stale'],
    [part({ state: 'broken' }), 1000, 'broken'],
  ])('%p at %p is %s', (p, now, shown) => {
    expect(shownState(p, now)).toBe(shown as ReturnType<typeof shownState>);
  });

  // Verifies: UIX-010.
  // Example: UIX-010/a.
  test('a difference breaks the line at its place, names the amount and puts out the flare', () => {
    const parts = [part({}), part({ label: 'Networks', state: 'broken', difference: 'ETB 12,000.00', onOpen() {} })];
    const out = html(<ProofLine parts={parts} checked="14:10" now={1200} />);
    expect(out).toContain('data-state="broken"');
    expect(out).toContain('ETB 12,000.00 difference');
    expect(out).not.toContain('flare');
    expect(out).not.toContain('horizon-glow');
  });

  // Verifies: UIX-010.
  // Example: UIX-010/b.
  test('an old proof is dashed with its time and no light', () => {
    const out = html(<ProofLine parts={[part({ label: 'Networks' })]} checked="14:10" now={9000} />);
    expect(out).toContain('Not known, last proven 13:00');
    expect(out).toContain('data-state="expected"');
    expect(out).not.toContain('data-state="proven"');
    expect(out).not.toContain('flare');
  });

  // Verifies: UIX-010.
  test('no parts prove nothing', () => {
    expect(html(<ProofLine parts={[]} checked="1" now={1} />)).not.toContain('flare');
  });

  // Verifies: UIX-012.
  test('a journal shows light only for two known, equal sides, and says which', () => {
    const line = (minor: number | string) => [{ id: 'a', account: '1', name: 'A', minor }];
    const side = (d: number | string, c: number) => html(<Journal currency="ETB" debit={line(d)} credit={line(c)} />);
    expect(side(5, 5)).toContain('data-state="proven"');
    expect(side(5, 6)).toContain('data-state="broken"');
    expect(side('x', 0)).not.toContain('data-state="proven"');
    expect(html(<Journal currency="ETB" debit={[]} credit={[]} />)).not.toContain('data-state="proven"');
  });
});
