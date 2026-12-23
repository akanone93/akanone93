/**
 * Asking the phone. In the browser of a company nothing is released: the sheet shows what the server has
 * written, the person compares it with the phone, and the phone answers. The browser learns the state only.
 */
import { useEffect, useState, type ReactNode } from 'react';
import { CheckCircle2, CircleSlash, Clock, ScanSearch, Smartphone, type LucideIcon } from 'lucide-react';
import { SidePanel } from './kit';
import { Button, cx } from './primitives';

export type PhoneState = 'open' | 'review' | 'partial' | 'granted' | 'used' | 'refused' | 'cancelled' | 'expired';

const SAYS: Record<PhoneState, { text: string; more?: string; icon: LucideIcon }> = {
  open: { text: 'Confirm on your phone', more: 'Compare receiver and amount there. Only what the phone shows counts.', icon: Smartphone },
  review: { text: 'This is being checked first', more: 'It can take some minutes. The question comes to your phone afterwards.', icon: ScanSearch },
  partial: { text: 'One more proof is needed', more: 'Your phone shows the ways that are possible.', icon: Smartphone },
  granted: { text: 'Confirmed', more: 'The request is being sent.', icon: Smartphone },
  used: { text: 'Done', icon: CheckCircle2 },
  refused: { text: 'Refused on the phone', more: 'Nothing was sent.', icon: CircleSlash },
  cancelled: { text: 'Withdrawn', more: 'Nothing was sent.', icon: CircleSlash },
  expired: { text: 'No answer came in time', more: 'Nothing was sent.', icon: Clock },
};
const HELP = ['Open the app. The question stands at the top.', 'Check that the phone has a connection.', 'A single payment can also be approved with the short code of the bank.'];

/** Seconds until `until`, counted only while somebody is waited for. */
function useLeft(until: number, on: boolean) {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (!on) return;
    setNow(Date.now());
    const t = setInterval(() => setNow(Date.now()), 500);
    return () => clearInterval(t);
  }, [on, until]);
  return Math.max(0, Math.round((until - now) / 1000));
}

/**
 * `children` is the content as the module wrote it, never the fields of the form. `answer` is what the module
 * said at the end; without it the sheet does not say that anything has happened.
 */
export function PhoneSheet({ open, title, company, children, facts, state, until, life, answer, helpAfter = 20, onCancel, onAgain, onClose, onNotMe }: { open: boolean; title: string; company: string; children: ReactNode; facts?: ReactNode; state: PhoneState; until: number; life: number; answer?: ReactNode; helpAfter?: number; onCancel: () => void; onAgain: () => void; onClose: () => void; onNotMe: () => void }) {
  const waits = state === 'open' || state === 'partial' || state === 'review';
  const left = useLeft(until, open && waits);
  const [help, setHelp] = useState(false);
  useEffect(() => setHelp(false), [open, state]);
  const s = SAYS[state];
  const known = state !== 'used' || answer != null;
  return (
    <SidePanel open={open} onOpenChange={(o) => { if (!o && state !== 'granted') (waits ? onCancel : onClose)(); }} title={title} description={`For ${company}`} width={480}>
      <div className="flex flex-col gap-6 p-6">
        <section>
          <h3 className="text-sm text-mist-300">This has to stand on your phone</h3>
          <div className="mt-3 border-s-2 border-accent bg-ink-750 px-5 py-4">{children}</div>
          {facts && <div className="mt-4">{facts}</div>}
        </section>
        <section className={cx('relative bg-ink-850 px-5 py-4', state === 'used' && known && 'edge-flare edge-flare-success')}>
          <div role="status" className="flex items-start gap-4">
            <s.icon size={24} strokeWidth={1.5} aria-hidden className={cx('mt-0.5 shrink-0', state === 'used' && known ? 'text-emerald-400' : waits || state === 'granted' ? 'text-accent' : 'text-mist-400')} />
            <span className="min-w-0 flex-1">
              <span className="block text-base text-mist-100">{known ? s.text : 'Not known yet'}</span>
              <span className="mt-0.5 block text-xs leading-[18px] text-mist-400">{state === 'used' ? answer ?? 'The answer of the bank is missing. The page asks again by itself.' : s.more}</span>
            </span>
            {(state === 'open' || state === 'partial') && (
              <span className="tnum shrink-0 text-end text-sm text-mist-300" aria-hidden>
                {Math.floor(left / 60)}:{String(left % 60).padStart(2, '0')}
                <span className="block text-xs text-mist-500">left</span>
              </span>
            )}
          </div>
          {(state === 'open' || state === 'partial') && (
            <div className="mt-4 h-[2px] bg-ink-600" aria-hidden>
              <div className="h-full bg-accent transition-[width] duration-500 ease-linear" style={{ width: `${Math.min(100, (left / life) * 100)}%` }} />
            </div>
          )}
          {state === 'granted' && <div className="leg-flow mt-4 h-[2px]" aria-hidden />}
        </section>
        {(state === 'open' || state === 'partial') && life - left >= helpAfter && (
          <section>
            <button type="button" aria-expanded={help} onClick={() => setHelp(!help)} className="cursor-pointer text-sm text-link outline-none hover:underline focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-white">No message on the phone?</button>
            {help && (
              <ol className="mt-3 list-decimal space-y-1.5 ps-5 text-sm leading-6 text-mist-300">
                {HELP.map((h) => <li key={h}>{h}</li>)}
              </ol>
            )}
          </section>
        )}
        <div className="flex flex-wrap gap-2">
          {waits && <Button variant="soft" onClick={onCancel}>Cancel</Button>}
          {state === 'expired' && <Button variant="primary" onClick={onAgain}>Ask again</Button>}
          {!waits && state !== 'granted' && <Button variant={state === 'expired' ? 'soft' : 'primary'} onClick={onClose} disabled={!known}>Close</Button>}
          {state === 'refused' && <Button variant="ghost" onClick={onNotMe}>That was not me</Button>}
        </div>
      </div>
    </SidePanel>
  );
}
