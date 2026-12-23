// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { useLingui } from "@lingui/react";
import { AlertDialog } from "@plux/ui";
import { useBlocker } from "@tanstack/react-router";
import type { ReactElement } from "react";
import { dialogMessages } from "./dialogs.messages.ts";

/**
 * D7: blocks leaving the page while `dirty` and asks; a reload or closing the tab uses the browser's own prompt. A
 * change of the address on the same page, such as the place of a canvas, leaves nothing and passes.
 */
export function UnsavedChangesDialog({ dirty }: { readonly dirty: boolean }): ReactElement {
  const m = dialogMessages(useLingui().i18n);
  const blocker = useBlocker({
    shouldBlockFn: ({ current, next }) => dirty && current.pathname !== next.pathname,
    enableBeforeUnload: () => dirty,
    withResolver: true,
  });
  return (
    <AlertDialog
      open={blocker.status === "blocked"}
      title={m.unsavedTitle}
      description={m.unsavedBody}
      labels={{ cancel: m.unsavedStay, confirm: m.unsavedLeave }}
      onConfirm={() => blocker.proceed?.()}
      onOpenChange={(open) => {
        if (!open && blocker.status === "blocked") {
          blocker.reset?.();
        }
      }}
    />
  );
}
