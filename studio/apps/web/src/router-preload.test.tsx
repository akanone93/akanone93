// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { afterEach, describe, expect, setDefaultTimeout, test } from "bun:test";
import { createClient } from "@connectrpc/connect";
import { AppService } from "@plux/api";
import { cleanup, screen } from "@testing-library/react";
import { currentUserQuery } from "./lib/guards.ts";
import { orgA, orgB, renderApp } from "./test-harness.tsx";

setDefaultTimeout(30_000);
afterEach(cleanup);

describe("a link that is only pointed at [STU-002] [SEC-021]", () => {
  test("preloading a page outside the organisation, or in another, keeps the page's own and its stored objects", async () => {
    const { router, session } = renderApp(`/o/${orgA}`, {
      permissions: ["app.read"],
      objects: { "assets/a": { type: "image/png", body: "png" } },
    });
    await screen.findByRole("main", {}, { timeout: 10_000 });
    expect(session.organization()).toBe(orgA);
    const held = session.objects.open("/api/v1/objects/assets/a");
    const url = await held.url;
    await router.preloadRoute({ to: "/me" });
    expect(session.organization()).toBe(orgA);
    await router.preloadRoute({ to: "/o/$org", params: { org: orgB } });
    expect(session.organization()).toBe(orgA);
    // Nothing was dropped: the picture on the page is still the one that is held.
    const again = session.objects.open("/api/v1/objects/assets/a");
    expect(await again.url).toBe(url);
    await createClient(AppService, session.transport).listApps({ organizationId: orgA });
    // The preloaded page's own guard asked about its organisation, not the page's.
    expect(session.queryClient.getQueryData(currentUserQuery(session, orgB).queryKey)).toBeDefined();

    await router.navigate({ to: "/o/$org", params: { org: orgB } });
    expect(session.organization()).toBe(orgB);
    await expect(session.objects.open("/api/v1/objects/assets/a").url).resolves.not.toBe(url);
  });
});
