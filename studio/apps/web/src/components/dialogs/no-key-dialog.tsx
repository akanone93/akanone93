// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { useLingui } from "@lingui/react";
import { Button, Dialog } from "@plux/ui";
import type { ReactElement } from "react";
import { dialogMessages } from "./dialogs.messages.ts";

/** Says that an action needs a security key the account does not have, and leads to where one is added (SEC-103). */
export function NoKeyDialog({
  onClose,
  onAddKey,
}: {
  readonly onClose: () => void;
  readonly onAddKey: () => void;
}): ReactElement {
  const m = dialogMessages(useLingui().i18n);
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) {
          onClose();
        }
      }}
      size="sm"
      title={m.noKeyTitle}
      description={m.noKeyBody}
      labels={{ close: m.close }}
    >
      <div className="flex justify-end">
        <Button onClick={onAddKey}>{m.noKeyAdd}</Button>
      </div>
    </Dialog>
  );
}
