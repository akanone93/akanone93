// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import AxeBuilder from "@axe-core/playwright";
import { create, type DescMessage, type MessageShape, toBinary } from "@bufbuild/protobuf";
import { expect, type Page, test } from "@playwright/test";
import {
  GetCurrentUserResponseSchema,
  GetPreferencesResponseSchema,
  ListOrganizationsResponseSchema,
  ListSignInProvidersResponseSchema,
  MemberSchema,
  OrganizationSchema,
  PreferencesSchema,
  SessionSchema,
  StartPasswordLoginResponseSchema,
  UserSchema,
} from "@plux/api";

const org = "0192f000-0000-7000-8000-00000000000a";
/** The session's CSRF token: Studio keeps it in memory only, never in web storage (SEC-101). */
const csrfToken = "plux_csrf_e2e_only_in_memory";

function proto<S extends DescMessage>(schema: S, init: Parameters<typeof create<S>>[1]) {
  return {
    status: 200,
    contentType: "application/proto",
    body: Buffer.from(toBinary(schema, create(schema, init) as MessageShape<S>)),
  };
}

/** The BFF's /api/* answered in-process: the same unary Connect calls the server would receive (STU-013). */
async function mockUpstream(page: Page) {
  let signedIn = false;
  await page.route("**/api/plux.v1.*/*", async (route) => {
    const method = new URL(route.request().url()).pathname.split("/").pop();
    switch (method) {
      case "GetCurrentUser":
        if (!signedIn) {
          return route.fulfill({
            status: 401,
            contentType: "application/json",
            body: JSON.stringify({ code: "unauthenticated", message: "no session" }),
          });
        }
        return route.fulfill(
          proto(GetCurrentUserResponseSchema, {
            user: create(UserSchema, { id: "u1", displayName: "Ada", email: "ada@example.org" }),
            memberships: [create(MemberSchema, { organizationId: org, userId: "u1" })],
            csrfToken,
          }),
        );
      case "StartPasswordLogin":
        signedIn = true;
        return route.fulfill(
          proto(StartPasswordLoginResponseSchema, { session: create(SessionSchema, { id: "s1", csrfToken }) }),
        );
      case "ListSignInProviders":
        return route.fulfill(proto(ListSignInProvidersResponseSchema, {}));
      case "ListOrganizations":
        return route.fulfill(
          proto(ListOrganizationsResponseSchema, {
            organizations: [create(OrganizationSchema, { id: org, key: "alpha", name: "Alpha Org" })],
          }),
        );
      case "GetPreferences":
        return route.fulfill(proto(GetPreferencesResponseSchema, { preferences: create(PreferencesSchema, {}) }));
      default:
        return route.fulfill({
          status: 404,
          contentType: "application/json",
          body: JSON.stringify({ code: "not_found", message: "unmocked" }),
        });
    }
  });
}

async function signIn(page: Page) {
  await page.goto("/");
  await expect(page.getByRole("heading", { name: /Sign in|Sīgn/i })).toBeVisible();
  await page.getByLabel(/Email|Ēmāīl/i).fill("ada@example.org");
  // Anchored: the field's "Show password" button is labelled with the word too.
  await page.getByLabel(/^(Password|Pāśśẃōŕď)/i).fill("correct horse battery");
  await page.getByRole("button", { name: /^Sign in|^Sīgn/i }).click();
  await expect(page).toHaveURL(new RegExp(`/o/${org}`));
}

const axeTags = ["wcag2a", "wcag2aa", "wcag21aa"];

test("sign in lands on the organisation home, axe clean in light [STU-013]", async ({ page }) => {
  await mockUpstream(page);
  await signIn(page);
  await expect(page.getByRole("banner")).toBeVisible();
  // A reload keeps the cookie but loses the in-memory token; the shell fetches it again (SEC-101, STU-002).
  await page.reload();
  await expect(page.getByRole("banner")).toBeVisible();
  await expect(page).toHaveURL(new RegExp(`/o/${org}`));
  const stored = await page.evaluate(() =>
    [localStorage, sessionStorage].flatMap((s) => Object.keys(s).map((k) => `${k}=${s.getItem(k) ?? ""}`)),
  );
  expect(stored.filter((entry) => entry.includes(csrfToken))).toEqual([]);
  expect((await new AxeBuilder({ page }).withTags(axeTags).analyze()).violations).toEqual([]);
});

test.describe("dark", () => {
  test.use({ colorScheme: "dark" });
  test("the home is axe clean in dark [STU-014]", async ({ page }) => {
    await mockUpstream(page);
    await signIn(page);
    await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
    // Entrances fade in from transparent and axe measures colours as drawn: check the page as it stays.
    await page.waitForFunction(() =>
      document
        .getAnimations()
        .every((a) => a.playState !== "running" || a.effect?.getComputedTiming().endTime === Number.POSITIVE_INFINITY),
    );
    expect((await new AxeBuilder({ page }).withTags(axeTags).analyze()).violations).toEqual([]);
  });
});

test.describe("ar-XB", () => {
  test.use({ locale: "ar-XB" });
  test("the sign-in page is mirrored and axe clean in ar-XB [STU-012]", async ({ page }) => {
    await mockUpstream(page);
    await page.goto("/signin");
    await expect(page.locator("main h1")).toBeVisible();
    // The ring is a picture (role="img"), whose text WCAG 1.4.3 exempts, and the stories behind the front one are
    // hidden from assistive technology while they fade (build log row 348).
    const axe = new AxeBuilder({ page })
      .withTags(axeTags)
      .exclude(".sr-stage")
      .exclude('.sr-story[aria-hidden="true"]');
    expect((await axe.analyze()).violations).toEqual([]);
  });
});
