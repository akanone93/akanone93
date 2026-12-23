/**
 * Money: amounts, balances, journals, proof, limits. Debit is always on the left, credit on
 * the right. Hatching marks money that has not finished moving. Amounts are minor units.
 */
import { useEffect, useRef, useState, type ReactNode } from 'react';
import { AlertTriangle, ArrowDownLeft, ArrowUpRight, CheckCircle2, Loader2 } from 'lucide-react';
import { cx } from './primitives';

/* ---- Amounts ------------------------------------------------------------------ */

const DIGITS: Record<string, number> = { JPY: 0, RWF: 0, UGX: 0, KWD: 3, TND: 3 };

/** Minor units to text: the fraction digits come from the currency, never from the caller. */
export function formatMinor(minor: number | bigint, currency: string, locale = 'en-GB') {
  const d = DIGITS[currency] ?? 2;
  const n = BigInt(minor);
  const neg = n < 0n;
  const abs = neg ? -n : n;
  const base = 10n ** BigInt(d);
  const whole = new Intl.NumberFormat(locale).format(abs / base);
  const part = d ? (abs % base).toString().padStart(d, '0') : '';
  return { sign: neg ? '−' : '', whole, part };
}

export type AmountSize = 'row' | 'tile' | 'hero';

/** One amount: code, whole units, and the smaller units one step quieter. */
export function Amount({ minor, currency, size = 'row', direction, strike, className }: { minor: number | bigint; currency: string; size?: AmountSize; direction?: 'in' | 'out'; strike?: boolean; className?: string }) {
  const { sign, whole, part } = formatMinor(minor, currency);
  const s = {
    row: ['text-sm', 'text-xs'],
    tile: ['text-[28px] font-light leading-9 sm:text-[32px] sm:leading-10', 'text-lg'],
    hero: ['text-[34px] font-light leading-[42px] sm:text-[54px] sm:leading-[64px]', 'text-xl sm:text-[28px]'],
  }[size];
  return (
    <span className={cx('tnum ltr inline-flex items-baseline gap-[0.35em] whitespace-nowrap text-mist-100', s[0], strike && 'line-through decoration-1 opacity-60', className)}>
      {direction && (
        <span className="self-center text-mist-400" aria-label={direction === 'in' ? 'Money in' : 'Money out'} role="img">
          {direction === 'in' ? <ArrowDownLeft size={14} /> : <ArrowUpRight size={14} />}
        </span>
      )}
      <span className={cx('text-mist-400', s[1])}>{currency}</span>
      <span>
        {sign}
        {whole}
        {part && <span className={size === 'row' ? 'text-mist-300' : cx('text-mist-400', s[1])}>.{part}</span>}
      </span>
    </span>
  );
}

/** What leaves and what arrives, with the rate and who earns the margin. */
export function Exchange({ from, to, rate, margin, validFor }: { from: { minor: number; currency: string }; to: { minor: number; currency: string }; rate: string; margin?: string; validFor?: string }) {
  return (
    <div className="grid grid-cols-1 gap-px bg-ink-750 sm:grid-cols-2">
      <div className="bg-ink-850 p-4">
        <div className="text-sm text-mist-300">Sent</div>
        <Amount {...from} size="tile" className="mt-2" />
      </div>
      <div className="bg-ink-850 p-4">
        <div className="text-sm text-mist-300">Received</div>
        <Amount {...to} size="tile" className="mt-2" />
      </div>
      <div className="tnum bg-ink-850 px-4 py-2.5 text-xs text-mist-400 sm:col-span-2">
        {rate}
        {margin && ` · margin ${margin}`}
        {validFor && ` · rate held for ${validFor}`}
      </div>
    </div>
  );
}

/* ---- Balance: available and held ------------------------------------------------ */

/** The balance as one bar: solid is available, hatched is held. */
export function BalanceBar({ available, held, currency, holds }: { available: number; held: number; currency: string; holds?: ReactNode }) {
  const total = Math.max(1, available + held);
  return (
    <div>
      <div className="flex flex-wrap items-end justify-between gap-x-8 gap-y-3">
        <div>
          <div className="text-sm text-mist-300">Available</div>
          <Amount minor={available} currency={currency} size="tile" className="mt-1" />
        </div>
        <div className="text-end">
          <div className="text-sm text-mist-300">Held</div>
          <Amount minor={held} currency={currency} className="mt-1 text-base" />
        </div>
      </div>
      <div className="mt-4 flex h-3 gap-[2px]" role="img" aria-label={`${Math.round((available / total) * 100)} percent of the balance is available, the rest is held`}>
        <span className="bg-accent" style={{ width: `${(available / total) * 100}%` }} />
        {held > 0 && <span className="hatch min-w-1 flex-1 rounded-r-[4px] bg-ink-750" />}
      </div>
      {holds && <div className="mt-3 text-xs leading-[18px] text-mist-400">{holds}</div>}
    </div>
  );
}

/* ---- Journal: the two sides of one posting --------------------------------------- */

export type JournalLine = { account: string; name: string; owner?: string; minor: number; note?: string };

function JournalSide({ title, lines, currency, total }: { title: string; lines: JournalLine[]; currency: string; total: number }) {
  return (
    <div className="flex min-w-0 flex-col bg-ink-850">
      <div className="flex h-10 items-center justify-between bg-ink-750 px-4 text-sm font-semibold text-mist-100">
        {title}
        <span className="text-xs font-normal text-mist-400">{lines.length === 1 ? '1 line' : `${lines.length} lines`}</span>
      </div>
      <ul className="flex-1 divide-y divide-ink-750">
        {lines.map((l, i) => (
          <li key={l.account + i} className="flex items-start gap-3 px-4 py-2.5">
            <span className="mt-px font-mono text-xs leading-5 text-mist-500">{l.account}</span>
            <span className="min-w-0 flex-1">
              <span className="block text-sm leading-5 text-mist-200">{l.name}</span>
              {(l.owner || l.note) && (
                <span className="block truncate text-[11px] text-mist-500">
                  {l.owner && <span className="font-mono">{l.owner}</span>}
                  {l.owner && l.note && ' · '}
                  {l.note}
                </span>
              )}
            </span>
            <Amount minor={l.minor} currency={currency} />
          </li>
        ))}
      </ul>
      <div className="flex items-baseline justify-between border-t border-ink-600 px-4 py-3">
        <span className="text-xs text-mist-400">Total</span>
        <Amount minor={total} currency={currency} className="font-medium" />
      </div>
    </div>
  );
}

/** One journal. The line of light under the totals appears only when both sides are equal. */
export function Journal({ debit, credit, currency }: { debit: JournalLine[]; credit: JournalLine[]; currency: string }) {
  const sum = (l: JournalLine[]) => l.reduce((a, x) => a + x.minor, 0);
  const d = sum(debit);
  const c = sum(credit);
  const equal = d === c;
  return (
    <figure aria-label={`Journal in ${currency}. Debit and credit are ${equal ? 'equal' : 'not equal'}.`}>
      <div className="grid grid-cols-1 gap-px bg-ink-750 sm:grid-cols-2">
        <JournalSide title="Debit" lines={debit} currency={currency} total={d} />
        <JournalSide title="Credit" lines={credit} currency={currency} total={c} />
      </div>
      <div className="relative">
        <div className="horizon">
          <span data-state={equal ? 'proven' : 'broken'} />
        </div>
      </div>
      <figcaption className={cx('flex items-center gap-2 bg-ink-850 px-4 py-2.5 text-xs', equal ? 'text-mist-400' : 'text-rose-200')}>
        {equal ? <CheckCircle2 size={14} className="text-emerald-400" aria-hidden /> : <AlertTriangle size={14} className="text-rose-500" aria-hidden />}
        {equal ? 'Both sides are equal.' : 'The sides are not equal. This journal cannot be posted.'}
      </figcaption>
    </figure>
  );
}

/* ---- Proof: do the books balance? -------------------------------------------------- */

export type ProofPart = { key: string; label: string; state: 'proven' | 'running' | 'broken' | 'waiting'; detail: string; onOpen?: () => void };

/**
 * The proof line: one still line of light across the page, one part per proof. Every part lit
 * means every book agrees. A difference breaks the line at its own place, with the amount in words.
 */
export function ProofLine({ parts, at, title }: { parts: ProofPart[]; at: string; title?: string }) {
  const broken = parts.filter((p) => p.state === 'broken');
  const running = parts.some((p) => p.state === 'running' || p.state === 'waiting');
  const all = !broken.length && !running;
  const [sweep, setSweep] = useState(false);
  const was = useRef(all);
  useEffect(() => {
    if (all && !was.current) {
      setSweep(true);
      const t = setTimeout(() => setSweep(false), 1200);
      was.current = all;
      return () => clearTimeout(t);
    }
    was.current = all;
  }, [all]);
  return (
    <section aria-label="Proof of the books" className="relative mb-6 bg-ink-850">
      {all && <span aria-hidden className="horizon-glow" />}
      <div className={cx('horizon', sweep && 'sweep')} aria-hidden>
        {parts.map((p) => (
          <span key={p.key} data-state={p.state} />
        ))}
      </div>
      {all && <span aria-hidden className="flare" style={{ left: '50%', top: 0, ['--flare-size' as string]: 0.5 }} />}
      <div className="relative flex flex-wrap items-baseline gap-x-4 gap-y-1 px-4 pb-1 pt-4">
        <h2 className={cx('text-base leading-6', broken.length ? 'text-rose-200' : 'text-mist-100')}>{title ?? (broken.length ? `${broken.length === 1 ? 'One difference' : `${broken.length} differences`} to explain` : all ? 'The books balance' : 'Checking the books')}</h2>
        <span className="tnum ms-auto text-xs text-mist-400">Checked {at}</span>
      </div>
      <ul className="relative grid grid-cols-1 sm:grid-cols-2 lg:auto-cols-fr lg:grid-flow-col lg:grid-cols-none">
        {parts.map((p) => {
          const icon = p.state === 'proven' ? <CheckCircle2 size={14} className="text-emerald-400" /> : p.state === 'broken' ? <AlertTriangle size={14} className="text-rose-500" /> : p.state === 'running' ? <Loader2 size={14} className="animate-spin text-mist-400" /> : <span className="mx-[3px] size-2 border border-mist-500" />;
          const word = { proven: 'Proven', broken: 'Difference', running: 'Checking', waiting: 'Waiting' }[p.state];
          return (
            <li key={p.key}>
              <button type="button" onClick={p.onOpen} disabled={!p.onOpen} className="flex w-full cursor-pointer items-start gap-2 px-4 pb-4 pt-2 text-start outline-none hover:bg-ink-800 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white disabled:cursor-default disabled:hover:bg-transparent">
                <span className="mt-0.5 shrink-0" aria-hidden>
                  {icon}
                </span>
                <span className="min-w-0">
                  <span className="block text-sm text-mist-200">{p.label}</span>
                  <span className={cx('tnum block text-xs leading-[18px]', p.state === 'broken' ? 'text-rose-300' : 'text-mist-400')}>
                    {word} · {p.detail}
                  </span>
                </span>
              </button>
            </li>
          );
        })}
      </ul>
    </section>
  );
}

/* ---- Limits -------------------------------------------------------------------------- */

export type LimitRow = { label: string; used: number; add?: number; limit: number; note?: string };

/** Limits side by side: used before, this payment, and what is left. */
export function LimitRows({ rows, currency }: { rows: LimitRow[]; currency: string }) {
  return (
    <ul className="space-y-4">
      {rows.map((r) => {
        const add = r.add ?? 0;
        const over = r.used + add > r.limit;
        const left = r.limit - r.used - add;
        const f = (m: number) => {
          const x = formatMinor(m, currency);
          return `${x.sign}${x.whole}`;
        };
        return (
          <li key={r.label}>
            <div className="flex items-baseline justify-between gap-3 text-sm">
              <span className="text-mist-300">{r.label}</span>
              <span className={cx('tnum text-xs', over ? 'text-rose-300' : 'text-mist-400')}>{over ? `${currency} ${f(-left)} over the limit` : `${currency} ${f(left)} left of ${f(r.limit)}`}</span>
            </div>
            <div className="mt-1.5 flex h-2 gap-[2px] bg-ink-750">
              <span className="bg-mist-500" style={{ width: `${Math.min(100, (r.used / r.limit) * 100)}%` }} />
              {add > 0 && <span className={cx('rounded-r-[4px]', over ? 'bg-rose-500' : 'bg-accent')} style={{ width: `${Math.max(1, Math.min(100 - (r.used / r.limit) * 100, (add / r.limit) * 100))}%` }} />}
            </div>
            {r.note && <div className="mt-1 text-[11px] text-mist-500">{r.note}</div>}
          </li>
        );
      })}
    </ul>
  );
}
