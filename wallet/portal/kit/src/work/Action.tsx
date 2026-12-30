// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { type ReactNode, useId } from 'react';
import { Button } from '../ui/primitives';

/** Without the right the action is not there; with a reason against it, it is disabled and says why. */
export function Action({ right, blocked, onPress, children }: ActionProps) {
  const reason = useId();
  if (!right) return null;
  return (
    <span className="inline-flex flex-col items-start gap-1">
      <Button
        variant="soft"
        onClick={onPress}
        disabled={Boolean(blocked)}
        aria-describedby={blocked ? reason : undefined}
      >
        {children}
      </Button>
      {blocked && (
        <span id={reason} className="text-xs text-mist-400">
          {blocked}
        </span>
      )}
    </span>
  );
}

export type ActionProps = { right: boolean; blocked?: string; onPress: () => void; children: ReactNode };
