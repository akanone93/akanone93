// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * The one way Studio reads a stored object: an asset's file or one of its forms, a font, a screen's thumbnail
 * (`DEP-041`, ADR-0117). The server serves an object that is not public only to a caller it knows and only in the
 * organisation the call names, so the read carries the session's CSRF token and organisation as every other call does.
 * An `<img src>` or a `@font-face` cannot send them: a picture is shown from a `blob:` URL of the bytes read here, and
 * a font's bytes go to the canvas as bytes.
 */

import { OBJECT_ROUTE } from "./object-url.ts";

/** The reads that run at once: a page of pictures leaves the browser's connections free for Studio's other calls. */
const PARALLEL = 6;
/** The bytes kept after their last user went, so that a page opened again asks nothing. */
const MAX_BYTES = 64 * 1024 * 1024;
/** The longest `Retry-After` waited for, and how often one read waits, in all. */
const MAX_WAIT_MS = 120_000;
const MAX_WAITS = 10;
/** The wait of an answer that says to come back later but not when. */
const DEFAULT_WAIT_MS = 5000;
/** How long a 404 is remembered: every part of a page that names the object gets it without asking again. */
const MISSING_MS = 30_000;

/** A stored object that could not be read. */
export class StoredObjectError extends Error {
  /** `status` is the HTTP status of the answer; 0 when the read ended before one. */
  constructor(
    readonly status: number,
    options?: ErrorOptions,
  ) {
    super(status === 0 ? "the read of a stored object ended" : `a stored object answered ${status}`, options);
    this.name = "StoredObjectError";
  }
}

/** One user's hold on an object's `blob:` URL. */
export interface ObjectLease {
  /** The URL, for an `<img>` only: a `blob:` document would run with Studio's origin. Rejects when the read fails. */
  readonly url: Promise<string>;
  /** Lets the URL go; it is revoked once every user has. */
  release(): void;
}

export interface StoredObjects {
  /** The bytes of the object at `url` (`objectUrl`), a copy of the caller's own, which it may transfer. */
  bytes(url: string): Promise<ArrayBuffer>;
  /** A `blob:` URL of the object at `url`, shared by all who hold it. */
  open(url: string): ObjectLease;
  /** Drops every byte, revokes every URL and ends every read: for a sign-out and a change of organisation. */
  clear(): void;
}

export interface StoredObjectsOptions {
  /** The headers of a call of the session, read for every request. */
  readonly headers?: () => Headers;
  readonly fetch?: (url: string, init: RequestInit) => Promise<Response>;
  readonly urls?: {
    createObjectURL(blob: Blob): string;
    revokeObjectURL(url: string): void;
  };
  readonly now?: () => number;
  readonly wait?: (ms: number, signal: AbortSignal) => Promise<void>;
  readonly parallel?: number;
  readonly maxBytes?: number;
}

interface Entry {
  readonly url: string;
  readonly blob: Promise<Blob>;
  users: number;
  /** The bytes it holds; 0 until they are there. */
  size: number;
  shown: string | undefined;
  /** How often the server has asked it to come back later. */
  waits: number;
  /** When a 404 may be asked again. */
  missingUntil: number | undefined;
  /** Dropped by `clear`: whoever still waits for it gets nothing. */
  dropped: boolean;
}

/** Whether `url` is the object route on Studio's own origin, the only place the session's headers go. */
export const isStoredObject = (url: string): boolean => url.startsWith(OBJECT_ROUTE);

/** An object by its path, which names it by its hash: a query does not make another one of it. */
const keyOf = (url: string): string => (isStoredObject(url) ? (url.split(/[?#]/, 1)[0] ?? url) : url);

function pause(ms: number, signal: AbortSignal): Promise<void> {
  return new Promise((resolve, reject) => {
    if (signal.aborted) {
      reject(new StoredObjectError(0));
      return;
    }
    const stop = () => {
      clearTimeout(timer);
      reject(new StoredObjectError(0));
    };
    const timer = setTimeout(() => {
      signal.removeEventListener("abort", stop);
      resolve();
    }, ms);
    signal.addEventListener("abort", stop, { once: true });
  });
}

/** How long an answer asks to wait, in milliseconds; undefined for an answer that does not. */
function waitOf(res: Response): number | undefined {
  const after = res.headers.get("Retry-After");
  if (res.status !== 429 && (res.status !== 503 || after === null)) {
    return undefined;
  }
  return after !== null && /^\d+$/.test(after.trim()) ? Math.max(1000, Number(after) * 1000) : DEFAULT_WAIT_MS;
}

/** The answer's bytes. Only an image keeps its media type, so no `blob:` URL of another file opens as a page. */
async function blobOf(res: Response): Promise<Blob> {
  if (!res.ok) {
    await res.body?.cancel();
    throw new StoredObjectError(res.status);
  }
  const type = res.headers.get("Content-Type") ?? "";
  return new Blob([await res.arrayBuffer()], { type: type.startsWith("image/") ? type : "application/octet-stream" });
}

/** Creates the reader of a session; the session clears it (`session.ts`). */
export function createStoredObjects(options: StoredObjectsOptions = {}): StoredObjects {
  const {
    headers = () => new Headers(),
    fetch: send = (url, init) => globalThis.fetch(url, init),
    urls = URL,
    now = Date.now,
    wait = pause,
    parallel = PARALLEL,
    maxBytes = MAX_BYTES,
  } = options;
  /** By key, the longest unused first. */
  const entries = new Map<string, Entry>();
  let end = new AbortController();
  /** No request goes out before this time: the allowance is the person's, not one object's. */
  let resumeAt = 0;
  let running = 0;
  const waiting: (() => void)[] = [];

  const enter = async (): Promise<void> => {
    if (running < parallel) {
      running += 1;
    } else {
      await new Promise<void>((resolve) => waiting.push(resolve));
    }
  };
  const leave = (): void => {
    const next = waiting.shift();
    if (next === undefined) {
      running -= 1;
    } else {
      next();
    }
  };
  const forget = (entry: Entry): void => {
    if (entries.get(keyOf(entry.url)) === entry) {
      entries.delete(keyOf(entry.url));
    }
  };
  const trim = (): void => {
    let held = 0;
    for (const e of entries.values()) {
      held += e.size;
    }
    for (const e of [...entries.values()]) {
      if (held <= maxBytes) {
        return;
      }
      if (e.users === 0 && e.size > 0) {
        held -= e.size;
        forget(e);
      }
    }
  };

  /** One turn of a read: the bytes, or how long to wait for the next turn. */
  const attempt = async (entry: Entry, signal: AbortSignal): Promise<Blob | number> => {
    if (signal.aborted || entry.users === 0) {
      forget(entry);
      throw new StoredObjectError(0);
    }
    if (resumeAt > now()) {
      return resumeAt - now();
    }
    const res = await send(
      entry.url,
      isStoredObject(entry.url)
        ? { headers: headers(), credentials: "same-origin", redirect: "error", signal }
        : { signal },
    );
    const asked = waitOf(res);
    if (asked === undefined) {
      return blobOf(res);
    }
    await res.body?.cancel();
    entry.waits += 1;
    if (asked > MAX_WAIT_MS || entry.waits > MAX_WAITS) {
      throw new StoredObjectError(res.status);
    }
    resumeAt = Math.max(resumeAt, now() + asked);
    return resumeAt - now();
  };
  const load = async (entry: () => Entry, signal: AbortSignal): Promise<Blob> => {
    for (;;) {
      let turn: Blob | number;
      await enter();
      try {
        turn = await attempt(entry(), signal);
      } finally {
        leave();
      }
      if (typeof turn !== "number") {
        return turn;
      }
      await wait(turn, signal);
    }
  };

  const make = (url: string): Entry => {
    const entry: Entry = {
      url,
      blob: load(() => entry, end.signal),
      users: 0,
      size: 0,
      shown: undefined,
      waits: 0,
      missingUntil: undefined,
      dropped: false,
    };
    entry.blob.then(
      (blob) => {
        entry.size = blob.size;
        trim();
      },
      (error: unknown) => {
        if (error instanceof StoredObjectError && error.status === 404) {
          entry.missingUntil = now() + MISSING_MS;
        } else {
          forget(entry);
        }
      },
    );
    return entry;
  };
  const use = (url: string): Entry => {
    const key = keyOf(url);
    const held = entries.get(key);
    const entry = held === undefined || (held.missingUntil ?? Number.POSITIVE_INFINITY) <= now() ? make(url) : held;
    entries.delete(key);
    entries.set(key, entry);
    entry.users += 1;
    return entry;
  };
  const hide = (entry: Entry): void => {
    if (entry.shown !== undefined) {
      urls.revokeObjectURL(entry.shown);
      entry.shown = undefined;
    }
  };
  const letGo = (entry: Entry): void => {
    entry.users -= 1;
    if (entry.users === 0) {
      hide(entry);
      trim();
    }
  };

  return {
    bytes: async (url) => {
      const entry = use(url);
      try {
        return await (await entry.blob).arrayBuffer();
      } finally {
        letGo(entry);
      }
    },
    open: (url) => {
      const entry = use(url);
      let holds = true;
      return {
        url: entry.blob.then((blob) => {
          if (!holds || entry.dropped) {
            throw new StoredObjectError(0);
          }
          entry.shown ??= urls.createObjectURL(blob);
          return entry.shown;
        }),
        release: () => {
          if (holds) {
            holds = false;
            letGo(entry);
          }
        },
      };
    },
    clear: () => {
      end.abort();
      end = new AbortController();
      for (const entry of entries.values()) {
        entry.dropped = true;
        hide(entry);
      }
      entries.clear();
    },
  };
}
