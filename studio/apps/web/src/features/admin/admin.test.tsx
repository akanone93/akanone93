// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { afterEach, describe, expect, spyOn, test } from "bun:test";
import { Code } from "@connectrpc/connect";
import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { rememberApp } from "../../lib/current-app.ts";
import { orgA, renderApp, type Upstream } from "../../test-harness.tsx";

afterEach(() => {
  cleanup();
  // The app last opened lives in the browser's storage; each test starts without one.
  globalThis.localStorage?.clear();
});

const base = `/o/${orgA}/admin`;
const all = [
  "organization.manage",
  "members.manage",
  "teams.manage",
  "roles.manage",
  "restrictions.manage",
  "sso.manage",
  "tokens.manage",
  "sessions.manage",
  "audit.read",
  "audit.export",
  "compliance.report",
  "retention.manage",
  "limits.manage",
];
const open = (path: string, state: Upstream = {}) =>
  renderApp(`${base}${path}`, { permissions: all, ...state, admin: { calls: [], ...state.admin } });
const calls = (state: Upstream) => state.admin?.calls ?? [];
/** Chooses an option of an open Base UI select: it takes a choice once its open animation settles, from a full press. */
async function choose(option: HTMLElement): Promise<void> {
  await new Promise((resolve) => setTimeout(resolve, 300));
  fireEvent.pointerDown(option);
  fireEvent.mouseDown(option);
  fireEvent.pointerUp(option);
  fireEvent.mouseUp(option);
  fireEvent.click(option);
}
const type = (label: string | RegExp, value: string) =>
  fireEvent.change(screen.getByRole("textbox", { name: label }), { target: { value } });

async function chooseRole(name: string): Promise<void> {
  fireEvent.click(screen.getByRole("combobox", { name: "Role to grant" }));
  await choose(await screen.findByRole("option", { name }));
  await waitFor(() => expect(screen.getByRole("combobox", { name: "Role to grant" }).textContent).toContain(name));
}

describe("[STU-116] organisation administration", () => {
  test("O15 renames the organisation and the area's navigation lists every page", async () => {
    const state: Upstream = { admin: { calls: [] } };
    open("", state);
    const box = await screen.findByRole("textbox", { name: "Organisation name" });
    await waitFor(() => expect((box as HTMLInputElement).value).toBe("Alpha Org"));
    expect(screen.getByRole("link", { name: "Audit log" })).toBeTruthy();
    fireEvent.change(box, { target: { value: "Beta" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await screen.findByText("Saved.");
    expect(calls(state)).toEqual([`updateOrganization:{"id":"${orgA}","name":"Beta"}`]);
  });

  test("O32 lists an app's environments and one's secrets without their values, sets and deletes a secret", async () => {
    const state: Upstream = {
      admin: {
        calls: [],
        apps: [{ id: "app1", name: "Apply Register" }],
        secrets: { "env-dev": [{ key: "AR_GATEWAY_KEY", hint: "…x9Qa" }] },
      },
    };
    renderApp(`${base}/environments`, { permissions: [...all, "secrets.manage", "environment.manage"], ...state });
    await screen.findByText("AR_GATEWAY_KEY");
    expect(screen.getByText("…x9Qa")).toBeTruthy();
    expect(screen.getByRole("heading", { name: "Secrets of development" })).toBeTruthy();
    // The environment whose secrets are listed says so (row 235).
    expect(screen.getByRole("button", { name: "Shown below" }).getAttribute("aria-pressed")).toBe("true");
    fireEvent.change(screen.getByRole("textbox", { name: "Key" }), {
      target: { value: "AR_PARTNER_KEY" },
    });
    const value = screen.getByLabelText("Value") as HTMLInputElement;
    expect(value.type).toBe("password");
    fireEvent.change(value, { target: { value: "s3cret-value" } });
    fireEvent.click(screen.getByRole("button", { name: "Set secret" }));
    await waitFor(() =>
      expect(calls(state)).toContain('setSecret:{"environmentId":"env-dev","key":"AR_PARTNER_KEY","valueLength":12}'),
    );
    await waitFor(() => expect((screen.getByLabelText("Value") as HTMLInputElement).value).toBe(""));
    // Deleting a secret is confirmed first; nothing is deleted before (row 235).
    fireEvent.click(screen.getByRole("button", { name: "Delete" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Delete the secret AR_GATEWAY_KEY?" });
    expect(calls(state).some((c) => c.startsWith("deleteSecret:"))).toBe(false);
    fireEvent.click(within(dialog).getByRole("button", { name: "Delete" }));
    await waitFor(() =>
      expect(calls(state)).toContain('deleteSecret:{"environmentId":"env-dev","key":"AR_GATEWAY_KEY"}'),
    );
  });

  test("O32 opens on the app in use and keeps the chosen app and environment in the address", async () => {
    const state: Upstream = {
      permissions: [...all, "app.read", "secrets.manage"],
      admin: {
        calls: [],
        apps: [
          { id: "app1", name: "Demo" },
          { id: "app2", name: "Harbour" },
        ],
        secrets: { "env-prod": [{ key: "LIVE_KEY", hint: "…x9Qa" }] },
      },
    };
    rememberApp(orgA, "app2");
    const { router } = renderApp(`${base}/environments`, state);
    const app = () => screen.getByRole("combobox", { name: "App" }).textContent;
    await waitFor(() => expect(app()).toContain("Harbour"));
    expect(screen.getByRole("button", { name: "App: Harbour. Switch app" })).toBeTruthy();
    fireEvent.click(screen.getByRole("combobox", { name: "App" }));
    await choose(await screen.findByRole("option", { name: "Demo" }));
    await waitFor(() => expect(router.state.location.search).toEqual({ app: "app1" }));
    // The sidebar names the app whose secrets the page sets.
    await screen.findByRole("button", { name: "App: Demo. Switch app" });
    fireEvent.click(await screen.findByRole("button", { name: "Show secrets" }));
    await waitFor(() => expect(router.state.location.search).toEqual({ app: "app1", env: "production" }));
    const address = router.state.location.href;
    cleanup();
    renderApp(address, state);
    await screen.findByText("LIVE_KEY");
    expect(app()).toContain("Demo");
  });

  test("O32 creates an environment, and only with environment.manage", async () => {
    const state: Upstream = { admin: { calls: [], apps: [{ id: "app1", name: "Apply Register" }] } };
    renderApp(`${base}/environments`, { permissions: [...all, "secrets.manage", "environment.manage"], ...state });
    // The fields that create an environment open from their button (row 235).
    const open = await screen.findByRole("button", { name: "New environment" });
    await waitFor(() => expect(open.getAttribute("aria-disabled")).not.toBe("true"));
    fireEvent.click(open);
    const key = (await screen.findAllByRole("textbox", { name: "Key" }))[0] as HTMLElement;
    fireEvent.change(key, { target: { value: "qa" } });
    fireEvent.change(screen.getAllByRole("textbox", { name: "Name" })[0] as HTMLElement, { target: { value: "QA" } });
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Create environment" }).getAttribute("aria-disabled")).not.toBe("true"),
    );
    fireEvent.click(screen.getByRole("button", { name: "Create environment" }));
    await waitFor(() =>
      expect(calls(state)).toContain('createEnvironment:{"appId":"app1","key":"qa","name":"QA","production":false}'),
    );
    cleanup();
    renderApp(`${base}/environments`, { permissions: [...all, "secrets.manage"], ...state });
    await screen.findByRole("button", { name: "Set secret" });
    expect(screen.getByRole("button", { name: "New environment" }).getAttribute("aria-disabled")).toBe("true");
  });

  test("a page without its permission shows the forbidden page", async () => {
    renderApp(`${base}/members`, { permissions: [] });
    await screen.findByText("Your role does not include the permission this page needs.");
  });

  test("O16 preselects no role and asks for one before inviting", async () => {
    const state: Upstream = { admin: { calls: [], roles: [{ key: "admin", name: "Admin", permissions: [] }] } };
    open("/members", state);
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Invite" }).getAttribute("aria-disabled")).not.toBe("true"),
    );
    expect(screen.getByRole("combobox", { name: "Role to grant" }).textContent).toContain("Choose a role");
    type("Email address to invite", "new@example.org");
    fireEvent.click(screen.getByRole("button", { name: "Invite" }));
    await screen.findByRole("alert");
    expect(screen.getByRole("alert").textContent).toContain("Choose a role");
    expect(calls(state)).toEqual([]);
  });

  test("O16 says that an address is already a member, links to them and changes nothing", async () => {
    const state: Upstream = {
      admin: {
        calls: [],
        roles: [{ key: "viewer", name: "Viewer", permissions: [] }],
        members: [{ userId: "u2", displayName: "Grace", email: "grace@example.org", role: "admin" }],
      },
    };
    open("/members", state);
    await screen.findByRole("link", { name: "Grace" });
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Invite" }).getAttribute("aria-disabled")).not.toBe("true"),
    );
    await chooseRole("Viewer");
    type("Email address to invite", " Grace@Example.org ");
    fireEvent.click(screen.getByRole("button", { name: "Invite" }));
    const link = await screen.findByRole("link", { name: "Open this member" });
    expect(link.getAttribute("href")).toBe(`${base}/members/u2`);
    expect(screen.getByRole("alert").textContent).toContain("already a member");
    expect(calls(state)).toEqual([]);
  });

  test("O16 lists members and shows an invitation once, never again", async () => {
    const state: Upstream = {
      admin: {
        calls: [],
        secret: "invite-secret-1",
        roles: [{ key: "editor", name: "Editor", permissions: [] }],
        members: [{ userId: "u2", displayName: "Grace", email: "grace@example.org", role: "editor" }],
      },
    };
    open("/members", state);
    await screen.findByRole("link", { name: "Grace" });
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Invite" }).getAttribute("aria-disabled")).not.toBe("true"),
    );
    // A member's role reads as its name, not its key (build log row 312).
    await screen.findByRole("cell", { name: "Editor" });
    const { happyDOM } = window as unknown as { readonly happyDOM: { readonly setURL: (url: string) => void } };
    const before = window.location.href;
    happyDOM.setURL("https://studio.example.org/");
    await chooseRole("Editor");
    type("Email address to invite", "new@example.org");
    fireEvent.click(screen.getByRole("button", { name: "Invite" }));
    // The link to send, not the bare code, with a word on what it is for and a way to copy it.
    const link = "https://studio.example.org/invite/invite-secret-1";
    await screen.findByText(link);
    expect(screen.getByText(/Send this link to the person you invited/)).toBeDefined();
    const copy = spyOn(navigator.clipboard, "writeText").mockResolvedValue();
    fireEvent.click(screen.getByRole("button", { name: "Copy link" }));
    await screen.findByText("Link copied");
    expect(copy).toHaveBeenCalledWith(link);
    copy.mockRestore();
    expect(calls(state)).toEqual(['addMember:{"email":"new@example.org","role":"editor"}']);
    fireEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    await waitFor(() => expect(screen.queryByText(link) === null).toBe(true));
    happyDOM.setURL(before);
  });

  test("O16 removes a member only after the person types the confirmation", async () => {
    const state: Upstream = {
      admin: {
        calls: [],
        members: [{ userId: "u2", displayName: "Grace", email: "grace@example.org", role: "editor" }],
      },
    };
    open("/members", state);
    fireEvent.click(await screen.findByRole("button", { name: "Remove member" }));
    const confirm = await screen.findByRole("textbox");
    expect(calls(state)).toEqual([]);
    fireEvent.change(confirm, { target: { value: "grace@example.org" } });
    fireEvent.click(screen.getByRole("button", { name: "Confirm" }));
    await waitFor(() => expect(calls(state)).toEqual(['removeMember:{"userId":"u2"}']));
  });

  test("O17 shows a member's grants, restrictions and sessions and adds a grant", async () => {
    const state: Upstream = {
      admin: {
        calls: [],
        members: [{ userId: "u2", displayName: "Grace", email: "grace@example.org", role: "editor" }],
        roles: [{ key: "editor", name: "Editor", permissions: [] }],
        grants: [{ id: "g1", userId: "u2", role: "editor", scope: "organization" }],
        restrictions: [
          { id: "r1", subjectKind: "user", subjectId: "u2", patterns: ["release.*"], reason: "contractor" },
        ],
        sessions: [{ id: "s1", userId: "u2", clientKind: "browser" }],
      },
    };
    open("/members/u2", state);
    await screen.findByRole("heading", { name: "Grace" });
    await screen.findByText("release.*");
    await screen.findByRole("cell", { name: "Editor" });
    expect(screen.getByText("browser")).toBeTruthy();
    expect(screen.getAllByRole("link", { name: "Explain access" }).length).toBe(2);
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Add grant" }).getAttribute("aria-disabled")).not.toBe("true"),
    );
    fireEvent.click(screen.getByRole("button", { name: "Add grant" }));
    await waitFor(() =>
      expect(calls(state)).toEqual([
        'createGrant:{"userId":"u2","teamId":"","role":"editor","scope":"organization","appId":""}',
      ]),
    );
  });

  test("O18 and O19 create a team and show a team's members", async () => {
    const state: Upstream = { admin: { calls: [], teams: [{ id: "t1", key: "core", name: "Core" }] } };
    open("/teams", state);
    await screen.findByRole("link", { name: "Core" });
    type("Key", "ops");
    type("Name", "Operations");
    fireEvent.click(screen.getByRole("button", { name: "Create team" }));
    await waitFor(() => expect(calls(state)).toEqual(['createTeam:{"key":"ops","name":"Operations"}']));
    cleanup();
    open("/teams/t1", {
      admin: {
        teams: [{ id: "t1", key: "core", name: "Core" }],
        members: [{ userId: "u3", displayName: "Linus", email: "l@example.org", role: "editor" }],
      },
    });
    await screen.findByRole("heading", { name: "Core" });
    await screen.findByText("l@example.org");
  });

  test("O20 lists predefined and custom roles", async () => {
    open("/roles", {
      admin: {
        license: { state: "valid", features: ["custom-roles"] },
        roles: [
          { key: "owner", name: "Owner", predefined: true, permissions: [] },
          { key: "qa", name: "QA", permissions: [] },
        ],
      },
    });
    await screen.findByRole("link", { name: "Owner" });
    expect(screen.getByRole("link", { name: "QA" })).toBeTruthy();
    expect(screen.getByRole("link", { name: "New role" })).toBeTruthy();
  });

  test("O20 says custom roles need a licence before anything is typed, and the builder stays locked [GOV-033]", async () => {
    for (const license of [
      { state: "absent" },
      { state: "valid", features: ["saml"] },
      { state: "expired", features: ["custom-roles"] },
    ]) {
      open("/roles", {
        admin: { license, roles: [{ key: "owner", name: "Owner", predefined: true, permissions: [] }] },
      });
      await screen.findByRole("link", { name: "Owner" });
      expect(await screen.findByRole("note")).toBeTruthy();
      expect(screen.getByRole("note").textContent).toContain("Custom roles need an enterprise licence");
      expect(screen.getByRole("link", { name: "See the licence" })).toBeTruthy();
      expect(screen.queryByRole("link", { name: "New role" })).toBeNull();
      cleanup();
    }
    const state: Upstream = {
      admin: { calls: [], license: { state: "absent" }, permissions: [{ name: "release.publish" }] },
    };
    open("/roles/new", state);
    await screen.findByRole("note");
    expect(screen.getByRole("button", { name: "Save" }).getAttribute("aria-disabled")).toBe("true");
    expect(calls(state)).toEqual([]);
  });

  test("O21 builds a role from the catalogue tree (area, feature, action) and saves the chosen permissions", async () => {
    const state: Upstream = {
      admin: {
        calls: [],
        permissions: [
          { name: "release.publish", description: "Publish" },
          { name: "function.deploy.production", stepUp: true },
          { name: "function.deploy", description: "Deploy" },
        ],
      },
    };
    state.admin = { ...state.admin, license: { state: "valid", features: ["custom-roles"] } };
    open("/roles/new", state);
    await screen.findByRole("group", { name: "function" });
    expect(screen.getByRole("group", { name: "release" })).toBeTruthy();
    type("Key", "deployer");
    type("Name", "Deployer");
    fireEvent.click(screen.getByRole("checkbox", { name: "function.deploy" }));
    fireEvent.click(screen.getByRole("checkbox", { name: "release.publish" }));
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() =>
      expect(calls(state)).toEqual([
        'createRole:{"key":"deployer","name":"Deployer","permissions":["function.deploy","release.publish"]}',
      ]),
    );
  });

  test("O21 locks a predefined role", async () => {
    open("/roles/owner", {
      admin: {
        permissions: [{ name: "release.publish" }],
        roles: [{ key: "owner", name: "Owner", predefined: true, permissions: ["release.publish"] }],
      },
    });
    await screen.findByText("Predefined roles cannot be changed.");
    expect(screen.getByRole("button", { name: "Save" }).getAttribute("aria-disabled")).toBe("true");
    expect(screen.getByRole("checkbox", { name: "release.publish" }).hasAttribute("disabled")).toBe(true);
  });

  test("O22 adds a restriction with its patterns and removes one", async () => {
    const state: Upstream = {
      admin: {
        calls: [],
        restrictions: [
          { id: "r1", subjectKind: "team", subjectId: "t1", patterns: ["function.*"], reason: "no functions" },
        ],
        teams: [
          { id: "t1", key: "mobile", name: "Mobile" },
          { id: "t9", key: "contractors", name: "Contractors" },
        ],
        members: [{ userId: "u2", displayName: "Grace", email: "grace@example.org", role: "editor" }],
      },
    };
    open("/restrictions", state);
    await screen.findByText("function.*");
    // The list names the team instead of showing its identifier.
    expect(await screen.findByText("Team · Mobile")).toBeTruthy();
    // The target is chosen by name: the organisation, a team or a person.
    fireEvent.click(screen.getByRole("combobox", { name: "Applies to" }));
    expect(await screen.findByRole("option", { name: "Person · Grace" })).toBeTruthy();
    const team = await screen.findByRole("option", { name: "Team · Contractors" });
    await choose(team);
    type("Permission patterns (comma-separated)", "release.publish, function.*");
    type("Reason", "contractors");
    fireEvent.click(screen.getByRole("button", { name: "Add restriction" }));
    await waitFor(() =>
      expect(calls(state)).toEqual([
        'createRestriction:{"kind":"team","subject":"t9","patterns":["release.publish","function.*"],"reason":"contractors"}',
      ]),
    );
    fireEvent.click(screen.getAllByRole("button", { name: "Remove" })[0] as HTMLElement);
    await waitFor(() => expect(calls(state)).toContain('deleteRestriction:{"id":"r1"}'));
  });

  test("O22 limits a restriction to one app and environment, and lists where each applies [GOV-006]", async () => {
    const state: Upstream = {
      admin: {
        calls: [],
        apps: [{ id: "app1", name: "Apply Register" }],
        teams: [{ id: "t1", key: "orgs", name: "Orgs" }],
        restrictions: [
          {
            id: "r1",
            subjectKind: "team",
            subjectId: "t1",
            patterns: ["release.*"],
            reason: "production is the release managers'",
            appId: "app1",
            environment: "production",
          },
          { id: "r2", subjectKind: "organization", subjectId: "", patterns: ["function.*"], reason: "no functions" },
        ],
      },
    };
    open("/restrictions", state);
    await screen.findByText("Apply Register › production");
    const rows = screen.getAllByRole("row").map((r) => r.textContent ?? "");
    expect(rows.find((r) => r.includes("function.*"))).toContain("Every app");
    // An environment is chosen within an app, so the server never gets an environment without its app.
    fireEvent.click(screen.getByRole("combobox", { name: "In app" }));
    await choose(await screen.findByRole("option", { name: "Apply Register" }));
    fireEvent.click(screen.getByRole("combobox", { name: "In environment" }));
    await choose(await screen.findByRole("option", { name: "production" }));
    type("Permission patterns (comma-separated)", "secrets.manage");
    type("Reason", "production secrets");
    fireEvent.click(screen.getByRole("button", { name: "Add restriction" }));
    await waitFor(() =>
      expect(calls(state)).toEqual([
        'createRestriction:{"kind":"organization","subject":"","patterns":["secrets.manage"],"reason":"production secrets","app":"app1","environment":"production"}',
      ]),
    );
  });

  test("O23 explains an allow naming the grant and a deny naming the restriction", async () => {
    open("/access?user=u2&permission=release.publish", {
      admin: {
        explain: { decision: "allow", allowingGrantIds: ["g1", "g2", "m9"] },
        grants: [
          { id: "g1", userId: "u2", role: "release_manager", scope: "app", appId: "app1" },
          { id: "g2", teamId: "t1", role: "editor", scope: "organization" },
        ],
        teams: [{ id: "t1", key: "orgs", name: "Orgs" }],
        apps: [{ id: "app1", name: "Apply Register" }],
      },
    });
    await screen.findByText("Allowed");
    // A grant it can read is named by its role, where it applies and the team it comes through; anything else keeps
    // its identifier.
    expect(
      await screen.findByText(
        "Granted by: release_manager in Apply Register; editor in Organisation, through team Orgs; m9",
      ),
    ).toBeTruthy();
    cleanup();
    open("/access?user=u2&permission=release.publish&app=app1&env=production", {
      admin: {
        explain: { decision: "deny", removingRestrictionIds: ["r7"] },
        apps: [{ id: "app1", name: "Apply Register" }],
        restrictions: [
          {
            id: "r7",
            subjectKind: "team",
            subjectId: "t1",
            patterns: ["release.publish"],
            reason: "designers",
            appId: "app1",
            environment: "production",
          },
        ],
      },
    });
    await screen.findByText("Denied");
    expect(
      await screen.findByText("Removed by restriction: release.publish in Apply Register › production (designers)"),
    ).toBeTruthy();
  });

  test("O23 asks by name: person, permission, app and environment, and says why a question is refused", async () => {
    const explained: NonNullable<Upstream["explained"]> = [];
    open("/access", {
      explained,
      admin: {
        members: [{ userId: "u2", displayName: "Grace", email: "grace@example.org", role: "editor" }],
        permissions: [{ name: "release.publish" }, { name: "secrets.manage" }],
        apps: [{ id: "app1", name: "Apply Register" }],
      },
    });
    const explain = await screen.findByRole("button", { name: "Explain" });
    expect(explain.getAttribute("aria-disabled")).toBe("true");
    fireEvent.click(screen.getByRole("combobox", { name: "Person" }));
    await choose(await screen.findByRole("option", { name: "Grace" }));
    fireEvent.click(screen.getByRole("combobox", { name: "Permission" }));
    await choose(await screen.findByRole("option", { name: "release.publish" }));
    fireEvent.click(screen.getByRole("combobox", { name: "In app" }));
    await choose(await screen.findByRole("option", { name: "Apply Register" }));
    fireEvent.click(screen.getByRole("combobox", { name: "In environment" }));
    await choose(await screen.findByRole("option", { name: "production" }));
    fireEvent.click(screen.getByRole("button", { name: "Explain" }));
    await screen.findByText("Denied");
    expect(explained).toEqual([
      { permission: "release.publish", userId: "u2", appId: "app1", environment: "production" },
    ]);
    cleanup();
    // A refused question says what kind of refusal it is, with the server's code, not a bare "failed to load".
    open("/access?user=u2&permission=release.publish", {
      admin: { refused: { explainAccess: [Code.PermissionDenied, "PLX-8030: members.read is required"] } },
    });
    expect(await screen.findByText("You don't have access")).toBeTruthy();
    expect(screen.getByText("Error PLX-8030")).toBeTruthy();
  });

  test("O24 lists providers and shows a new SCIM secret once", async () => {
    const state: Upstream = {
      admin: {
        calls: [],
        secret: "scim-secret-1",
        providers: [{ id: "p1", name: "Okta", kind: "oidc", enabled: true }],
        scimTokens: [{ id: "s1", name: "directory", prefix: "scim_ab" }],
      },
    };
    open("/sso", state);
    await screen.findByText("Okta");
    type("Token name", "hr");
    fireEvent.click(screen.getByRole("button", { name: "Create SCIM token" }));
    await screen.findByText("scim-secret-1");
    fireEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    await waitFor(() => expect(screen.queryByText("scim-secret-1") === null).toBe(true));
    fireEvent.click(screen.getByRole("button", { name: "Rotate" }));
    await screen.findByText("scim-secret-1");
    expect(calls(state)).toEqual(['createScimToken:{"name":"hr"}', 'rotateScimToken:{"id":"s1"}']);
  });

  test("O25 creates a token (D72), shows the secret once and revokes a token", async () => {
    const state: Upstream = {
      admin: { calls: [], secret: "plx_secret_value", tokens: [{ id: "k1", name: "ci", prefix: "plx_ab" }] },
    };
    open("/tokens", state);
    await screen.findByText("plx_ab");
    type("Token name", "deploy");
    fireEvent.change(screen.getAllByRole("textbox", { name: "Scopes (comma-separated)" })[0] as HTMLElement, {
      target: { value: "release.publish" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Create token" }));
    await screen.findByText("plx_secret_value");
    expect(calls(state)).toEqual([
      'createAccessToken:{"name":"deploy","scopes":["release.publish"],"ttlSeconds":"2592000"}',
    ]);
    fireEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    await waitFor(() => expect(screen.queryByText("plx_secret_value") === null).toBe(true));
    fireEvent.click(screen.getByRole("button", { name: "Revoke" }));
    await waitFor(() => expect(calls(state)).toContain('revokeAccessToken:{"id":"k1"}'));
    expect(document.body.textContent).not.toContain("plx_secret_value");
  });

  test("O25 adds a workload identity", async () => {
    const state: Upstream = { admin: { calls: [] } };
    open("/tokens", state);
    await screen.findByText("Workload identities");
    type("Issuer", "https://ci.example.org");
    type("Audience", "plux");
    type("Subject pattern", "repo:acme/*");
    const scopes = screen.getAllByRole("textbox", { name: "Scopes (comma-separated)" });
    fireEvent.change(scopes[1] as HTMLElement, { target: { value: "release.publish" } });
    fireEvent.click(screen.getByRole("button", { name: "Add workload identity" }));
    await waitFor(() =>
      expect(calls(state)).toEqual([
        'createWorkloadIdentity:{"issuer":"https://ci.example.org","audience":"plux","subject":"repo:acme/*"}',
      ]),
    );
  });

  test("O26 revokes a session", async () => {
    const state: Upstream = { admin: { calls: [], sessions: [{ id: "s1", userId: "u2", clientKind: "browser" }] } };
    open("/sessions", state);
    fireEvent.click(await screen.findByRole("button", { name: "Revoke" }));
    await waitFor(() => expect(calls(state)).toEqual(['revokeSession:{"id":"s1"}']));
  });

  test("a refused change says the server's code and reason, not only that it failed [SRV-006]", async () => {
    const state: Upstream = {
      admin: {
        calls: [],
        teams: [],
        refused: { createTeam: [Code.PermissionDenied, "PLX-8030: teams.manage is required"] },
      },
    };
    open("/teams", state);
    await screen.findByRole("button", { name: "Create team" });
    type("Key", "ops");
    type("Name", "Operations");
    fireEvent.click(screen.getByRole("button", { name: "Create team" }));
    expect(await screen.findByText("PLX-8030: teams.manage is required")).toBeTruthy();
  });

  test("a page the server refuses says why and how past it: step-up, licence, second factor [SEC-103] [GOV-005]", async () => {
    open("/sessions", {
      admin: {
        calls: [],
        refused: { listSessions: [Code.PermissionDenied, "PLX-6200: sessions.manage requires a recent step-up"] },
      },
    });
    expect(await screen.findByText("Confirm it's you")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Confirm with passkey" })).toBeTruthy();
    expect(screen.getByText("Error PLX-6200")).toBeTruthy();
    cleanup();

    open("/sso", {
      admin: {
        calls: [],
        providers: [{ id: "p1", name: "Okta", kind: "oidc", enabled: true }],
        refused: { listScimTokens: [Code.PermissionDenied, "PLX-8600: SCIM is not licensed"] },
      },
    });
    // The providers still show; only the SCIM section is refused, with the way to the licence.
    expect(await screen.findByText("Okta")).toBeTruthy();
    expect(screen.getByText("Not included in your licence")).toBeTruthy();
    expect(screen.getByRole("link", { name: "View licence" })).toBeTruthy();
    cleanup();

    open("/compliance", {
      admin: {
        calls: [],
        refused: { listComplianceReports: [Code.Unauthenticated, "PLX-8011: a second factor is required"] },
      },
    });
    expect(await screen.findByText("A second factor is required")).toBeTruthy();
  });

  test("a page that needs a second factor leads a person who has none to add a security key [SEC-103]", async () => {
    open("/restrictions", {
      identity: { factors: [], calls: [] },
      admin: {
        calls: [],
        refused: { listRestrictions: [Code.PermissionDenied, "PLX-8011: a second factor is required"] },
      },
    });
    expect(await screen.findByText("Add a security key to open this page")).toBeTruthy();
    expect(screen.getByRole("link", { name: "Add a security key" }).getAttribute("href")).toBe("/me/security-keys");
    expect(screen.queryByText("A second factor is required")).toBeNull();
  });

  test("O27 sends the action and resource filters to the server and filters the actor in the browser", async () => {
    const state: Upstream = {
      admin: {
        calls: [],
        audit: [
          {
            id: "a1",
            action: "role.create",
            actor: "Ada",
            targetKind: "role",
            targetId: "qa",
            atMs: Date.UTC(2026, 0, 5),
          },
          {
            id: "a2",
            action: "role.create",
            actor: "Grace",
            targetKind: "role",
            targetId: "qa",
            atMs: Date.UTC(2026, 0, 6),
          },
        ],
      },
    };
    open("/audit?action=role.create&actor=grace", state);
    await screen.findByText("Grace");
    // The sidebar names the signed-in person (Ada); the audit rows are in the page's main region.
    expect(within(screen.getByRole("main")).queryByText("Ada")).toBeNull();
    expect(calls(state)[0]).toBe('listAuditEntries:{"filter":"action = \\"role.create\\"","orderBy":"sequence desc"}');
    expect(screen.getByRole("button", { name: "Export CSV" })).toBeTruthy();
  });

  /** An audit log of `count` entries, one a day from 1 January 2026 on, read in pages of `size`. */
  const auditLog = (count: number, size: number): Upstream => ({
    admin: {
      calls: [],
      auditPageSize: size,
      audit: Array.from({ length: count }, (_, i) => ({
        id: `a${i + 1}`,
        action: "role.create",
        actor: "Grace",
        targetKind: "role",
        targetId: `role-${i + 1}`,
        atMs: Date.UTC(2026, 0, 1 + i, 12),
      })),
    },
  });
  const auditReads = (state: Upstream) => calls(state).filter((c) => c.startsWith("listAuditEntries")).length;

  test("O27 reads on through the log until the chosen dates are covered [SEC-140]", async () => {
    const state = auditLog(12, 2);
    open("/audit?from=2026-01-04&to=2026-01-05", state);
    expect(await screen.findByRole("cell", { name: "role role-5" })).toBeTruthy();
    expect(screen.getByRole("cell", { name: "role role-4" })).toBeTruthy();
    expect(screen.queryByRole("cell", { name: "role role-6" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Load more" })).toBeNull();
    // 12 to 11, 10 to 9, 8 to 7, 6 to 5 and 4 to 3, whose last entry is older than the range: the last page is not read.
    expect(auditReads(state)).toBe(5);
  });

  test("O27 exports every entry of the filters, not only the loaded rows [SEC-140]", async () => {
    const files: Blob[] = [];
    const created = spyOn(URL, "createObjectURL").mockImplementation((blob) => {
      files.push(blob as Blob);
      return "blob:audit";
    });
    try {
      open("/audit?actor=grace", auditLog(450, 100));
      await screen.findByRole("cell", { name: "role role-450" });
      expect(screen.queryByRole("cell", { name: "role role-1" })).toBeNull();
      fireEvent.click(screen.getByRole("button", { name: "Export CSV" }));
      await waitFor(() => expect(files.length).toBe(1));
      const rows = (await files[0]?.text())?.split("\r\n") ?? [];
      expect(rows.length).toBe(451);
      expect(rows.at(-1)).toContain('"role role-1"');
      expect(screen.queryByText(/The file is not complete/)).toBeNull();
    } finally {
      created.mockRestore();
    }
  });

  test("O27 says so when a search or an export stops before the end of the log [SEC-140]", async () => {
    const created = spyOn(URL, "createObjectURL").mockReturnValue("blob:audit");
    try {
      const state = auditLog(500, 1);
      open("/audit?to=2026-01-01", state);
      expect(await screen.findByText(/The search stopped before the end of the log/)).toBeTruthy();
      expect(auditReads(state)).toBe(200);
      fireEvent.click(screen.getByRole("button", { name: "Export CSV" }));
      expect(await screen.findByText(/The file is not complete/)).toBeTruthy();
      expect(auditReads(state)).toBe(400);
      fireEvent.click(screen.getByRole("button", { name: "Load more" }));
      await waitFor(() => expect(auditReads(state)).toBe(600));
      fireEvent.click(await screen.findByRole("button", { name: "Load more" }));
      expect(await screen.findByRole("cell", { name: "role role-1" })).toBeTruthy();
      expect(screen.queryByText(/The search stopped before the end of the log/)).toBeNull();
    } finally {
      created.mockRestore();
    }
  });

  test("O27 says why the export destinations are not shown instead of showing none", async () => {
    open("/audit", {
      admin: {
        refused: {
          listExportDestinations: [Code.PermissionDenied, "PLX-6201: the last step-up is more than 5 minutes old"],
        },
      },
    });
    expect(await screen.findByText("Error PLX-6201")).toBeTruthy();
  });

  test("O27 adds an export destination; without the licence only syslog is offered, and a key is not kept", async () => {
    const state: Upstream = { admin: { calls: [], license: { state: "absent" } } };
    open("/audit", state);
    const form = await screen.findByRole("form", { name: "New export destination" });
    expect(await within(form).findByText(/CEF, OTLP logs and signed webhooks need an enterprise licence/)).toBeTruthy();
    fireEvent.click(within(form).getByRole("combobox", { name: "Kind" }));
    expect(await screen.findByRole("option", { name: "Syslog (RFC 5424)" })).toBeTruthy();
    expect(screen.queryByRole("option", { name: "CEF" })).toBeNull();
    fireEvent.keyDown(document.activeElement ?? document.body, { key: "Escape" });
    fireEvent.change(within(form).getByRole("textbox", { name: "Name" }), { target: { value: "siem" } });
    fireEvent.change(within(form).getByRole("textbox", { name: "Address" }), {
      target: { value: "siem.example.com:6514" },
    });
    const key = within(form).getByRole("textbox", { name: "Client private key (PEM, optional)" });
    fireEvent.change(key, { target: { value: "a key in PEM" } });
    fireEvent.click(within(form).getByRole("button", { name: "Add destination" }));
    await waitFor(() => expect(calls(state).some((c) => c.startsWith("createExportDestination"))).toBe(true));
    expect(calls(state).find((c) => c.startsWith("createExportDestination"))).toBe(
      'createExportDestination:{"name":"siem","kind":"syslog","address":"siem.example.com:6514","allowPrivate":false,"clientKey":true,"signingSecret":false}',
    );
    expect(await screen.findByRole("cell", { name: "Syslog (RFC 5424)" })).toBeTruthy();
    await waitFor(() => expect((key as HTMLTextAreaElement).value).toBe(""));
  });

  test("O28 creates a compliance report for a period", async () => {
    const state: Upstream = {
      admin: {
        calls: [],
        license: { state: "grace", features: ["compliance-reports"] },
        reports: [{ id: "c1", changes: 4, signed: true }],
      },
    };
    open("/compliance", state);
    await screen.findByText("4");
    fireEvent.change(screen.getByLabelText("Period from"), { target: { value: "2026-01-01" } });
    fireEvent.change(screen.getByLabelText("Period to"), { target: { value: "2026-01-31" } });
    fireEvent.click(screen.getByRole("button", { name: "Create report" }));
    await waitFor(() =>
      expect(calls(state)).toEqual(['createComplianceReport:{"from":"1767225600","to":"1769817600"}']),
    );
  });

  test("O28 says reports need a licence in place of the form; earlier reports stay listed [GOV-033]", async () => {
    open("/compliance", { admin: { license: { state: "absent" }, reports: [{ id: "c1", changes: 4, signed: true }] } });
    await screen.findByText("4");
    expect((await screen.findByRole("note")).textContent).toContain("Compliance reports need an enterprise licence");
    expect(screen.queryByLabelText("Period from")).toBeNull();
  });

  test("O29 sets a retention period", async () => {
    const state: Upstream = { admin: { calls: [], retention: [{ dataClass: "telemetry", days: 30 }] } };
    open("/retention", state);
    await screen.findAllByText("telemetry");
    fireEvent.change(screen.getByLabelText("Days to keep (0: no limit)"), { target: { value: "60" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() =>
      expect(calls(state)).toEqual(['setRetention:{"dataClass":"telemetry","days":60,"immediate":false}']),
    );
  });

  test("O29 names the data classes, and says when one is kept without limit", async () => {
    const settings = [
      { dataClass: "raw_events", days: 395 },
      { dataClass: "rollups", days: 0 },
      { dataClass: "audit_production", days: 3653 },
    ];
    open("/retention", { admin: { retention: settings } });
    const table = await screen.findByRole("table", { name: "Retention" });
    const rows = within(table).getAllByRole("row").slice(1);
    expect(
      rows.map((r) =>
        within(r)
          .getAllByRole("cell")
          .map((c) => c.textContent),
      ),
    ).toEqual([
      ["Raw events", "395 days", "Yes"],
      ["Rollups", "No limit", "Yes"],
      ["Production audit log", "3,653 days", "Yes"],
    ]);
    expect(screen.getByRole("combobox", { name: "Data class" }).textContent).toContain("Raw events");
  });

  test("O30 says that there is no licence, without an expiry or other empty lines", async () => {
    open("/license", { admin: { license: { state: "absent" } } });
    await screen.findByText("No licence");
    expect(screen.queryByText("absent") === null).toBe(true);
    expect(screen.getAllByRole("term").map((t) => t.textContent)).toEqual(["State"]);
  });

  test("O30 shows the licence and disables the upload for anyone but an installation administrator", async () => {
    open("/license", { admin: { license: { state: "valid", licenseId: "lic-1", organization: "Acme" } } });
    await screen.findByText("lic-1");
    expect(screen.getByRole("button", { name: "Upload a licence" }).getAttribute("aria-disabled")).toBe("true");
  });

  test("O30 uploads a licence file as an installation administrator (§4.3 #23)", async () => {
    const state: Upstream = { installationAdmin: true, admin: { calls: [], license: { state: "absent" } } };
    open("/license", state);
    const input = await screen.findByLabelText("Licence file");
    const file = new File([new Uint8Array([1, 2, 3, 4])], "licence.plxlic");
    fireEvent.change(input, { target: { files: [file] } });
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Upload a licence" }).getAttribute("aria-disabled")).not.toBe("true"),
    );
    fireEvent.click(screen.getByRole("button", { name: "Upload a licence" }));
    await waitFor(() => expect(calls(state)).toEqual(['installLicense:{"bytes":4}']));
  });

  test("O31 sets a limit override within the registry maximum", async () => {
    const state: Upstream = {
      admin: {
        calls: [],
        limits: [{ key: "asset.fileSize", unit: "bytes", value: 0n, effective: 100n, hardMax: 500n }],
      },
    };
    open("/limits", state);
    const input = await screen.findByRole("textbox", { name: "Override asset.fileSize" });
    fireEvent.change(input, { target: { value: "900" } });
    expect(screen.getByRole("button", { name: "Save" }).getAttribute("aria-disabled")).toBe("true");
    fireEvent.change(input, { target: { value: "300" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(calls(state)).toEqual(['setOrganizationLimit:{"key":"asset.fileSize","value":"300"}']));
  });

  test("a failing read shows the error state", async () => {
    open("/sessions", { admin: { failing: true } });
    await screen.findByText("This could not be loaded.");
  });
});
