// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { useEffect, useRef } from "react";

/** What a followed surface tells: its view and, when it can, that the view or the canvas's size changed. */
export interface FollowedSurface<View> {
  readonly viewport: View;
  onView?(changed: () => void): () => void;
}

/**
 * Hands the surface's view to `moved` after it changed, whatever changed it: the pointer, the wheel, the zoom buttons,
 * a panel revealing a node, the URL. At most once a frame. A surface that says when its view changes is read only
 * then, so a canvas nobody touches runs no frames; one that cannot say, and a canvas that has not started, is read
 * once a frame. `moved` may get an equal view and keeps what it needs.
 */
export function useFollowView<View>(
  surface: () => FollowedSurface<View> | null | undefined,
  moved: (view: View) => void,
  on = true,
): void {
  const latest = useRef({ surface, moved });
  latest.current = { surface, moved };
  useEffect(() => {
    if (!on || typeof requestAnimationFrame === "undefined") {
      return undefined;
    }
    let frame = 0;
    let followed: FollowedSurface<View> | null = null;
    let leave: (() => void) | undefined;
    const ask = () => {
      if (frame === 0) {
        frame = requestAnimationFrame(read);
      }
    };
    const read = () => {
      frame = 0;
      const now = latest.current.surface() ?? null;
      if (now !== followed) {
        leave?.();
        leave = now?.onView?.(ask);
        followed = now;
      }
      if (now !== null) {
        latest.current.moved(now.viewport);
      }
      if (leave === undefined) {
        ask();
      }
    };
    ask();
    return () => {
      cancelAnimationFrame(frame);
      leave?.();
    };
  }, [on]);
}
