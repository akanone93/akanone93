// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { useLingui } from "@lingui/react";
import { cx } from "@plux/ui";
import type { ReactElement, ReactNode } from "react";
import { useOnScreen } from "../lib/use-on-screen.ts";
import { useStoredObject } from "../lib/use-stored-object.ts";
import { refusalMessages } from "./refusal.messages.ts";

/** The words of a picture that could not be read, and undefined while it can. */
export function useImageFailure(failed: boolean): string | undefined {
  const m = refusalMessages(useLingui().i18n);
  return failed ? m.failedTitle : undefined;
}

/**
 * A picture of the object store, such as an asset's preview: read with the session's headers once it is on screen and
 * shown in an `<img>`, the only place an SVG ever is. `placeholder` stands in its place until it is there, and stays
 * with the reason on it when it cannot be read.
 */
export function StoredImage(p: {
  /** Where the picture is stored (`objectUrl`). */
  readonly url: string;
  readonly alt: string;
  readonly className?: string;
  readonly placeholder?: ReactNode;
}): ReactElement {
  const [ref, seen] = useOnScreen();
  const { src, failed } = useStoredObject(p.url, seen);
  const reason = useImageFailure(failed);
  if (src !== undefined) {
    return <img src={src} alt={p.alt} className={p.className} />;
  }
  return (
    <span
      ref={ref}
      className={cx("grid place-items-center", p.className)}
      title={reason}
      {...(failed && { role: "img", "aria-label": reason })}
    >
      {p.placeholder}
    </span>
  );
}
