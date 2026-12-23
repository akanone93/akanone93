// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { createSession } from "./lib/session.ts";
import { createAppRouter } from "./router.tsx";

/** One link the server builds (backend/internal/studiolink) and the page it must open. */
type Example = {
  readonly kind: string;
  readonly link: string;
  readonly route: string;
  readonly params: Record<string, string>;
  readonly search?: Record<string, string>;
};

const examples: readonly Example[] = JSON.parse(
  readFileSync(join(import.meta.dir, "../../../../schema/testdata/studio-links/links.json"), "utf8"),
).cases;

type Route = { readonly fullPath: string; readonly options: { validateSearch?: (raw: unknown) => unknown } };

describe("links in notifications and compliance evidence open Studio's pages", () => {
  const router = createAppRouter({ session: createSession("/api") });

  test("every kind of link the server builds has an example", () => {
    expect(new Set(examples.map((e) => e.kind))).toEqual(
      new Set(["approvalRequest", "breakGlass", "release", "function"]),
    );
  });

  for (const example of examples) {
    test(`${example.kind}: ${example.link}`, () => {
      const url = new URL(example.link, "https://studio.example");
      const [, params, found] = router.getMatchedRoutes(url.pathname) as [unknown, Record<string, string>, Route?];
      // A path no route takes matches its nearest parent, which would show "not found".
      expect(found?.fullPath).toBe(example.route);
      expect(params).toEqual(example.params);
      const search = found?.options.validateSearch?.(Object.fromEntries(url.searchParams)) ?? {};
      expect(search).toEqual(example.search ?? {});
    });
  }
});
