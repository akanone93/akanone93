// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { useEffect, useState } from "react";
import { isStoredObject } from "./stored-objects.ts";
import { useApp } from "./use-app.tsx";

/** What a picture is shown from: nothing yet, its address, or that it could not be read. */
export interface ShownObject {
  readonly src: string | undefined;
  readonly failed: boolean;
}

/**
 * The address an `<img>` shows the object at `url` from (`objectUrl`): a `blob:` URL of the bytes the session reads,
 * held while the component shows it and revoked when its last user goes. Any other address is shown as it is. It is
 * read only once `wanted`, so a long list reads what is on screen.
 */
export function useStoredObject(url: string | undefined, wanted = true): ShownObject {
  const { session } = useApp();
  const stored = url !== undefined && isStoredObject(url) ? url : undefined;
  const [read, setRead] = useState<{ readonly of: string; readonly src?: string } | null>(null);
  useEffect(() => {
    if (stored === undefined || !wanted) {
      return;
    }
    let current = true;
    const lease = session.objects.open(stored);
    lease.url.then(
      (src) => {
        if (current) {
          setRead({ of: stored, src });
        }
      },
      () => {
        if (current) {
          setRead({ of: stored });
        }
      },
    );
    return () => {
      current = false;
      lease.release();
      setRead(null);
    };
  }, [session, stored, wanted]);
  if (stored === undefined) {
    return { src: url, failed: false };
  }
  // What was read for another address is not this one's.
  const mine = read?.of === stored ? read : null;
  return { src: mine?.src, failed: mine !== null && mine.src === undefined };
}
