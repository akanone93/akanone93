/**
 * Signing: how many people a step needs, in words, and the sheet on which one of them signs with a
 * security key. The sheet shows the complete content; what is not on it is not signed.
 */
import { useState, type ReactNode } from 'react';
import { CheckCircle2, Hourglass, KeyRound, ShieldCheck } from 'lucide-react';
import { Notice, SidePanel } from './kit';
import { Button, cx } from './primitives';
import { Digest } from './proof';

export type Need = 'reason' | 'one' | 'two' | 'look' | 'wait';

/** The class of an action as people understand it. The letters and numbers of the specification are never shown. */
export const NEED: Record<Need, { text: string; keys: number; look?: boolean; wait?: boolean }> = {
  reason: { text: 'A reason is enough', keys: 0 },
  one: { text: 'Needs your signature', keys: 1 },
  two: { text: 'Needs two people', keys: 2 },
  look: { text: 'Needs two people, one of them in the safety console', keys: 2, look: true },
  wait: { text: 'Needs two people, one of them in the safety console, then a waiting time', keys: 2, look: true, wait: true },
};

export function NeedNote({ need, className }: { need: Need; className?: string }) {
  const n = NEED[need];
  return (
    <span className={cx('inline-flex items-center gap-2 text-xs text-mist-400', className)}>
      <span className="inline-flex gap-0.5 text-mist-300" aria-hidden>
        {Array.from({ length: n.keys }, (_, i) => <KeyRound key={i} size={13} />)}
        {n.look && <ShieldCheck size={13} />}
        {n.wait && <Hourglass size={13} />}
      </span>
      {n.text}
    </span>
  );
}

export type SignResult = { ok: true; at: string } | { ok: false; why: string };

/** One signature. Nothing is signed by a click: the key has to be touched, and the key checks its owner. */
export function SignSheet({ open, onOpenChange, title, says, digest, effect, children, onSign, onObject }: { open: boolean; onOpenChange: (o: boolean) => void; title: string; says: string; digest: string; effect: ReactNode; children: ReactNode; onSign: () => Promise<SignResult>; onObject?: () => void }) {
  const [state, setState] = useState<'ready' | 'touch' | SignResult>('ready');
  const done = typeof state === 'object' && state.ok;
  const sign = async () => {
    setState('touch');
    setState(await onSign());
  };
  return (
    <SidePanel open={open} onOpenChange={(o) => { onOpenChange(o); if (!o) setState('ready'); }} title={title} description={says} width={520}>
      <div className="flex flex-col gap-6 p-6">
        <div>{children}</div>
        <div className="border-t border-ink-750 pt-4">
          <Digest value={digest} />
          <p className="mt-1 text-xs leading-[18px] text-mist-400">Every page that shows this change shows the same characters. If they differ, do not sign.</p>
        </div>
        <div className="text-sm leading-6 text-mist-300">{effect}</div>
        {typeof state === 'object' && !state.ok && <Notice kind="error" title="Not signed.">{state.why}</Notice>}
        {done ? (
          <div className="edge-flare edge-flare-success relative flex items-center gap-3 bg-ink-750 px-4 py-4 text-sm text-mist-100" role="status">
            <CheckCircle2 size={18} className="text-emerald-400" aria-hidden />
            <span className="tnum">Signed at {state.at}</span>
          </div>
        ) : (
          <div className="flex flex-wrap gap-2">
            <Button variant="primary" onClick={sign} busy={state === 'touch'} className="min-w-[220px] flex-1">
              {state === 'touch' ? 'Touch your key' : 'Sign with your key'}
              <KeyRound size={16} />
            </Button>
            {onObject && <Button variant="soft" onClick={onObject} disabled={state === 'touch'}>Object</Button>}
          </div>
        )}
      </div>
    </SidePanel>
  );
}
