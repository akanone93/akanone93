// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** Asking the phone. The browser releases nothing: it shows what the module wrote and what the module says. */
import { Dialog } from '@base-ui/react/dialog';
import { type ReactNode, useEffect, useState } from 'react';
import { en } from '../messages/en';
import { Plain } from '../text/Plain';
import { Button } from '../ui/primitives';

export type PhoneState = 'open' | 'review' | 'partial' | 'granted' | 'used' | 'refused' | 'cancelled' | 'expired';

export type PhoneSheetProps = {
  open: boolean;
  title: string;
  company: string;
  /** The content as the module wrote it, never the fields of a form. */
  content: { amount: string; receiver: string; account: string };
  facts?: ReactNode;
  state: PhoneState;
  /** The question is under way and not yet known to the module: the sheet does not close. */
  sending: boolean;
  until: number;
  /** What the module said at the end; without it nothing is shown as done. */
  answer: string | null;
  helpAfter?: number;
  onCancel: () => void;
  onAgain: () => void;
  onClose: () => void;
  onNotMe: () => void;
};

const WAITS: readonly PhoneState[] = ['open', 'review', 'partial'];

function useSeconds(on: boolean): number {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (!on) return;
    setNow(Date.now());
    const timer = setInterval(() => setNow(Date.now()), 500);
    return () => clearInterval(timer);
  }, [on]);
  return now;
}

function Status({ state, answer, until }: Pick<PhoneSheetProps, 'state' | 'answer' | 'until'>) {
  const counting = state === 'open' || state === 'partial';
  const left = Math.max(0, Math.round((until - useSeconds(counting)) / 1000));
  const missing = state === 'used' && answer === null;
  const [text, more] = en.phone[missing ? 'unknown' : state];
  return (
    <section className="flex items-start gap-4 bg-ink-900 px-5 py-4">
      <div role="status" className="min-w-0 flex-1">
        <p className="text-base text-mist-100">{text}</p>
        <p className="text-xs leading-[18px] text-mist-400">
          {state === 'used' && answer !== null ? <Plain text={answer} /> : more}
        </p>
      </div>
      {counting && (
        <p aria-hidden data-part="left" className="tnum shrink-0 text-end text-sm text-mist-300">
          {Math.floor(left / 60)}:{String(left % 60).padStart(2, '0')}
          <span className="block text-xs text-mist-400">{en.phone.left}</span>
        </p>
      )}
    </section>
  );
}

function Help({ after }: { after: number }) {
  const [due, setDue] = useState(false);
  const [shown, setShown] = useState(false);
  useEffect(() => {
    const timer = setTimeout(() => setDue(true), after * 1000);
    return () => clearTimeout(timer);
  }, [after]);
  if (!due) return null;
  return (
    <div>
      <button
        type="button"
        aria-expanded={shown}
        onClick={() => setShown(!shown)}
        className="min-h-8 text-sm text-link"
      >
        {en.phone.help}
      </button>
      {shown && (
        <ol className="list-decimal space-y-1 ps-5 text-sm text-mist-300">
          {en.phone.steps.map((step) => (
            <li key={step}>{step}</li>
          ))}
        </ol>
      )}
    </div>
  );
}

function Actions({ state, answer, sending, onCancel, onAgain, onClose, onNotMe }: PhoneSheetProps) {
  const waits = WAITS.includes(state);
  const done = !waits && state !== 'granted' && !(state === 'used' && answer === null);
  return (
    <div className="flex flex-wrap gap-2">
      {waits && (
        <Button variant="soft" onClick={onCancel} disabled={sending}>
          {en.phone.cancel}
        </Button>
      )}
      {state === 'expired' && (
        <Button variant="primary" onClick={onAgain}>
          {en.phone.again}
        </Button>
      )}
      {done && (
        <Button variant="soft" onClick={onClose}>
          {en.phone.close}
        </Button>
      )}
      {state === 'refused' && (
        <Button variant="ghost" onClick={onNotMe}>
          {en.phone.notMe}
        </Button>
      )}
    </div>
  );
}

/** Closing in any way while the question is open withdraws the question. */
export function PhoneSheet(props: PhoneSheetProps) {
  const { open, title, company, content, facts, state, sending, helpAfter = 20 } = props;
  const leave = () => {
    if (sending || state === 'granted') return;
    if (WAITS.includes(state)) props.onCancel();
    else props.onClose();
  };
  return (
    <Dialog.Root open={open} onOpenChange={(o) => !o && leave()}>
      <Dialog.Portal>
        <Dialog.Backdrop className="fixed inset-0 bg-black/60" />
        <Dialog.Popup className="fixed inset-y-0 end-0 flex w-full max-w-[480px] flex-col gap-5 overflow-y-auto bg-ink-850 p-6">
          <Dialog.Title className="text-lg text-mist-100">{title}</Dialog.Title>
          <Dialog.Description className="text-xs text-mist-400">{en.phone.for(company)}</Dialog.Description>
          <section>
            <h3 className="text-sm text-mist-300">{en.phone.heading}</h3>
            <div data-part="written" className="mt-3 border-s-2 border-accent bg-ink-750 px-5 py-4">
              <p className="tnum text-2xl text-mist-100">
                <Plain text={content.amount} />
              </p>
              <p className="text-lg text-mist-100">
                <Plain text={content.receiver} />
              </p>
              <p className="text-sm text-mist-300">
                <Plain text={content.account} />
              </p>
            </div>
            {facts}
          </section>
          <Status state={state} answer={props.answer} until={props.until} />
          {(state === 'open' || state === 'partial') && <Help after={helpAfter} />}
          <Actions {...props} />
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
