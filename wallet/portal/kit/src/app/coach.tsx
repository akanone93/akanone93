// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
// The tour card both tours share: it dims the page around the step's targets,
// sits next to them, animates in on every step and takes focus, so the step's
// text is the one thing to read. On narrow screens it becomes a bottom sheet.
import { useCallback, useEffect, useLayoutEffect, useRef, useState, type ReactNode } from 'react';
import { AnimatePresence, motion } from 'framer-motion';
import { cx } from '../ui/primitives';

type Rect = { x: number; y: number; w: number; h: number };

function measureTargets(targets: string[]): Rect | null {
  const els = targets.flatMap((t) => Array.from(document.querySelectorAll<HTMLElement>(`[data-tour="${t}"]`))).filter((e) => e.offsetParent !== null || getComputedStyle(e).position === 'fixed');
  if (!els.length) return null;
  const rs = els.map((e) => e.getBoundingClientRect()).filter((r) => r.width > 0 && r.height > 0);
  if (!rs.length) return null;
  const x = Math.min(...rs.map((r) => r.left));
  const y = Math.min(...rs.map((r) => r.top));
  const w = Math.max(...rs.map((r) => r.right)) - x;
  const h = Math.max(...rs.map((r) => r.bottom)) - y;
  return { x: x - 8, y: y - 8, w: w + 16, h: h + 16 };
}

function useNarrow() {
  const [n, setN] = useState(() => typeof window !== 'undefined' && window.innerWidth < 720);
  useEffect(() => {
    const f = () => setN(window.innerWidth < 720);
    window.addEventListener('resize', f);
    return () => window.removeEventListener('resize', f);
  }, []);
  return n;
}

/** Follows the targets as the page moves, and scrolls them into view once per step. */
function useTargetRect(targets: string[], stepKey: string, top: number, scroll: boolean) {
  const [rect, setRect] = useState<Rect | null>(null);
  const scrolled = useRef(false);
  const measure = useCallback(() => {
    const r = measureTargets(targets);
    setRect((old) => (old && r && Math.abs(old.x - r.x) < 1 && Math.abs(old.y - r.y) < 1 && Math.abs(old.w - r.w) < 1 && Math.abs(old.h - r.h) < 1 ? old : r));
    if (r && scroll && !scrolled.current) {
      scrolled.current = true;
      const room = window.innerHeight - top;
      const absTop = r.y + window.scrollY;
      // Leave room for the card below the target when it fits; centre it otherwise.
      const want = r.h + 220 < room ? absTop - top - Math.max(16, (room - r.h - 220) / 2) : absTop - top - 12;
      if (Math.abs(want - window.scrollY) > 24) window.scrollTo({ top: Math.max(0, want), behavior: 'smooth' });
    }
  }, [targets, top, scroll]);
  useEffect(() => {
    scrolled.current = false;
    let raf = 0;
    let last = 0;
    const loop = (t: number) => {
      if (t - last > 100) {
        last = t;
        measure();
      }
      raf = requestAnimationFrame(loop);
    };
    const start = setTimeout(() => (raf = requestAnimationFrame(loop)), 180);
    return () => {
      clearTimeout(start);
      cancelAnimationFrame(raf);
    };
  }, [measure, stepKey]);
  return rect;
}

export type CoachProps = {
  targets: string[];
  stepKey: string;
  index: number;
  total: number;
  kicker?: string;
  title?: ReactNode;
  text: ReactNode;
  busy?: boolean;
  error?: string | null;
  /** Buttons under the text. The first focusable one gets focus on each step. */
  actions: ReactNode;
  /** Milliseconds until autoplay moves on; draws a filling bar. */
  autoMs?: number | null;
  /** Space taken at the top of the viewport (header and bars). */
  top?: number;
  onEscape?: () => void;
  scroll?: boolean;
  dim?: boolean;
  testId?: string;
};

export function Coach({ targets, stepKey, index, total, kicker, title, text, busy, error, actions, autoMs, top = 48, onEscape, scroll = true, dim = true, testId = 'coach' }: CoachProps) {
  const rect = useTargetRect(targets, stepKey, top, scroll);
  const narrow = useNarrow();
  const card = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState({ w: 400, h: 220 });

  useLayoutEffect(() => {
    if (!card.current) return;
    const ro = new ResizeObserver(([e]) => setSize({ w: e.contentRect.width, h: e.contentRect.height }));
    ro.observe(card.current);
    return () => ro.disconnect();
  }, []);

  // Take focus on every step, so the step is announced and Enter moves on.
  useEffect(() => {
    const t = setTimeout(() => {
      const el = card.current?.querySelector<HTMLElement>('[data-coach-primary]') ?? card.current?.querySelector<HTMLElement>('button:not([disabled])');
      el?.focus({ preventScroll: true });
    }, 120);
    return () => clearTimeout(t);
  }, [stepKey]);

  useEffect(() => {
    if (!onEscape) return;
    const f = (e: KeyboardEvent) => e.key === 'Escape' && onEscape();
    window.addEventListener('keydown', f);
    return () => window.removeEventListener('keydown', f);
  }, [onEscape]);

  const vw = typeof window !== 'undefined' ? window.innerWidth : 1280;
  const vh = typeof window !== 'undefined' ? window.innerHeight : 800;
  const W = Math.min(420, vw - 32);
  let pos: { left: number; top: number } = { left: (vw - W) / 2, top: Math.max(top + 16, vh / 2 - size.h / 2) };
  if (!narrow && rect) {
    const gap = 18;
    const below = vh - (rect.y + rect.h);
    const above = rect.y - top;
    const right = vw - (rect.x + rect.w);
    const left = rect.x;
    const clampX = (x: number) => Math.max(16, Math.min(vw - W - 16, x));
    const clampY = (y: number) => Math.max(top + 12, Math.min(vh - size.h - 16, y));
    if (below >= size.h + gap + 12) pos = { left: clampX(rect.x + rect.w / 2 - W / 2), top: rect.y + rect.h + gap };
    else if (right >= W + gap + 12) pos = { left: rect.x + rect.w + gap, top: clampY(rect.y + rect.h / 2 - size.h / 2) };
    else if (left >= W + gap + 12) pos = { left: rect.x - W - gap, top: clampY(rect.y + rect.h / 2 - size.h / 2) };
    else if (above >= size.h + gap + 12) pos = { left: clampX(rect.x + rect.w / 2 - W / 2), top: rect.y - size.h - gap };
    else pos = { left: clampX(rect.x + rect.w - W - 16), top: clampY(rect.y + rect.h - size.h - 16) };
  }

  return (
    <>
      {rect && (
        <motion.div
          className="pointer-events-none fixed z-[70] outline-2 outline-accent"
          initial={{ opacity: 0 }}
          animate={{ opacity: 1, left: rect.x, top: rect.y, width: rect.w, height: rect.h }}
          transition={{ type: 'spring', stiffness: 260, damping: 32, opacity: { duration: 0.3 } }}
          style={{ boxShadow: dim ? '0 0 0 200vmax rgba(10,10,10,0.68), 0 0 40px 4px rgba(69,137,255,0.35)' : '0 0 40px 4px rgba(69,137,255,0.35)', outlineStyle: 'solid' }}
          data-testid="spotlight"
        >
          <span aria-hidden className="flare flare-live" style={{ left: '100%', top: 0, ['--flare-size' as string]: 0.6 }} />
        </motion.div>
      )}
      {!rect && dim && <div className="pointer-events-none fixed inset-0 z-[70] bg-ink-950/60" />}
      <div
        ref={card}
        role="dialog"
        aria-modal="false"
        aria-labelledby={`${testId}-text`}
        className={cx('fixed z-[80]', narrow ? 'inset-x-0 bottom-0' : '')}
        style={narrow ? undefined : { left: pos.left, top: pos.top, width: W, transition: 'left 380ms var(--ease-expressive), top 380ms var(--ease-expressive)' }}
        data-testid={testId}
      >
        <AnimatePresence mode="wait">
          <motion.div
            key={stepKey}
            initial={{ opacity: 0, y: 14, scale: 0.97 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: -8, scale: 0.98 }}
            transition={{ duration: 0.28, ease: [0.4, 0.14, 0.3, 1] }}
            className="coach-card edge-flare relative overflow-hidden border border-accent/60 bg-ink-850 shadow-[0_12px_48px_rgba(0,0,0,0.7),0_0_0_1px_rgba(69,137,255,0.25)]"
          >
            <span aria-hidden className="absolute inset-y-0 left-0 w-1 bg-accent" />
            <div className="px-5 pb-4 pl-6 pt-4">
              <div className="flex items-center gap-3 text-xs text-mist-400">
                {kicker && <span className="font-semibold uppercase tracking-[0.6px] text-blue-300">{kicker}</span>}
                <span className="tnum" aria-label={`Step ${index + 1} of ${total}`}>
                  Step {index + 1} of {total}
                </span>
                {busy && (
                  <span className="flex items-center gap-1.5 text-mist-300">
                    <span className="size-1.5 animate-pulse rounded-full bg-accent" /> Running
                  </span>
                )}
              </div>
              {title && <div className="mt-2 text-lg font-semibold leading-6 text-mist-100">{title}</div>}
              <div id={`${testId}-text`} className={cx('text-[17px] leading-6 text-mist-100', title ? 'mt-1 text-mist-200' : 'mt-2')} data-testid="tour-text" aria-live="polite">
                {text}
              </div>
              {error && <div className="mt-2 text-sm text-rose-300">{error}</div>}
              <div className="mt-4 flex flex-wrap items-center gap-2">{actions}</div>
            </div>
            <div className="flex gap-0.5 px-6 pb-3" aria-hidden>
              {Array.from({ length: total }, (_, j) => (
                <span key={j} className={cx('h-[3px] flex-1 transition-colors', j < index ? 'bg-accent' : j === index ? 'bg-blue-300' : 'bg-ink-700')} />
              ))}
            </div>
            {autoMs != null && autoMs > 0 && !busy && (
              <motion.span
                key={`auto-${stepKey}`}
                aria-hidden
                className="absolute bottom-0 left-0 h-[2px] bg-mist-300/70"
                initial={{ width: '0%' }}
                animate={{ width: '100%' }}
                transition={{ duration: autoMs / 1000, ease: 'linear' }}
              />
            )}
          </motion.div>
        </AnimatePresence>
      </div>
    </>
  );
}

/** The buttons inside the card. */
export function CoachButton({ children, onClick, primary, disabled, testId, label }: { children: ReactNode; onClick: () => void; primary?: boolean; disabled?: boolean; testId?: string; label?: string }) {
  return (
    <button
      onClick={onClick}
      disabled={disabled}
      data-testid={testId}
      aria-label={label}
      title={label}
      {...(primary ? { 'data-coach-primary': '' } : {})}
      className={cx(
        'inline-flex h-10 cursor-pointer items-center gap-2 px-4 text-sm outline-none transition-colors focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white disabled:cursor-not-allowed disabled:opacity-40',
        primary ? 'bg-accent-strong text-white hover:bg-[#0050e6]' : 'text-mist-200 shadow-[inset_0_0_0_1px_#6f6f6f] hover:bg-ink-750 hover:text-white',
      )}
    >
      {children}
    </button>
  );
}
