// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { useState } from 'react';
import { Button } from '../ui/primitives';
import { SignSheet } from './SignSheet';
import vector from './vector.json';

const OTHER = vector.content.replace('500000000', '900000000');

/** Invented content; the address chooses a lost answer. Sent keys are written to the page for the checks. */
export default function SignSample() {
  const [open, setOpen] = useState(false);
  const [content, setContent] = useState(vector.content);
  const [sent, setSent] = useState<string[]>([]);
  return (
    <div className="space-y-3">
      <Button
        variant="primary"
        onClick={() => {
          setOpen(true);
          if (location.hash === '#change') setTimeout(() => setContent(OTHER), 1500);
        }}
      >
        Review the change
      </Button>
      <output data-sample="sent" className="block text-xs text-mist-400">
        {sent.join(' ')}
      </output>
      <SignSheet
        open={open}
        onClose={() => setOpen(false)}
        title="Limit per payment, level 1"
        need="two"
        statement={vector.statement}
        content={content}
        labels={{ currency: 'Currency', per_payment: 'Per payment', subject: 'Applies to' }}
        amounts={['per_payment']}
        keys={{ credentials: [], domain: location.hostname, patience: 30_000 }}
        send={async (_evidence, key) => {
          setSent((all) => [...all, key]);
          if (location.hash === '#lost' && !document.body.dataset.lost) {
            document.body.dataset.lost = 'once';
            throw new Error('lost');
          }
          return { ok: true, text: '14:10' };
        }}
      />
    </div>
  );
}
