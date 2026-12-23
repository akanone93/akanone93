// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { describe, expect, test } from "bun:test";
import { createStoredObjects, StoredObjectError, type StoredObjectsOptions } from "./stored-objects.ts";

const path = (name: string): string => `/api/v1/objects/assets/ab/${name}`;
const text = async (bytes: Promise<ArrayBuffer>): Promise<string> => new TextDecoder().decode(await bytes);
/** Lets every settled promise run on. */
const settle = async (): Promise<void> => {
  for (let i = 0; i < 20; i++) {
    await Promise.resolve();
  }
};

interface Sent {
  readonly url: string;
  readonly headers: Headers;
  readonly init: RequestInit;
}

/** A server, a clock that only `wait` moves, and the `blob:` URLs that are alive. */
function world(answer: (url: string, nth: number) => Response | Promise<Response>, over: StoredObjectsOptions = {}) {
  const sent: Sent[] = [];
  const waits: number[] = [];
  const alive = new Map<string, Blob>();
  let made = 0;
  let clock = 0;
  const objects = createStoredObjects({
    headers: () => new Headers({ "X-CSRF-Token": "csrf-1", "X-Plux-Organization": "org-1" }),
    fetch: async (url, init) => {
      sent.push({ url, headers: new Headers(init.headers), init });
      const res = await answer(url, sent.length);
      init.signal?.throwIfAborted();
      return res;
    },
    now: () => clock,
    wait: async (ms) => {
      waits.push(ms);
      await settle();
      clock += ms;
    },
    urls: {
      createObjectURL: (blob) => {
        made += 1;
        alive.set(`blob:${made}`, blob);
        return `blob:${made}`;
      },
      revokeObjectURL: (url) => {
        alive.delete(url);
      },
    },
    ...over,
  });
  return { objects, sent, waits, alive };
}

const png = (body: string): Response => new Response(body, { headers: { "Content-Type": "image/png" } });

describe("how Studio reads a stored object [DEP-041] [SEC-021]", () => {
  test("the request carries the CSRF token and the organisation, with the session cookie of Studio's own origin", async () => {
    const { objects, sent } = world(() => png("a"));
    expect(await text(objects.bytes(path("a")))).toBe("a");
    expect(sent[0]?.url).toBe(path("a"));
    expect(sent[0]?.headers.get("X-CSRF-Token")).toBe("csrf-1");
    expect(sent[0]?.headers.get("X-Plux-Organization")).toBe("org-1");
    expect(sent[0]?.init.credentials).toBe("same-origin");
    expect(sent[0]?.init.redirect).toBe("error");
  });

  test("an address of another origin, or another path of Studio's, never gets them", async () => {
    const { objects, sent } = world(() => png("a"));
    for (const url of [
      "https://s3.example/bucket/assets/ab/a?X-Amz-Signature=1",
      "https://evil.example/api/v1/objects/assets/ab/a",
      "//evil.example/api/v1/objects/assets/ab/a",
      "/assets/noto-sans-1.ttf",
    ]) {
      await objects.bytes(url);
    }
    expect(sent).toHaveLength(4);
    for (const s of sent) {
      expect([...s.headers.keys()]).toEqual([]);
    }
  });

  test("one request serves every user of a hash, at once and later, whatever the address's query", async () => {
    const { objects, sent, alive } = world(() => png("a"));
    const leases = [objects.open(path("a")), objects.open(`${path("a")}?v=2`)];
    const bytes = objects.bytes(path("a"));
    const urls = await Promise.all(leases.map((l) => l.url));
    expect(urls[0]).toBe(urls[1] as string);
    expect(await text(bytes)).toBe("a");
    expect(alive.size).toBe(1);
    for (const l of leases) {
      l.release();
    }
    expect(await text(objects.bytes(path("a")))).toBe("a");
    expect(sent).toHaveLength(1);
  });

  test("each reader of the bytes gets a copy it may transfer", async () => {
    const { objects } = world(() => png("abc"));
    const first = await objects.bytes(path("a"));
    new Uint8Array(first).fill(0);
    expect(await text(objects.bytes(path("a")))).toBe("abc");
  });

  test("a blob: URL lives until its last user lets go, and letting go twice counts once", async () => {
    const { objects, alive } = world(() => png("a"));
    const [one, two] = [objects.open(path("a")), objects.open(path("a"))];
    const url = await one.url;
    expect(alive.get(url)?.type).toBe("image/png");
    one.release();
    one.release();
    expect([...alive.keys()]).toEqual([url]);
    two.release();
    expect(alive.size).toBe(0);
  });

  test("only an image keeps its media type in a blob: URL, so nothing else could open as a page", async () => {
    const { objects, alive } = world(
      (url) =>
        new Response("<script/>", { headers: { "Content-Type": url.endsWith("svg") ? "image/svg+xml" : "text/html" } }),
    );
    expect(alive.get(await objects.open(path("svg")).url)?.type).toBe("image/svg+xml");
    expect(alive.get(await objects.open(path("html")).url)?.type).toBe("application/octet-stream");
  });
});

describe("what a reader is told [DEP-041]", () => {
  test("a 404 fails every waiting user once and is not asked again at once", async () => {
    const { objects, sent, alive } = world(() => new Response("404 page not found", { status: 404 }));
    const failures = await Promise.all(
      [objects.bytes(path("gone")), objects.open(path("gone")).url, objects.open(path("gone")).url].map((p) =>
        p.then(
          () => undefined,
          (e: unknown) => e,
        ),
      ),
    );
    for (const e of failures) {
      expect(e).toBeInstanceOf(StoredObjectError);
      expect((e as StoredObjectError).status).toBe(404);
    }
    await objects.bytes(path("gone")).catch(() => undefined);
    expect(sent).toHaveLength(1);
    expect(alive.size).toBe(0);
  });

  test("a 404 is asked again after a while, and any other failure at the next use", async () => {
    let now = 0;
    const { objects, sent } = world(
      (_url, nth) => (nth === 1 ? new Response("", { status: 404 }) : new Response("", { status: 500 })),
      { now: () => now },
    );
    await objects.bytes(path("a")).catch(() => undefined);
    now = 60_000;
    await objects.bytes(path("a")).catch(() => undefined);
    await objects.bytes(path("a")).catch(() => undefined);
    expect(sent).toHaveLength(3);
  });

  test("a 429 holds every request back for Retry-After, then goes on", async () => {
    const { objects, sent, waits } = world(
      (url, nth) => (nth === 1 ? new Response("", { status: 429, headers: { "Retry-After": "7" } }) : png(url)),
      { parallel: 1 },
    );
    const both = await Promise.all([text(objects.bytes(path("a"))), text(objects.bytes(path("b")))]);
    expect(both).toEqual([path("a"), path("b")]);
    expect(waits[0]).toBe(7000);
    expect(sent.map((s) => s.url)).toHaveLength(3);
  });

  test("a server that keeps refusing, or asks for too long a wait, fails the read in the end", async () => {
    const often = world(() => new Response("", { status: 429, headers: { "Retry-After": "1" } }));
    const error = await often.objects.bytes(path("a")).catch((e: unknown) => e);
    expect((error as StoredObjectError).status).toBe(429);
    expect(often.sent.length).toBeLessThan(20);
    const long = world(() => new Response("", { status: 429, headers: { "Retry-After": "86400" } }));
    expect(((await long.objects.bytes(path("a")).catch((e: unknown) => e)) as StoredObjectError).status).toBe(429);
    expect(long.waits).toEqual([]);
  });
});

describe("what it holds and how much it asks [STU-002]", () => {
  test("at most `parallel` requests run at once, and one nobody waits for any more is not sent", async () => {
    const open: ((r: Response) => void)[] = [];
    const { objects, sent } = world(() => new Promise<Response>((resolve) => open.push(resolve)), { parallel: 2 });
    const leases = ["a", "b", "c", "d"].map((n) => objects.open(path(n)));
    for (const l of leases) {
      l.url.catch(() => undefined);
    }
    await settle();
    expect(sent.map((s) => s.url)).toEqual([path("a"), path("b")]);
    leases[2]?.release();
    open[0]?.(png("a"));
    await leases[0]?.url;
    await settle();
    expect(sent.map((s) => s.url)).toEqual([path("a"), path("b"), path("d")]);
  });

  test("the bytes nobody uses are kept only up to the bound, the longest unused going first", async () => {
    const { objects, sent } = world((url) => png(url.slice(-1).repeat(4)), { maxBytes: 8 });
    await objects.bytes(path("a"));
    await objects.bytes(path("b"));
    await objects.bytes(path("a"));
    await objects.bytes(path("c"));
    expect(sent).toHaveLength(3);
    await objects.bytes(path("a"));
    expect(sent).toHaveLength(3);
    await objects.bytes(path("b"));
    expect(sent).toHaveLength(4);
  });

  test("clearing drops the bytes, revokes the URLs, ends what is under way and starts afresh", async () => {
    const pending: ((r: Response) => void)[] = [];
    const { objects, sent, alive } = world((url) =>
      url.endsWith("slow") && pending.length === 0 ? new Promise<Response>((r) => pending.push(r)) : png("a"),
    );
    const shown = objects.open(path("a"));
    await shown.url;
    const slow = objects.open(path("slow"));
    const ended = slow.url.then(
      () => "loaded",
      () => "ended",
    );
    await settle();
    objects.clear();
    expect(alive.size).toBe(0);
    pending[0]?.(png("late"));
    expect(await ended).toBe("ended");
    // A user of before lets go later; it takes nothing from those of after.
    const again = objects.open(path("a"));
    const url = await again.url;
    shown.release();
    slow.release();
    expect([...alive.keys()]).toEqual([url]);
    expect(sent.map((s) => s.url)).toEqual([path("a"), path("slow"), path("a")]);
  });
});
