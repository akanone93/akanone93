// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { describe, expect, test } from "bun:test";
import { createClient, createRouterTransport } from "@connectrpc/connect";
import { AppService, DevPhoneService, StudioEventsService } from "@plux/api";
import { createSession } from "./session.ts";

/** A server that records the organisation header of each call. */
function recording() {
  const seen: (string | null)[] = [];
  const transport = createRouterTransport(({ service }) => {
    service(DevPhoneService, {
      listPhones: (_req, ctx) => {
        seen.push(ctx.requestHeader.get("X-Plux-Organization"));
        return { phones: [] };
      },
    });
    service(StudioEventsService, {
      // biome-ignore lint/correctness/useYield: the stream ends at once; the test reads its header only.
      async *watch(_req, ctx) {
        seen.push(ctx.requestHeader.get("X-Plux-Organization"));
      },
    });
    service(AppService, {
      listApps: (_req, ctx) => {
        seen.push(ctx.requestHeader.get("X-Plux-Organization"));
        return {};
      },
    });
  });
  return { seen, transport };
}

describe("the organisation a call names", () => {
  test("a phone call on a page outside any organisation names the home one (DEV-002, ADR-0104)", async () => {
    const { seen, transport } = recording();
    const session = createSession("/api", transport);
    session.setHome("org-home");
    await createClient(DevPhoneService, session.transport).listPhones({});
    // A page's own call names no organisation there.
    await createClient(AppService, session.transport).listApps({});
    expect(seen).toEqual(["org-home", null]);
  });

  test("the events stream on a page outside any organisation names the home one (ADR-0096)", async () => {
    const { seen, transport } = recording();
    const session = createSession("/api", transport);
    session.setHome("org-home");
    for await (const _ of createClient(StudioEventsService, session.transport).watch({ cursor: "" })) {
      // no events
    }
    expect(seen).toEqual(["org-home"]);
  });

  test("inside an organisation every call names it", async () => {
    const { seen, transport } = recording();
    const session = createSession("/api", transport);
    session.setHome("org-home");
    session.setOrganization("org-b");
    await createClient(DevPhoneService, session.transport).listPhones({});
    await createClient(AppService, session.transport).listApps({});
    expect(seen).toEqual(["org-b", "org-b"]);
  });
});

describe("the stored objects of a session [DEP-041] [SEC-021]", () => {
  const url = "/api/v1/objects/assets/ab/ab12";
  /** A session whose object reads are answered from memory, with the headers each sent. */
  function reading() {
    const reads: { csrf: string | null; organization: string | null }[] = [];
    const session = createSession("/api", recording().transport, async (_url, init) => {
      const headers = new Headers(init.headers);
      reads.push({ csrf: headers.get("X-CSRF-Token"), organization: headers.get("X-Plux-Organization") });
      return new Response("png", { headers: { "Content-Type": "image/png" } });
    });
    session.setOrganization("org-a");
    session.setCsrfToken("csrf-1");
    return { reads, session };
  }

  test("a read names the page's organisation and echoes the CSRF token (SEC-101)", async () => {
    const { reads, session } = reading();
    await session.objects.bytes(url);
    expect(reads).toEqual([{ csrf: "csrf-1", organization: "org-a" }]);
  });

  test("signing out drops what was read, and so does another person's session", async () => {
    const { reads, session } = reading();
    await session.objects.bytes(url);
    // The token GetCurrentUser hands back again is the same session's.
    session.setCsrfToken("csrf-1");
    await session.objects.bytes(url);
    expect(reads).toHaveLength(1);
    session.setCsrfToken(undefined);
    await session.objects.bytes(url);
    expect(reads).toHaveLength(2);
    session.setCsrfToken("csrf-2");
    session.setCsrfToken("csrf-3");
    await session.objects.bytes(url);
    expect(reads.map((r) => r.csrf)).toEqual(["csrf-1", null, "csrf-3"]);
  });

  test("changing the organisation drops what was read in the other; the same one keeps it", async () => {
    const { reads, session } = reading();
    await session.objects.bytes(url);
    session.setOrganization("org-a");
    await session.objects.bytes(url);
    expect(reads).toHaveLength(1);
    session.setOrganization("org-b");
    await session.objects.bytes(url);
    expect(reads.map((r) => r.organization)).toEqual(["org-a", "org-b"]);
  });
});
