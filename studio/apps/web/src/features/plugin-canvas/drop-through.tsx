// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import type { ReactElement, ReactNode } from "react";
import type { insertDropHandlers } from "../panels/use-insert-drop.ts";

/**
 * What the canvas draws over a page as elements of its own: the page's part buttons, the selection's toolbar and
 * handles. A widget dragged over them belongs to the page below, so they answer the drag as the canvas does. Without
 * this the browser refuses the drop there, without a word, and "App bar" is where a person lets an app bar go.
 */
export function DropThrough({
  handlers,
  children,
}: {
  readonly handlers: ReturnType<typeof insertDropHandlers>;
  readonly children: ReactNode;
}): ReactElement {
  return (
    // biome-ignore lint/a11y/noStaticElementInteractions: a box without a shape of its own, which only passes a pointer drag on; the Insert pane's click adds a widget by keyboard.
    <div
      className="contents"
      onDragOver={handlers.onDragOver}
      onDragLeave={handlers.onDragLeave}
      onDrop={handlers.onDrop}
    >
      {children}
    </div>
  );
}
