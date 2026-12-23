// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { afterEach, describe, expect, mock, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { orgA, renderApp, type Upstream } from "../../test-harness.tsx";
import type { ReleaseFixture } from "../../test-upstream.ts";

afterEach(cleanup);

/** Stands in for the browser's WebAuthn API: a platform that signs one assertion. */
function stubAssertion() {
  class StubResponse {
    clientDataJSON = new Uint8Array([1]).buffer;
    authenticatorData = new Uint8Array([2]).buffer;
    signature = new Uint8Array([3]).buffer;
  }
  class StubCredential {
    rawId = new Uint8Array([4]).buffer;
    response = new StubResponse();
    static parseRequestOptionsFromJSON(json: object) {
      return { ...json, challenge: new Uint8Array([1]) };
    }
  }
  const get = mock(async () => new StubCredential());
  Object.assign(globalThis, { PublicKeyCredential: StubCredential, AuthenticatorAssertionResponse: StubResponse });
  Object.defineProperty(navigator, "credentials", { value: { get }, configurable: true });
  return { get };
}

const base = `/o/${orgA}/apps/app1`;
const permissions = ["app.read", "release.publish"];
const plugins = [
  { pluginKey: "home", reason: "changed" },
  { pluginKey: "shared", reason: "dependency" },
];

function fixture(state: string, extra: Partial<ReleaseFixture["request"]> = {}, rest: Partial<ReleaseFixture> = {}) {
  return {
    request: { id: "r1", state, plugins, ...extra },
    calls: [],
    keys: [],
    jobReads: [],
    acknowledgeWarnings: [],
    companions: [],
    ...rest,
  } satisfies ReleaseFixture;
}

const open = (path: string, release: ReleaseFixture, more: Upstream = {}) =>
  renderApp(`${base}${path}`, { permissions, release, summaries: [], ...more });

const step = (name: string) => screen.findByRole("heading", { name }, { timeout: 5000 });
const press = (name: string) => fireEvent.click(screen.getByRole("button", { name }));

describe("[STU-100] publish flow", () => {
  test("A2 walks the request from selection to release, with a step-up before the release", async () => {
    const credential = stubAssertion();
    // The jobs run a while: the build step records them on the request and waits for them (build log row 190).
    const release = fixture("select", {}, { jobState: "running" });
    const stepUps: string[] = [];
    open("/publish/r1", release, {
      summaries: [
        { id: "p1", key: "home", name: "Home" },
        { id: "p2", key: "shared", name: "Shared" },
      ],
      security: { stepUps },
    });
    await step("Select plugins");
    expect(screen.getByText("Added because another plugin needs it")).toBeTruthy();
    press("Continue");
    await step("Freeze and build");
    press("Freeze and build");
    await waitFor(() => expect(release.keys).toEqual(["r1:home:1", "r1:shared:1"]));
    // The jobs are read with one listing a poll, not one call per job (#196).
    await waitFor(() => expect(release.jobReads?.length ?? 0).toBeGreaterThan(0));
    expect(release.jobReads?.every((r) => r === "list")).toBe(true);
    // Warnings do not stop the builds; the Reports step is where they are acknowledged (SRV-051).
    expect(release.acknowledgeWarnings).toEqual([true, true]);
    // Each part names the others, so a change spanning them builds against their frozen drafts (build log row 309).
    expect(release.companions).toEqual(["p1:p2", "p2:p1"]);
    expect(release.request.recorded?.map((b) => b.pluginKey)).toEqual(["home", "shared"]);
    release.jobState = "succeeded";
    await waitFor(() => expect(screen.getByRole("button", { name: "Continue" })).toBeTruthy(), { timeout: 5000 });
    press("Continue");
    await step("Reports");
    await screen.findByText("No findings", {}, { timeout: 3000 }).catch(() => undefined);
    press("Continue");
    await step("Visual diffs");
    // The visual diff is parked (ADR-0113): the step says so, offers no render and moves on without one.
    await screen.findByText(/Visual diff: coming soon\./);
    expect(screen.queryByRole("button", { name: "Render visual diff" })).toBeNull();
    press("Continue");
    await step("Changelog");
    press("Continue");
    await step("Target");
    // The environment is named, not shown as its ID (build log row 301), and can be chosen (row 305).
    const env = await screen.findByRole("combobox", { name: "Environment" });
    expect(env.textContent).toContain("development");
    fireEvent.click(env);
    const production = await screen.findByRole("option", { name: "production" });
    await new Promise((resolve) => setTimeout(resolve, 300));
    fireEvent.pointerDown(production);
    fireEvent.mouseDown(production);
    fireEvent.pointerUp(production);
    fireEvent.mouseUp(production);
    fireEvent.click(production);
    press("Continue");
    await step("Approval");
    await screen.findByText(/If none applies, the request goes on at once\./);
    press("Request approval");
    await step("Rollout plan");
    press("Continue");
    await step("Release");
    await screen.findByText("Releases to production, channel production.");
    press("Release");
    fireEvent.click(await screen.findByRole("button", { name: "Use security key or passkey" }));
    await screen.findByText("Released to production, channel production, as release 7.");
    // The finished request leads on to the timeline it changed (F11).
    expect(screen.getByRole("link", { name: "Open Releases" }).getAttribute("href")).toContain(
      "/releases?env=production",
    );
    expect(release.target).toEqual({ environmentId: "env-prod", channel: "production" });
    expect(credential.get).toHaveBeenCalledTimes(1);
    expect(stepUps).toEqual(["begin", "complete:su-1"]);
    expect(release.calls).toEqual([
      "advance:select",
      "advance:build",
      "advance:build",
      "advance:reports",
      "advance:diffs",
      "advance:changelog",
      "advance:target",
      "approval",
      "advance:rollout",
      "complete",
    ]);
  }, 15_000);

  test("A2 resumes at the server state after a reload and shows earlier steps read-only", async () => {
    const release = fixture("approval", {}, { diff: { state: "succeeded" } });
    open("/publish/r1", release);
    await step("Approval");
    expect(screen.getByRole("button", { name: "3. Reports" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "8. Rollout plan" }).getAttribute("aria-disabled")).toBe("true");
    cleanup();
    open("/publish/r1?step=select", release);
    await step("Select plugins");
    expect(screen.queryByRole("button", { name: "Continue" })).toBeNull();
  });

  test("A2 shows an approval that was rejected and the code of a step that cannot run (PLX-8062)", async () => {
    // A server that requires the visual diff (once it is no longer parked, ADR-0113) refuses with PLX-8062.
    const release = fixture("approval", {}, { rejectApproval: true, refuseApproval: "PLX-8062" });
    open("/publish/r1", release);
    await step("Approval");
    press("Request approval");
    await screen.findByText("The visual diff has not finished for this content. Request it and wait.");
    cleanup();
    open("/publish/r1", fixture("approval", {}, { rejectApproval: true }));
    await step("Approval");
    press("Request approval");
    await screen.findByText("Rejected");
  });

  test("a reload during the builds shows the running jobs instead of offering to start again (build log row 190)", async () => {
    const release = fixture("build", {}, { jobState: "running" });
    open("/publish/r1", release);
    await step("Freeze and build");
    press("Freeze and build");
    await waitFor(() => expect(release.request.recorded?.length).toBe(2));
    cleanup();
    open("/publish/r1", release);
    await step("Freeze and build");
    await waitFor(() => expect(release.jobReads?.length ?? 0).toBeGreaterThan(0));
    expect(screen.queryByRole("button", { name: "Freeze and build" })).toBeNull();
    expect(screen.getByText("home")).toBeTruthy();
  });

  test("A2 refuses a stale step with PLX-8060 and reloads the request", async () => {
    const release = fixture("select");
    open("/publish/r1", release);
    await step("Select plugins");
    release.request.state = "build";
    press("Continue");
    await screen.findByText("The request was at another step. It has been reloaded.");
    await step("Freeze and build");
  });

  test("D42 acknowledges the warnings one by one before the reports step passes", async () => {
    const release = fixture("reports", { warnings: ["w-size", "w-label"] });
    open("/publish/r1", release);
    await step("Reports");
    press("Acknowledge warnings");
    const dialog = await screen.findByRole("dialog");
    const confirm = within(dialog).getByRole("button", { name: "Acknowledge" }) as HTMLButtonElement;
    expect(confirm.getAttribute("aria-disabled") === "true" || confirm.disabled).toBe(true);
    fireEvent.click(within(dialog).getByRole("button", { name: "w-size" }));
    fireEvent.click(within(dialog).getByRole("button", { name: "w-label" }));
    fireEvent.click(within(dialog).getByRole("button", { name: "Acknowledge" }));
    await waitFor(() => expect(release.request.acknowledged).toEqual(["w-size", "w-label"]));
    await step("Visual diffs");
  });

  test("D3 a cancelled step-up sends nothing", async () => {
    stubAssertion();
    const release = fixture("release");
    const stepUps: string[] = [];
    open("/publish/r1", release, { security: { stepUps } });
    await step("Release");
    press("Release");
    const dialog = await screen.findByRole("dialog");
    fireEvent.click(within(dialog).getByRole("button", { name: "Close" }));
    await waitFor(() => expect(screen.queryByRole("dialog") === null).toBe(true));
    expect(release.calls).toEqual([]);
    expect(stepUps).toEqual(["begin"]);
  });

  test("a failed build says why, with the job's own diagnostics [SRV-050]", async () => {
    const release = fixture(
      "build",
      {},
      {
        jobState: "failed",
        evidence: {
          versions: {},
          diagnostics: {
            "job-p1": [
              { code: "PLX-1001", message: "the page is not valid", severity: 3 },
              { code: "PLX-2013", message: "the expression needs the runtime feature pxl.format.v1", severity: 1 },
            ],
          },
        },
      },
    );
    open("/publish/r1", release, { summaries });
    await step("Freeze and build");
    press("Freeze and build");
    const reasons = await screen.findByRole("list", { name: "Failed" });
    within(reasons).getByText("PLX-1001");
    within(reasons).getByText(/the page is not valid/);
    // One press of Freeze again tries again: new builds keyed on the new revision, not the failed ones (#192).
    press("Freeze again");
    await waitFor(() => expect(release.keys).toContain("r1:home:2"));
    expect(release.calls).toContain("refreeze");
    // Only what stopped the build: a note (info) did not (build log #186).
    expect(within(reasons).queryByText("PLX-2013")).toBeNull();
    screen.getByRole("button", { name: "Freeze again" });
  });

  test("D43 cancels the request after confirming", async () => {
    const release = fixture("build");
    open("/publish/r1", release);
    await step("Freeze and build");
    press("Cancel request");
    const dialog = await screen.findByRole("dialog");
    fireEvent.click(within(dialog).getByRole("button", { name: "Cancel request" }));
    await screen.findByText("Cancelled");
    expect(release.calls).toEqual(["cancel"]);
  });

  test("someone else's request is read-only and names the owner", async () => {
    open("/publish/r1", fixture("select", { createdBy: "u2", createdByName: "Anna" }));
    await screen.findByText("Anna is publishing. You can view this request.");
    expect(screen.queryByRole("button", { name: "Continue" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Cancel request" })).toBeNull();
  });

  test("A1 opens a request with the plugins that changed and goes to the flow", async () => {
    const release = fixture("select");
    open("/publish", release, {
      summaries: [
        { id: "p1", key: "home", name: "Home", unpublishedChanges: true },
        { id: "p2", key: "other", name: "Other" },
      ],
    });
    await step("Select plugins");
    expect(release.calls).toEqual(["create:home"]);
  });

  test("A1 asks for the security key when opening the request needs a step-up, then opens it [SEC-103]", async () => {
    const credential = stubAssertion();
    const stepUps: string[] = [];
    const release = fixture("select", {}, { stepUp: { done: false } });
    open("/publish", release, {
      summaries: [{ id: "p1", key: "home", name: "Home", unpublishedChanges: true }],
      security: { stepUps },
    });
    // The refused change opens the step-up dialog by itself (the session's step-up host) and is sent again after it.
    fireEvent.click(await screen.findByRole("button", { name: "Use security key or passkey" }));
    await step("Select plugins");
    expect(credential.get).toHaveBeenCalledTimes(1);
    expect(stepUps).toEqual(["begin", "complete:su-1"]);
    expect(release.calls).toEqual(["create:refused", "create:home"]);
  });

  test("a step the server refuses says why, with the server's code and words [SRV-006]", async () => {
    const release = fixture("select", {}, { refuseAdvance: "PLX-8052: the project to render is incomplete" });
    open("/publish/r1", release, { summaries });
    await step("Select plugins");
    press("Continue");
    await screen.findByText("The step failed: PLX-8052: the project to render is incomplete");
  });

  test("A1 resumes the open request wherever its target step sent it, instead of opening a second (build log row 310)", async () => {
    const release = fixture("select", { open: true, environmentId: "env-prod" });
    const { router } = open("/publish", release, {
      summaries: [{ id: "p1", key: "home", name: "Home", unpublishedChanges: true }],
    });
    await step("Select plugins");
    expect(router.state.location.pathname).toBe(`${base}/publish/r1`);
    expect(release.calls).toEqual([]);
  });

  test("A1 with ?env resumes that environment's request and opens one where none is open (build log row 310)", async () => {
    const changed = [{ id: "p1", key: "home", name: "Home", unpublishedChanges: true }];
    const production = fixture("select", { open: true, environmentId: "env-prod" });
    open("/publish?env=production", production, { summaries: changed });
    await step("Select plugins");
    expect(production.calls).toEqual([]);
    cleanup();
    const development = fixture("select", { open: true, environmentId: "env-prod" });
    open("/publish?env=development", development, { summaries: changed });
    await step("Select plugins");
    expect(development.calls).toEqual(["create:home"]);
  });

  test("A1 says so when nothing changed and nothing is open", async () => {
    open("/publish", fixture("released"));
    await screen.findByText("No plugin has unpublished changes.");
    expect(screen.getByRole("link", { name: "Open Releases" }).getAttribute("href")).toContain("/apps/app1/releases");
  });
});

const summaries = [
  { id: "p1", key: "home", name: "Home" },
  { id: "p2", key: "shared", name: "Shared" },
];
const typeInto = (label: string, index: number, value: string) =>
  fireEvent.change(screen.getAllByLabelText(label)[index] as HTMLElement, { target: { value } });
const continueButton = () => screen.getByRole("button", { name: "Continue" }) as HTMLButtonElement;
const isDisabled = (button: HTMLButtonElement) => button.disabled || button.getAttribute("aria-disabled") === "true";

describe("[STU-100] rollout plan form ([REL-050] to [REL-053])", () => {
  test("the default plan is one stage at 100 % and goes to the server as typed stages", async () => {
    const release = fixture("rollout");
    open("/publish/r1", release);
    await step("Rollout plan");
    expect((screen.getAllByLabelText("Share of devices (%)")[0] as HTMLInputElement).value).toBe("100");
    press("Continue");
    await waitFor(() => expect(release.plan).toEqual({ stages: [{ basisPoints: 10000, durationSeconds: 0 }] }));
  });

  test("stages, schedule and health gate are sent in the fields the rollout service reads", async () => {
    const release = fixture("rollout");
    open("/publish/r1", release);
    await step("Rollout plan");
    typeInto("Share of devices (%)", 0, "5");
    typeInto("Duration (minutes)", 0, "90");
    press("Add stage");
    typeInto("Share of devices (%)", 1, "100");
    typeInto("Start (empty: at once)", 0, "2031-03-01T10:00");
    typeInto("End (empty: when complete)", 0, "2031-03-02T10:00");
    typeInto("Fewest sessions before a verdict", 0, "200");
    typeInto("Largest drop in crash-free sessions (basis points, 0: off)", 0, "150");
    press("Add custom gate");
    typeInto("Event name", 0, "checkout_failed");
    typeInto("Largest rise per session (basis points)", 0, "300");
    press("Continue");
    await waitFor(() => expect(release.plan !== undefined).toBe(true));
    expect(release.plan).toEqual({
      stages: [
        { basisPoints: 500, durationSeconds: 5400 },
        { basisPoints: 10000, durationSeconds: 0 },
      ],
      startAt: new Date("2031-03-01T10:00").toISOString(),
      endAt: new Date("2031-03-02T10:00").toISOString(),
      health: {
        minSample: 200,
        maxCrashFreeDropBasisPoints: 150,
        custom: [{ event: "checkout_failed", maxIncreaseBasisPoints: 300 }],
      },
    });
  });

  test("a staged release says that it rolls out, before and after, and never that it is released to all", async () => {
    const rolloutPlan = {
      stages: [
        { basisPoints: 1000, durationSeconds: 36_000 },
        { basisPoints: 10_000, durationSeconds: 0 },
      ],
    };
    open("/publish/r1", fixture("release", { rolloutPlan }));
    await screen.findByText(/^Rolls out to development, channel production, starting with 10% of its devices\.$/);
    cleanup();
    open("/publish/r1", fixture("released", { rolloutPlan }));
    await screen.findByText(
      /^Release \d+ rolls out to development, channel production, starting with 10% of its devices\./,
    );
    expect(screen.queryByText(/^Released to development/)).toBeNull();
  });

  test("an end that has passed blocks Continue, also without a start", async () => {
    open("/publish/r1", fixture("rollout"));
    await step("Rollout plan");
    typeInto("End (empty: when complete)", 0, "2020-03-02T10:00");
    await screen.findByText("The end must come after the start and must not have passed.");
    expect(isDisabled(continueButton())).toBe(true);
  });

  test("a stage outside the bounds of the rollout service blocks Continue and says why", async () => {
    const release = fixture("rollout");
    open("/publish/r1", release);
    await step("Rollout plan");
    typeInto("Share of devices (%)", 0, "0");
    await screen.findByText("Use a share from 0.01 to 100.");
    expect(isDisabled(continueButton())).toBe(true);
    typeInto("Share of devices (%)", 0, "50");
    typeInto("Duration (minutes)", 0, "30");
    await screen.findByText(
      "The last stage holds until the rollout ends unless it reaches 100 %. Give it no duration.",
    );
    expect(isDisabled(continueButton())).toBe(true);
    press("Add stage");
    typeInto("Share of devices (%)", 1, "20");
    await screen.findByText("A stage cannot lower the share of the stage before it.");
    typeInto("Share of devices (%)", 1, "100");
    typeInto("Duration (minutes)", 1, "0");
    await waitFor(() => expect(isDisabled(continueButton())).toBe(false));
    press("Remove stage 2");
    await screen.findByText(
      "The last stage holds until the rollout ends unless it reaches 100 %. Give it no duration.",
    );
    expect(release.calls).toEqual([]);
  });

  test("a schedule that ends before it starts, and a custom gate without a name, are refused", async () => {
    open("/publish/r1", fixture("rollout"));
    await step("Rollout plan");
    typeInto("Start (empty: at once)", 0, "2031-03-02T10:00");
    typeInto("End (empty: when complete)", 0, "2031-03-01T10:00");
    await screen.findByText("The end must come after the start and must not have passed.");
    press("Add custom gate");
    await screen.findByText("Name an event of up to 64 bytes.");
    expect(screen.getByText("Enter a threshold above zero.")).toBeTruthy();
    expect(isDisabled(continueButton())).toBe(true);
  });

  test("a stored plan fills the form and is read-only after the step", async () => {
    const plan = {
      stages: [
        { basisPoints: 1000, durationSeconds: 7200 },
        { basisPoints: 10000, durationSeconds: 0 },
      ],
      health: { windowSeconds: 3600, action: "HEALTH_ACTION_ROLLBACK", maxErrorRateIncreaseBasisPoints: 40 },
    };
    open("/publish/r1?step=rollout", fixture("release", { rolloutPlan: plan }));
    await step("Rollout plan");
    expect((screen.getAllByLabelText("Share of devices (%)")[0] as HTMLInputElement).value).toBe("10");
    expect((screen.getAllByLabelText("Duration (minutes)")[0] as HTMLInputElement).value).toBe("120");
    expect((screen.getByLabelText("Comparison window (minutes, 0: six hours)") as HTMLInputElement).value).toBe("60");
    expect((screen.getByLabelText("Largest rise in error rate (basis points, 0: off)") as HTMLInputElement).value).toBe(
      "40",
    );
    expect((screen.getAllByLabelText("Share of devices (%)")[0] as HTMLInputElement).readOnly).toBe(true);
    expect(screen.queryByRole("button", { name: "Add stage" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Continue" })).toBeNull();
  });
});

describe("[STU-100] build evidence and diffs", () => {
  const evidence: NonNullable<ReleaseFixture["evidence"]> = {
    versions: {
      p1: [
        { version: 0, size: 1024, snapshot: "s0" },
        { version: 1, size: 3072, snapshot: "s1" },
      ],
      p2: [{ version: 1, size: 512, snapshot: "s2" }],
    },
    diagnostics: {
      "job-home": [
        { code: "PLX-1403", message: "Contrast below WCAG 2.2 AA", severity: 2 },
        { code: "PLX-2001", message: "Unrelated finding", severity: 2 },
      ],
    },
    changes: [
      {
        path: "pages/home.page.json",
        change: "changed",
        patch: [{ op: "replace", path: "/root/title", value: "Welcome" }],
      },
      { path: "pages/new.page.json", change: "added", patch: [] },
    ],
    screens: [{ screen: "main", before: "bb".repeat(32), after: "cc".repeat(32) }],
  };

  test("the reports step shows the size against the version before and the accessibility findings of each plugin", async () => {
    open("/publish/r1", fixture("reports", {}, { evidence }), { summaries });
    await step("Reports");
    await screen.findByText("3.0 KiB");
    expect(screen.getByText("+2.0 KiB against the version before")).toBeTruthy();
    expect(screen.getByText("0.5 KiB")).toBeTruthy();
    expect(screen.getByText("First version")).toBeTruthy();
    expect(screen.getByText("1 accessibility finding")).toBeTruthy();
    expect(screen.getByText("PLX-1403")).toBeTruthy();
    // Another warning is not an accessibility finding: it is listed apart, with the server's words (SRV-051).
    const warnings = screen.getByRole("list", { name: "Warnings" });
    expect(within(warnings).getByText(/Unrelated finding/)).toBeTruthy();
    expect(screen.getByText("1 accessibility finding")).toBeTruthy();
    expect(screen.getByText("No accessibility findings")).toBeTruthy();
  });

  test("a build after a cancelled request compares with the last release, not the last build (build log row 296)", async () => {
    const cancelled = {
      ...evidence,
      versions: {
        ...evidence.versions,
        p1: [{ version: 0, size: 1024, snapshot: "s0", released: false }, ...(evidence.versions["p1"] ?? []).slice(1)],
      },
    };
    open("/publish/r1", fixture("reports", {}, { evidence: cancelled }), { summaries });
    await step("Reports");
    await screen.findByText("3.0 KiB");
    expect(screen.queryByText("+2.0 KiB against the version before")).toBeNull();
    expect(screen.getAllByText("First version").length).toBe(2);
  });

  test("the app bundle's row shows its size, from the app's own versions (#197)", async () => {
    const withApp = {
      ...evidence,
      versions: { ...evidence.versions, "app:app1": [{ version: 1, size: 2048, snapshot: "sa" }] },
    };
    open(
      "/publish/r1",
      fixture("reports", { plugins: [...plugins, { pluginKey: "", reason: "changed" }] }, { evidence: withApp }),
      {
        summaries,
      },
    );
    await step("Reports");
    await screen.findByText("2.0 KiB");
    expect(screen.queryByText("Size not reported")).toBeNull();
  });

  test("the diffs step shows the before and after of each screen and the JSON diff of the changed documents", async () => {
    const urls: Blob[] = [];
    URL.createObjectURL = (b: Blob | MediaSource) => {
      urls.push(b as Blob);
      return `blob:shot-${urls.length}`;
    };
    URL.revokeObjectURL = () => undefined;
    const release = fixture("diffs", {}, { evidence, diff: { state: "succeeded" } });
    open("/publish/r1", release, { summaries });
    await step("Visual diffs");
    await screen.findByText("Image stored (bbbbbbbb)");
    expect(screen.getByText("Image stored (cccccccc)")).toBeTruthy();
    const images = await screen.findAllByRole("img", { name: /Rendered screen: / });
    expect(images.map((i) => i.getAttribute("alt"))).toEqual(["Rendered screen: Before", "Rendered screen: After"]);
    expect(release.fetched?.slice().sort()).toEqual(["bb".repeat(32), "cc".repeat(32)]);
    expect(urls.length).toBe(2);
    expect(urls[0]?.type).toBe("image/png");
    await screen.findByText("home: 2 changed documents");
    expect(screen.getByText("pages/home.page.json")).toBeTruthy();
    expect(screen.getByText("/root/title")).toBeTruthy();
    expect(screen.getByText('"Welcome"')).toBeTruthy();
    expect(screen.getByText("Added")).toBeTruthy();
    expect(screen.getByText(/First version: every document is new\./)).toBeTruthy();
  });

  test("an image the server does not serve says so and keeps the hash", async () => {
    URL.createObjectURL = () => "blob:shot";
    URL.revokeObjectURL = () => undefined;
    open("/publish/r1", fixture("diffs", {}, { evidence: { ...evidence, images: [] }, diff: { state: "succeeded" } }), {
      summaries,
    });
    await step("Visual diffs");
    await screen.findByText("Image bbbbbbbb could not be loaded");
    expect(screen.getByText("Image cccccccc could not be loaded")).toBeTruthy();
    expect(screen.queryByRole("img", { name: /Rendered screen: / })).toBeNull();
  });

  test("while the visual diff is parked, a queued or failed render is not shown and the step moves on (ADR-0113)", async () => {
    open("/publish/r1", fixture("diffs", {}, { evidence, diff: { state: "queued", error: "the renderer failed" } }), {
      summaries,
    });
    await step("Visual diffs");
    await screen.findByText(/Visual diff: coming soon\./);
    expect(screen.queryByText("Thumbnails follow when the render finishes.")).toBeNull();
    expect(screen.queryByText(/the render is tried again/)).toBeNull();
    expect(screen.getByRole("button", { name: "Continue" })).toBeTruthy();
    cleanup();
    open(
      "/publish/r1",
      fixture("diffs", {}, { evidence, diff: { state: "failed", error: "the renderer failed after 5 attempts" } }),
      { summaries },
    );
    await step("Visual diffs");
    await screen.findByText(/Visual diff: coming soon\./);
    expect(screen.queryByRole("alert")).toBeNull();
    expect(screen.queryByRole("button", { name: "Render visual diff" })).toBeNull();
  });

  test("a failure to read the document changes is reported and does not hide the screens", async () => {
    open(
      "/publish/r1",
      fixture("diffs", {}, { evidence: { ...evidence, failing: true }, diff: { state: "succeeded" } }),
      {
        summaries,
      },
    );
    await step("Visual diffs");
    await screen.findByText("The build details could not be loaded.");
    expect(screen.getByText("Image stored (cccccccc)")).toBeTruthy();
  });
});
