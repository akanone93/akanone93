// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { afterEach, describe, expect, mock, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { orgA, renderApp, type Upstream } from "../../test-harness.tsx";

afterEach(cleanup);

/** Stands in for the browser's WebAuthn API: a platform that parses the server's options and signs one assertion. */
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

const base = `/o/${orgA}/apps/app1/releases`;
const all = ["app.read", "rollout.manage", "release.promote", "killswitch.manage"];
const ACTIVE = 2;
const PAUSED = 3;
const check = {
  decided: true,
  regressions: [{ metric: "crashFreeSessions", worseningBasisPoints: 80 }],
  candidate: { Sessions: 1000, Crashed: 40, Errors: 3 },
  previous: { Sessions: 2000, Crashed: 10, Errors: 1 },
};
const releases = [{ sequence: 2 }, { sequence: 1, notes: "first" }];
const rollout = (state: number) => ({
  id: "ro-1",
  candidate: 2,
  state,
  basisPoints: 1000,
  stages: [1000, 5000, 10000],
  lastCheck: check,
});

const open = (path: string, state: Upstream, permissions = all) =>
  renderApp(`${base}${path}`, { permissions, ...state });

describe("[STU-101] releases timeline (A3)", () => {
  test("lists releases with the share of their rollout", async () => {
    open("", { releases: { releases, rollouts: [rollout(ACTIVE)] } });
    await screen.findByRole("link", { name: "2" });
    expect(screen.getByRole("link", { name: "1" })).toBeTruthy();
    expect(screen.getByText("10%")).toBeTruthy();
    expect(screen.getByText("first")).toBeTruthy();
  });

  test("picks the environment, kept in the address (build log row 305)", async () => {
    const { router } = open("", { releases: { releases, rollouts: [rollout(ACTIVE)] } });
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
    await waitFor(() => expect(router.state.location.search).toEqual({ env: "production" }));
  });

  test("marks the release the channel serves (REL-005)", async () => {
    open("", { releases: { releases, live: 1 } });
    const row = (await screen.findByText("Live")).closest("tr");
    expect(within(row as HTMLElement).getByRole("link", { name: "1" })).toBeTruthy();
    expect(screen.getAllByText("Live")).toHaveLength(1);
  });

  test("a promoted release whose manifest is not signed is not called live (REL-031)", async () => {
    open("", { releases: { releases, live: 2, signed: 1 } });
    const row = (await screen.findByText("Not signed yet")).closest("tr");
    expect(within(row as HTMLElement).getByRole("link", { name: "2" })).toBeTruthy();
    expect(screen.queryByText("Live")).toBeNull();
  });

  test("a release opened from another channel's timeline stays on that channel (REL-005)", async () => {
    const { router } = open("?channel=beta", {
      releases: { releases, channels: ["beta"], rollouts: [{ ...rollout(ACTIVE), channel: "beta" }] },
    });
    fireEvent.click(await screen.findByRole("link", { name: "2" }));
    await screen.findByText("Environment development, channel beta");
    expect(router.state.location.search).toEqual({ env: "development", channel: "beta" });
  });

  test("shows the empty and the error state", async () => {
    open("", { releases: { releases: [] } });
    await screen.findByText("No releases yet.");
    cleanup();
    open("", { releases: { releases: [], failing: true } });
    await screen.findByRole("alert");
  });
});

describe("[STU-101] release detail (A4) and rollout controls (D44)", () => {
  test("shows adoption, the health comparison and the regression", async () => {
    open("/2", { releases: { releases, rollouts: [rollout(ACTIVE)] } });
    await screen.findByRole("heading", { name: "Health against the previous release" });
    expect(screen.getByText("1000")).toBeTruthy();
    expect(screen.getByText("2000")).toBeTruthy();
    expect(screen.getByText("Regressed beyond the gate: crashFreeSessions")).toBeTruthy();
    expect(screen.getByText("Stage 1 of 3")).toBeTruthy();
  });

  test("pause, advance and reschedule act at once", async () => {
    const calls: string[] = [];
    open("/2", { releases: { releases, rollouts: [rollout(ACTIVE)], calls } });
    fireEvent.click(await screen.findByRole("button", { name: "Pause" }));
    fireEvent.click(screen.getByRole("button", { name: "Advance to next stage" }));
    fireEvent.click(screen.getByRole("button", { name: "No end" }));
    await waitFor(() => expect(calls).toEqual(["pause:ro-1", "advance:ro-1", "reschedule:ro-1:clear"]));
  });

  test("a double click advances one stage, and the last stage has none after it", async () => {
    const calls: string[] = [];
    open("/2", { releases: { releases, rollouts: [rollout(ACTIVE)], calls } });
    const advance = await screen.findByRole("button", { name: "Advance to next stage" });
    fireEvent.click(advance);
    fireEvent.click(advance);
    await waitFor(() => expect(advance.getAttribute("aria-disabled")).not.toBe("true"));
    expect(calls).toEqual(["advance:ro-1"]);
    cleanup();
    open("/2", { releases: { releases, rollouts: [{ ...rollout(ACTIVE), stageIndex: 2 }], calls } });
    const last = await screen.findByRole("button", { name: "Advance to next stage" });
    expect(last.getAttribute("aria-disabled")).toBe("true");
  });

  test("resume is offered only while paused", async () => {
    open("/2", { releases: { releases, rollouts: [rollout(PAUSED)] } });
    const resume = await screen.findByRole("button", { name: "Resume" });
    expect(resume.getAttribute("aria-disabled")).not.toBe("true");
    expect(screen.getByRole("button", { name: "Pause" }).getAttribute("aria-disabled")).toBe("true");
  });

  test("a person without rollout.manage cannot act", async () => {
    open("/2", { releases: { releases, rollouts: [rollout(ACTIVE)] } }, ["app.read"]);
    const pause = await screen.findByRole("button", { name: "Pause" });
    expect(pause.getAttribute("aria-disabled")).toBe("true");
  });

  test("aborting a rollout sends nothing before the step-up verifies (D45)", async () => {
    const credential = stubAssertion();
    const calls: string[] = [];
    const stepUps: string[] = [];
    open("/2", { releases: { releases, rollouts: [rollout(ACTIVE)], calls }, security: { stepUps } });
    fireEvent.click(await screen.findByRole("button", { name: "Abort rollout" }));
    await screen.findByRole("button", { name: "Use security key or passkey" });
    expect(calls).toEqual([]);
    fireEvent.click(screen.getByRole("button", { name: "Use security key or passkey" }));
    await waitFor(() => expect(calls).toEqual(["abort:ro-1"]));
    expect(credential.get).toHaveBeenCalledTimes(1);
    expect(stepUps).toEqual(["begin", "complete:su-1"]);
  });

  test("rolling back asks for the step-up, then names the release (D45)", async () => {
    stubAssertion();
    const calls: string[] = [];
    open("/1", { releases: { releases, calls }, security: { stepUps: [] } });
    fireEvent.click(await screen.findByRole("button", { name: "Roll back to this release" }));
    fireEvent.click(await screen.findByRole("button", { name: "Use security key or passkey" }));
    await waitFor(() => expect(calls).toEqual(["rollback:1:production"]));
  });
});

describe("[STU-101] a release says what it is and where it acts", () => {
  test("names the plugins of its content with their bundles, and the app bundle", async () => {
    const versions = [
      { pluginKey: "", version: 1, bundleSha256: "aa11" },
      { pluginKey: "loans", version: 3, bundleSha256: "bb22" },
    ];
    open("/2", { releases: { releases, versions } });
    const table = await screen.findByRole("table", { name: "Content" });
    expect(within(table).getByText("App (theme, translations, settings)")).toBeTruthy();
    expect(within(table).getByText("loans").closest("tr")?.textContent).toBe("loans3bb22");
  });

  test("words its changes in the person's language, not in the server's (REL-081)", async () => {
    open("/2", { releases: { releases } });
    const table = await screen.findByRole("table", { name: "Changelog" });
    expect(within(table).getByText("home").closest("tr")?.textContent).toBe("AddedPageloanshome");
  });

  test("rolls back on the channel of its address and names the release it made (REL-006)", async () => {
    stubAssertion();
    const calls: string[] = [];
    open("/1?channel=beta", { releases: { releases, calls, channels: ["beta"] }, security: { stepUps: [] } });
    fireEvent.click(await screen.findByRole("button", { name: "Roll back to this release" }));
    fireEvent.click(await screen.findByRole("button", { name: "Use security key or passkey" }));
    const made = await screen.findByRole("link", { name: "Release 3" });
    expect(calls).toEqual(["rollback:1:beta"]);
    expect(made.getAttribute("href")).toContain("/releases/3?channel=beta");
  });

  test("a roll back the approval policy holds says so, with the server's reason (GOV-020)", async () => {
    stubAssertion();
    const reason = "PLX-8001 release:1@production needs approval (policy prod-four-eyes); request r1 was opened";
    open("/1", { releases: { releases, refuseAction: reason }, security: { stepUps: [] } });
    fireEvent.click(await screen.findByRole("button", { name: "Roll back to this release" }));
    fireEvent.click(await screen.findByRole("button", { name: "Use security key or passkey" }));
    await screen.findByText(/The roll back needs approval/);
    expect(screen.getByRole("link", { name: "Open Approvals" }).getAttribute("href")).toBe(
      `/o/${orgA}/approvals?app=app1`,
    );
    expect(screen.getByText(reason)).toBeTruthy();
    expect(screen.queryByRole("alert")).toBeNull();
  });

  test("the address of no release says so", async () => {
    open("/99", { releases: { releases } });
    await screen.findByText("This app has no such release.");
    cleanup();
    open("/abc", { releases: { releases } });
    await screen.findByText("This app has no such release.");
  });
});

describe("[REL-004] promote a release to another environment", () => {
  test("promotes the release unchanged after the step-up and says where it went", async () => {
    stubAssertion();
    const calls: string[] = [];
    open("/2", { releases: { releases, calls }, security: { stepUps: [] } });
    const panel = await screen.findByRole("region", { name: "Promote" });
    expect(within(panel).getByRole("combobox", { name: "Target environment" }).textContent).toContain("production");
    fireEvent.click(within(panel).getByRole("button", { name: "Promote release" }));
    expect(calls).toEqual([]);
    fireEvent.click(await screen.findByRole("button", { name: "Use security key or passkey" }));
    await waitFor(() => expect(calls).toEqual(["promote:2:env-prod:production"]));
    await within(panel).findByText("Release 2 is now on production.");
  });

  test("a promotion the approval policy holds says so, with the server's reason", async () => {
    stubAssertion();
    const reason = "PLX-8001 release:2@production needs approval (policy prod-four-eyes); request r1 was opened";
    open("/2", { releases: { releases, refusePromote: reason }, security: { stepUps: [] } });
    const panel = await screen.findByRole("region", { name: "Promote" });
    fireEvent.click(within(panel).getByRole("button", { name: "Promote release" }));
    fireEvent.click(await screen.findByRole("button", { name: "Use security key or passkey" }));
    await within(panel).findByText(/The promotion needs approval/);
    expect(within(panel).getByRole("link", { name: "Open Approvals" }).getAttribute("href")).toBe(
      `/o/${orgA}/approvals?app=app1`,
    );
    expect(within(panel).getByText(reason)).toBeTruthy();
    expect(within(panel).queryByRole("alert")).toBeNull();
  });

  test("a person without release.promote cannot promote", async () => {
    open("/2", { releases: { releases } }, ["app.read"]);
    const panel = await screen.findByRole("region", { name: "Promote" });
    expect(within(panel).getByRole("button", { name: "Promote release" }).getAttribute("aria-disabled")).toBe("true");
  });
});

describe("[REL-060] kill switch (A5, D46)", () => {
  test("lists the plugins switched off and switches one on again after the step-up", async () => {
    stubAssertion();
    const calls: string[] = [];
    open("/kill-switch", { releases: { releases, killed: ["loans"], calls }, security: { stepUps: [] } });
    await screen.findByText("loans");
    fireEvent.click(screen.getByRole("button", { name: "Switch on loans" }));
    fireEvent.click(await screen.findByRole("button", { name: "Use security key or passkey" }));
    await waitFor(() => expect(calls).toEqual(["unkill:loans"]));
    await screen.findByText("Nothing is switched off.");
  });

  test("acts on the channel of its address", async () => {
    stubAssertion();
    const calls: string[] = [];
    open("/kill-switch?channel=beta", { releases: { releases, calls, channels: ["beta"] }, security: { stepUps: [] } });
    fireEvent.change(await screen.findByLabelText("Plugin key"), { target: { value: "loans" } });
    fireEvent.click(screen.getByRole("button", { name: "Switch off" }));
    fireEvent.click(await screen.findByRole("button", { name: "Use security key or passkey" }));
    await waitFor(() => expect(calls).toEqual(["kill:loans:beta"]));
  });

  test("lists a page, a function or another thing switched off and switches it on again", async () => {
    stubAssertion();
    const calls: string[] = [];
    const switches = [{ scope: 2, target: "home" }];
    open("/kill-switch", { releases: { releases, switches, calls }, security: { stepUps: [] } });
    await screen.findByText("home");
    expect(screen.getByText("Page")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Switch on home" }));
    fireEvent.click(await screen.findByRole("button", { name: "Use security key or passkey" }));
    await waitFor(() => expect(calls).toEqual(["unkill:home"]));
    await screen.findByText("Nothing is switched off.");
  });

  test("warns about a key no plugin of the app has", async () => {
    open("/kill-switch", { releases: { releases } });
    fireEvent.change(await screen.findByLabelText("Plugin key"), { target: { value: "no-such-plugin" } });
    await screen.findByText(/This app has no plugin with the key no-such-plugin/);
  });

  test("a refused switch shows the server's reason (SRV-006)", async () => {
    stubAssertion();
    const reason = "PLX-8009 the environment is frozen";
    open("/kill-switch", { releases: { releases, refuseAction: reason }, security: { stepUps: [] } });
    fireEvent.change(await screen.findByLabelText("Plugin key"), { target: { value: "loans" } });
    fireEvent.click(screen.getByRole("button", { name: "Switch off" }));
    fireEvent.click(await screen.findByRole("button", { name: "Use security key or passkey" }));
    expect((await screen.findByRole("alert")).textContent).toContain(reason);
  });

  test("switching a plugin off is destructive and needs the step-up", async () => {
    stubAssertion();
    const calls: string[] = [];
    open("/kill-switch", { releases: { releases, calls }, security: { stepUps: [] } });
    fireEvent.change(await screen.findByLabelText("Plugin key"), { target: { value: "payments" } });
    fireEvent.click(screen.getByRole("button", { name: "Switch off" }));
    expect(calls).toEqual([]);
    fireEvent.click(await screen.findByRole("button", { name: "Use security key or passkey" }));
    await waitFor(() => expect(calls).toEqual(["kill:payments"]));
  });

  test("a person without killswitch.manage cannot switch anything, whatever else they may do", async () => {
    open("/kill-switch", { releases: { releases, killed: ["loans"] } }, ["app.read", "release.promote"]);
    const clear = await screen.findByRole("button", { name: "Switch on loans" });
    expect(clear.getAttribute("aria-disabled")).toBe("true");
  });
});
