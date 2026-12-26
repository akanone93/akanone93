// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** The sheet on which a person signs with a security key. What is not on it is not signed. */
import { Dialog } from '@base-ui/react/dialog';
import { KeyRound } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import type { Send } from '../act/once';
import { en } from '../messages/en';
import { Button } from '../ui/primitives';
import type { Evidence } from './key';
import { differing, type Signable, signable } from './rows';
import { type Naming, SignBody } from './SignBody';
import { type Keys, useSigning } from './useSigning';

export type SignSheetProps = Naming & {
  open: boolean;
  onClose: () => void;
  /** A title that the page makes from kind and subject of the content, never a text of the asker. */
  title: string;
  need: keyof typeof en.sign.need;
  statement: string;
  content: string;
  keys: Keys;
  send: Send<Evidence>;
};

type Read = { of: string; signed: Signable | null };

/** The content that was on the sheet when it opened; a later one closes the sheet. */
function useHeld({ open, statement, content, onClose }: SignSheetProps, sent: boolean) {
  const held = useRef<{ statement: string; content: string } | null>(null);
  const [changed, setChanged] = useState<string[] | null>(null);
  useEffect(() => {
    if (!open) {
      held.current = null;
      return;
    }
    setChanged(null);
  }, [open]);
  useEffect(() => {
    if (!open) return;
    const was = held.current;
    held.current ??= { statement, content };
    if (!was || sent || (was.statement === statement && was.content === content)) return;
    setChanged([...differing(was.content, content), ...differing(was.statement, statement)]);
    onClose();
  }, [open, statement, content, sent, onClose]);
  return changed;
}

function useRead(statement: string, content: string): Signable | null | undefined {
  const [found, setFound] = useState<Read | null>(null);
  const of = JSON.stringify([statement, content]);
  useEffect(() => {
    let current = true;
    signable(statement, content).then((signed) => current && setFound({ of, signed }));
    return () => {
      current = false;
    };
  }, [of, statement, content]);
  return found?.of === of ? found.signed : undefined;
}

function Foot({ signing, ready }: { signing: ReturnType<typeof useSigning>; ready: boolean }) {
  const { progress, touching, failure, sign } = signing;
  if (progress.step === 'answered') {
    const { answer } = progress;
    return (
      <p role="status" className={answer.ok ? 'text-sm text-mist-100' : 'text-sm text-rose-300'}>
        {answer.ok ? en.sign.signedAt(answer.text) : `${en.sign.notSigned} ${answer.text}`}
      </p>
    );
  }
  if (progress.step === 'unknown') {
    return (
      <p role="status" className="text-sm text-mist-100">
        {en.sign.unknown}. <span className="text-mist-400">{en.sign.unknownMore}</span>
      </p>
    );
  }
  return (
    <div className="space-y-2">
      {failure && (
        <p role="alert" className="text-sm text-rose-300">
          {en.sign.notSigned} {en.sign.why[failure]}
        </p>
      )}
      {/* A key that is held down repeats; a repeat presses nothing. */}
      <div onKeyDownCapture={(e) => e.repeat && e.preventDefault()}>
        <Button variant="primary" onClick={sign} busy={touching || progress.step === 'sending'} disabled={!ready}>
          {touching ? en.sign.touch : en.sign.button}
          <KeyRound size={16} aria-hidden />
        </Button>
      </div>
    </div>
  );
}

/** Complete content, fingerprint, effect, number of people; then one press and one touch. */
export function SignSheet(props: SignSheetProps) {
  const { open, onClose, title, need, statement, content, keys, send, labels, amounts } = props;
  const signing = useSigning(statement, keys, send, open);
  const step = signing.progress.step;
  const changed = useHeld(props, step !== 'ready');
  const signed = useRead(statement, content);
  const heading = useRef<HTMLHeadingElement>(null);
  const pending = step === 'sending' || step === 'unknown';
  return (
    <>
      {changed && (
        <p role="alert" data-part="changed" className="bg-ink-750 px-4 py-3 text-sm text-mist-100">
          {en.sign.changedTitle}. {en.sign.changedMore(changed.map((n) => labels[n] ?? n).join(', '))}
        </p>
      )}
      <Dialog.Root open={open} onOpenChange={(o) => !o && !pending && onClose()}>
        <Dialog.Portal>
          <Dialog.Backdrop className="fixed inset-0 bg-black/60" />
          <Dialog.Popup
            initialFocus={heading}
            className="fixed inset-y-0 end-0 flex w-full max-w-[520px] flex-col gap-4 overflow-y-auto bg-ink-850 p-6"
          >
            <Dialog.Title ref={heading} tabIndex={-1} className="text-lg text-mist-100 outline-none">
              {title}
            </Dialog.Title>
            <Dialog.Description className="text-xs text-mist-400">{en.sign.need[need]}</Dialog.Description>
            {signed === null && (
              <p role="alert" className="text-sm text-rose-300">
                {en.sign.unreadable}
              </p>
            )}
            {signed && <SignBody signed={signed} labels={labels} amounts={amounts} />}
            <Foot signing={signing} ready={Boolean(signed)} />
            <Dialog.Close
              disabled={pending}
              className="min-h-8 self-start text-sm text-link hover:underline disabled:text-mist-500"
            >
              {en.sign.close}
            </Dialog.Close>
          </Dialog.Popup>
        </Dialog.Portal>
      </Dialog.Root>
    </>
  );
}
