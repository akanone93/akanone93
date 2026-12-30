// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { KeyRound } from 'lucide-react';
import type { Send } from '../act/once';
import { en } from '../messages/en';
import type { Evidence } from '../sign/key';
import { type Naming, SignBody } from '../sign/SignBody';
import { useRead } from '../sign/useRead';
import { type Keys, useSigning } from '../sign/useSigning';
import { Button } from '../ui/primitives';

export type DockProps = Naming & {
  /** The class of the action. Only one signature of the lowest signing class is made here. */
  level: 'S1' | 'S2' | 'S3' | 'S4';
  statement: string;
  content: string;
  keys: Keys;
  send: Send<Evidence>;
  onReview: () => void;
};

/** The dock shows the whole signed content itself, so it is on the page whenever the button is. */
function Sign({ statement, content, keys, send, labels, amounts }: DockProps) {
  const signed = useRead(statement, content);
  const { progress, touching, failure, sign } = useSigning(statement, keys, send, true);
  return (
    <div className="space-y-3">
      {signed && <SignBody signed={signed} labels={labels} amounts={amounts} />}
      {signed === null && <p role="alert">{en.sign.unreadable}</p>}
      {failure && <p role="alert">{en.sign.why[failure]}</p>}
      {progress.step === 'unknown' && <p role="status">{en.sign.unknown}</p>}
      {progress.step === 'answered' ? (
        <p role="status">{progress.answer.ok ? en.sign.signedAt(progress.answer.text) : progress.answer.text}</p>
      ) : (
        <div onKeyDownCapture={(e) => e.repeat && e.preventDefault()}>
          <Button variant="primary" onClick={sign} disabled={!signed} busy={touching || progress.step !== 'ready'}>
            {en.sign.button}
            <KeyRound size={16} aria-hidden />
          </Button>
        </div>
      )}
    </div>
  );
}

export function DecisionDock(props: DockProps) {
  return (
    <section data-part="dock" className="bg-ink-850 p-4">
      {props.level === 'S1' ? (
        <Sign key={props.statement} {...props} />
      ) : (
        <Button variant="soft" onClick={props.onReview}>
          {en.action.review}
        </Button>
      )}
    </section>
  );
}
