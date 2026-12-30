// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { afterEach, describe, expect, mock, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor } from "@testing-library/react";
import { orgA, renderApp, type Upstream } from "../../test-harness.tsx";
import { pageVariantsOf } from "../plugin-canvas/variants.ts";
import { bindProp, propIn, variantNames, variantPage, variantPageKey, wrapInVariants } from "./author.ts";
import {
  buildDocument,
  declaredUserAttributes,
  initialDraft,
  pageTarget,
  parseAttributes,
  problems,
  propTarget,
  propValue,
} from "./experiments.schema.ts";
import { declaredFlags, flagTypeOf } from "./flags-page.tsx";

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
}

const base = `/o/${orgA}/apps/app1/experiments`;
const all = ["app.read", "experiments.manage", "flags.manage"];
const DRAFT = 1;
const RUNNING = 2;
const definition = {
  scope: "prop",
  variants: [
    { name: "control", weight: 50, control: true },
    { name: "bold", weight: 50 },
  ],
};
const experiments = [
  { id: "e1", key: "ctaLabel", state: RUNNING, definition },
  { id: "e2", key: "heroLayout", state: DRAFT, definition },
];

const open = (path: string, state: Upstream, permissions = all) =>
  renderApp(`${base}${path}`, { permissions, ...state });
const click = (name: string) => fireEvent.click(screen.getByRole("button", { name }));
const type = (label: string, value: string) => fireEvent.change(screen.getByLabelText(label), { target: { value } });

describe("[STU-103] experiments list (A6)", () => {
  test("lists experiments with their state", async () => {
    open("", { experiments: { experiments } });
    await screen.findByRole("link", { name: "ctaLabel" });
    expect(screen.getByRole("link", { name: "heroLayout" })).toBeTruthy();
    expect(screen.getByText("Running")).toBeTruthy();
  });

  test("filters by ?status", async () => {
    open("?status=1", { experiments: { experiments } });
    await screen.findByRole("link", { name: "heroLayout" });
    expect(screen.queryByRole("link", { name: "ctaLabel" })).toBeNull();
  });

  test("shows the empty and the error state", async () => {
    open("", { experiments: { experiments: [] } });
    await screen.findByText("No experiments yet.");
    cleanup();
    open("", { experiments: { experiments: [], failing: true } });
    await screen.findByRole("alert");
  });
});

describe("[ABT-001] new experiment wizard (A7)", () => {
  test("takes the canvas selection as its subject and creates the experiment", async () => {
    const calls: string[] = [];
    open("/new?target=n1,n2", { experiments: { experiments: [], calls } });
    expect(((await screen.findByLabelText("Subject of the experiment")) as HTMLInputElement).value).toBe("n1,n2");
    type("Experiment key", "ctaLabel");
    for (const step of ["Variants", "Allocation", "Targeting", "Metrics", "Schedule"]) {
      click("Next");
      await screen.findByRole("heading", { name: step });
    }
    expect(screen.getByRole("button", { name: "Create experiment" }).getAttribute("aria-disabled")).toBe("true");
    click("Back");
    fireEvent.change(await screen.findByLabelText("Primary metric event"), { target: { value: "purchase" } });
    click("Next");
    await screen.findByLabelText("Start");
    click("Create experiment");
    await waitFor(() => expect(calls).toHaveLength(1));
    expect(calls[0]).toContain("create:ctaLabel:");
    expect(calls[0]).toContain('"scope":"subtree"');
    expect(calls[0]).toContain('"weight":50');
  });

  test("names the key's rule, creates once on a double click, and says why the server refused", async () => {
    const calls: string[] = [];
    open("/new?target=n1", { experiments: { experiments: [], calls } });
    const goTo = async (button: string, ...steps: string[]) => {
      for (const step of steps) {
        click(button);
        await screen.findByRole("heading", { name: step });
      }
    };
    const back = ["Metrics", "Targeting", "Allocation", "Variants", "Target"];
    const forth = ["Variants", "Allocation", "Targeting", "Metrics", "Schedule"];
    await screen.findByLabelText("Experiment key");
    // A bad key is said on the step where it is typed, and Next waits for it.
    type("Experiment key", "a3-headline");
    await screen.findByText("An experiment key starts with a lower-case letter and has only letters and digits.");
    expect(screen.getByRole("button", { name: "Next" }).getAttribute("aria-disabled")).toBe("true");
    type("Experiment key", "taken");
    await goTo("Next", "Variants", "Allocation", "Targeting", "Metrics");
    type("Primary metric event", "purchase");
    await goTo("Next", "Schedule");
    click("Create experiment");
    await screen.findByText(/PLX-1101: the environment already has an experiment "taken"/);
    await goTo("Back", ...back);
    type("Experiment key", "ctaLabel");
    await goTo("Next", ...forth);
    const create = screen.getByRole("button", { name: "Create experiment" });
    fireEvent.click(create);
    fireEvent.click(create);
    await screen.findByRole("heading", { name: "Decision" });
    expect(calls).toHaveLength(1);
  });

  test("writes the experiment and wraps the selected widget in a Variant of its page (STU-103, build log row 304)", async () => {
    const calls: string[] = [];
    const TEXT = "01a2a77e-9422-7878-b6a8-bb99d7548201";
    const putDocuments: { path: string; content: string; ifRevision: bigint }[] = [];
    const home = {
      kind: "page",
      id: "pg",
      root: { id: "col", type: "Column", children: [{ id: TEXT, type: "Text", props: { data: "Welcome" } }] },
    };
    open(`/new?target=${TEXT}&plugin=shop`, {
      experiments: { experiments: [], calls },
      security: { putDocuments },
      pluginDocuments: { shop: [{ kind: "page", path: "plugins/shop/pages/home.page.json", json: home }] },
    });
    type(await screen.findByLabelText("Experiment key").then(() => "Experiment key"), "heroLayout");
    for (const step of ["Variants", "Allocation", "Targeting", "Metrics"]) {
      click("Next");
      await screen.findByRole("heading", { name: step });
    }
    type("Primary metric event", "purchase");
    click("Next");
    await screen.findByLabelText("Start");
    click("Create experiment");
    await waitFor(() => expect(putDocuments.map((d) => d.path)).toHaveLength(2));
    const [experiment, page] = putDocuments;
    expect(experiment?.path).toBe("experiments/heroLayout.experiment.json");
    expect(JSON.parse(experiment?.content ?? "{}")).toMatchObject({
      kind: "experiment",
      key: "heroLayout",
      scope: "subtree",
    });
    expect(page?.path).toBe("plugins/shop/pages/home.page.json");
    const variant = JSON.parse(page?.content ?? "{}").root.children[0];
    expect(variant).toMatchObject({
      type: "Variant",
      experiment: "heroLayout",
      control: { id: TEXT, type: "Text", props: { data: "Welcome" } },
      variants: { variant: { type: "Text", props: { data: "Welcome" } } },
    });
    expect(variant.variants.variant.id).not.toBe(TEXT);
    expect(calls[0]).toContain("create:heroLayout:");
  });

  test("writes a prop experiment and binds the selected prop to it (STU-103, build log row 329)", async () => {
    const TEXT = "01a2a77e-9422-7878-b6a8-bb99d7548201";
    const putDocuments: { path: string; content: string; ifRevision: bigint }[] = [];
    const home = {
      kind: "page",
      id: "pg",
      root: { id: "col", type: "Column", children: [{ id: TEXT, type: "Text", props: { data: "Welcome" } }] },
    };
    open(`/new?target=prop:${TEXT}/data&plugin=shop&propType=string`, {
      experiments: { experiments: [] },
      security: { putDocuments },
      pluginDocuments: { shop: [{ kind: "page", path: "plugins/shop/pages/home.page.json", json: home }] },
    });
    type(await screen.findByLabelText("Experiment key").then(() => "Experiment key"), "heroCopy");
    click("Next");
    await screen.findByRole("heading", { name: "Variants" });
    // The variants start from the prop's value on the page; the control keeps it.
    await waitFor(() =>
      expect(screen.getAllByLabelText("Value of data").map((i) => (i as HTMLInputElement).value)).toEqual([
        "Welcome",
        "Welcome",
      ]),
    );
    fireEvent.change(screen.getAllByLabelText("Value of data")[1] as HTMLElement, {
      target: { value: "Find your place" },
    });
    for (const step of ["Allocation", "Targeting"]) {
      click("Next");
      await screen.findByRole("heading", { name: step });
    }
    type("Layer", "homeHero");
    click("Next");
    await screen.findByRole("heading", { name: "Metrics" });
    type("Primary metric event", "purchase");
    click("Next");
    await screen.findByLabelText("Start");
    click("Create experiment");
    await waitFor(() => expect(putDocuments.map((d) => d.path)).toHaveLength(2));
    const [experiment, page] = putDocuments;
    expect(JSON.parse(experiment?.content ?? "{}")).toMatchObject({
      scope: "prop",
      layer: "homeHero",
      props: [{ name: "data", type: "string" }],
      variants: [
        { name: "control", control: true, props: { data: "Welcome" } },
        { name: "variant", props: { data: "Find your place" } },
      ],
    });
    expect(page?.path).toBe("plugins/shop/pages/home.page.json");
    expect(JSON.parse(page?.content ?? "{}").root.children[0].props.data).toEqual({
      $expr: "experiment.heroCopy.data",
    });
  });

  test("reads a prop target, types each variant's value, and checks the values and the layer (row 329)", () => {
    expect(propTarget("prop:n1/label")).toEqual({ node: "n1", prop: "label" });
    expect(propTarget("prop:n1/Label")).toBeUndefined();
    expect(propTarget("n1,n2")).toBeUndefined();
    expect([
      propValue("int", " 3 "),
      propValue("int", "3.5"),
      propValue("double", "3.5"),
      propValue("double", ""),
    ]).toEqual([3, undefined, 3.5, undefined]);
    expect([
      propValue("bool", "true"),
      propValue("bool", "yes"),
      propValue("string", " a "),
      propValue("color", "x"),
    ]).toEqual([true, undefined, " a ", undefined]);
    const draft = {
      ...initialDraft("prop:n1/count", "int"),
      key: "cta",
      event: "purchase",
      variants: [
        { id: "a", name: "control", control: true, weight: 50, value: "2" },
        { id: "b", name: "more", control: false, weight: 50, value: "3" },
      ],
    };
    expect(problems(draft)).toEqual([]);
    expect(
      problems({ ...draft, variants: [{ id: "a", name: "control", control: true, weight: 100, value: "two" }] }),
    ).toContain("values");
    expect(problems({ ...draft, propType: "color" })).toContain("values");
    expect(problems({ ...draft, layer: "Home Hero" })).toContain("layer");
    const doc = JSON.parse(new TextDecoder().decode(buildDocument({ ...draft, layer: "cta" }, "id1")));
    expect(doc).toMatchObject({ layer: "cta", props: [{ name: "count", type: "int" }] });
    expect(doc.variants.map((v: { props: unknown }) => v.props)).toEqual([{ count: 2 }, { count: 3 }]);
    // Not a prop experiment: no props, no layer.
    const plain = JSON.parse(
      new TextDecoder().decode(buildDocument({ ...initialDraft(undefined), key: "x", event: "e" }, "id2")),
    );
    expect(plain.props).toBeUndefined();
    expect(plain.layer).toBeUndefined();
  });

  test("binds a widget's prop to the experiment and reads its value from the page (row 329)", () => {
    const page = {
      root: { id: "r", type: "Column", children: [{ id: "n1", type: "Text", props: { data: "Hi", maxLines: 2 } }] },
    };
    expect(propIn(page, "n1", "data")).toEqual({ found: true, value: "Hi" });
    expect(propIn(page, "missing", "data")).toEqual({ found: false });
    expect(bindProp(page, "missing", "data", "cta")).toBe(false);
    expect(bindProp(page, "n1", "data", "cta")).toBe(true);
    expect(page.root.children[0]?.props as unknown).toEqual({ data: { $expr: "experiment.cta.data" }, maxLines: 2 });
  });

  test("writes a page experiment and creates its variant pages (STU-103, build log row 329)", async () => {
    const HOME = "01a2a77e-9422-7878-b6a8-bb99d75482a1";
    const putDocuments: { path: string; content: string; ifRevision: bigint }[] = [];
    const home = {
      kind: "page",
      id: HOME,
      key: "home",
      route: "home",
      title: "Home",
      state: [{ id: "01a2a77e-9422-7878-b6a8-bb99d75482a2", name: "count", type: "int", default: 0 }],
      root: { id: "01a2a77e-9422-7878-b6a8-bb99d75482a3", type: "Scaffold" },
    };
    const plugin = { kind: "plugin", id: "pl", key: "shop", pages: [HOME], entryPage: HOME };
    open(`/new?target=page:${HOME}&plugin=shop`, {
      experiments: { experiments: [] },
      security: { putDocuments },
      pluginDocuments: {
        shop: [
          { kind: "page", path: "plugins/shop/pages/home.page.json", json: home },
          { kind: "plugin", path: "plugins/shop/plugin.json", json: plugin },
        ],
      },
    });
    type(await screen.findByLabelText("Experiment key").then(() => "Experiment key"), "homePage");
    for (const step of ["Variants", "Allocation", "Targeting", "Metrics"]) {
      click("Next");
      await screen.findByRole("heading", { name: step });
    }
    type("Primary metric event", "purchase");
    click("Next");
    await screen.findByLabelText("Start");
    click("Create experiment");
    await waitFor(() => expect(putDocuments.map((d) => d.path)).toHaveLength(3));
    const [experiment, page, pluginDoc] = putDocuments;
    const exp = JSON.parse(experiment?.content ?? "{}");
    expect(exp).toMatchObject({
      scope: "page",
      page: HOME,
      variants: [{ name: "control", control: true }, { name: "variant" }],
    });
    const variantId = exp.variants[1].page;
    expect(variantId).toMatch(/^[0-9a-f-]{36}$/);
    expect(exp.variants[0].page).toBeUndefined();
    expect(page?.path).toBe("plugins/shop/pages/home-variant.page.json");
    const created = JSON.parse(page?.content ?? "{}");
    expect(created).toMatchObject({ id: variantId, key: "home-variant", title: "Home", state: home.state });
    expect(created.route).toBeUndefined();
    expect(created.root.id).not.toBe(home.root.id);
    expect(pluginDoc?.path).toBe("plugins/shop/plugin.json");
    expect(JSON.parse(pluginDoc?.content ?? "{}").pages).toEqual([HOME, variantId]);
  });

  test("reads a page target, writes each variant's page, and names variant pages and their keys (row 329)", () => {
    const HOME = "01a2a77e-9422-7878-b6a8-bb99d75482a1";
    expect(pageTarget(`page:${HOME}`)).toBe(HOME);
    expect(pageTarget("page:home")).toBeUndefined();
    const draft = {
      ...initialDraft(`page:${HOME}`),
      key: "homePage",
      event: "purchase",
      variants: [
        { id: "a", name: "control", control: true, weight: 50, page: "ignored" },
        { id: "b", name: "boldLayout", control: false, weight: 50, page: "01a2a77e-9422-7878-b6a8-bb99d75482b1" },
      ],
    };
    expect(problems(draft)).toEqual([]);
    expect(problems({ ...draft, target: "page:home" })).toContain("targeting");
    const doc = JSON.parse(new TextDecoder().decode(buildDocument(draft, "id1")));
    expect(doc).toMatchObject({ scope: "page", page: HOME });
    expect(doc.variants.map((v: { page?: string }) => v.page)).toEqual([
      undefined,
      "01a2a77e-9422-7878-b6a8-bb99d75482b1",
    ]);
    expect(variantPageKey("home", "boldLayout", new Set(["home"]))).toBe("home-bold-layout");
    expect(variantPageKey("home", "bold", new Set(["home-bold"]))).toBe("home-bold-2");
    let n = 0;
    const page = variantPage(
      { id: HOME, key: "home", route: "home", title: "Home", root: { id: "r", type: "Scaffold" } },
      "v1",
      "home-bold",
      () => `n${++n}`,
    );
    expect(page).toMatchObject({ id: "v1", key: "home-bold", title: "Home", root: { type: "Scaffold" } });
    expect(page["route"]).toBeUndefined();
    const exp = { kind: "experiment", content: new TextEncoder().encode(JSON.stringify({ ...doc, key: "homePage" })) };
    expect([...pageVariantsOf([exp, { kind: "page", content: new Uint8Array() }])]).toEqual([
      ["01a2a77e-9422-7878-b6a8-bb99d75482b1", { experiment: "homePage", variant: "boldLayout" }],
    ]);
  });

  test("a Variant replaces a widget among its parent's children or in its slot, never a page's root", () => {
    let n = 0;
    const fresh = () => `id${++n}`;
    const page = {
      root: {
        id: "root",
        type: "Column",
        children: [{ id: "card", type: "Card", slots: { child: { id: "t", type: "Text" } } }],
      },
    };
    expect(wrapInVariants(page, ["root", "t", "missing"], "e", ["b"], fresh)).toBe(1);
    expect(page.root.children[0]?.slots.child).toMatchObject({ type: "Variant", control: { id: "t" } });
    expect(wrapInVariants(page, ["id1"], "e", ["b"], fresh)).toBe(0);
    expect(variantNames({ variants: [{ name: "base", control: true }, { name: "b" }, { name: "c" }] })).toEqual([
      "b",
      "c",
    ]);
  });

  test("blocks a draft whose shares do not add up to 100", async () => {
    open("/new?step=allocation", { experiments: { experiments: [] } });
    const shares = await screen.findAllByLabelText("Share in percent");
    fireEvent.change(shares[0] as HTMLElement, { target: { value: "70" } });
    for (const step of ["Targeting", "Metrics", "Schedule"]) {
      click("Next");
      await screen.findByRole("heading", { name: step });
    }
    expect(screen.getByText("The shares must add up to 100.")).toBeTruthy();
  });
});

describe("[ABT-001] targeting and metrics of a draft", () => {
  test("reads attribute conditions and keeps versions as text", () => {
    expect(
      parseAttributes("os eq ios\nlocale in de, de-AT\nbuild gte 42\nosVersion gte 17.10\nuser.vip eq true"),
    ).toEqual([
      { attribute: "os", operator: "eq", value: "ios" },
      { attribute: "locale", operator: "in", value: ["de", "de-AT"] },
      { attribute: "build", operator: "gte", value: 42 },
      { attribute: "osVersion", operator: "gte", value: "17.10" },
      { attribute: "user.vip", operator: "eq", value: true },
    ]);
    expect(parseAttributes("os ios")).toBeUndefined();
    expect(parseAttributes("os like ios")).toBeUndefined();
    expect(parseAttributes("locale in de,")).toBeUndefined();
    // Only a device's attributes or the user context's (user.<name>): the server refuses any other (row 320).
    expect(parseAttributes("beta eq true")).toBeUndefined();
    expect(parseAttributes("user.beta eq true")).toEqual([{ attribute: "user.beta", operator: "eq", value: true }]);
  });

  test("writes several segments, attributes, primary metrics and guardrails", () => {
    const draft = {
      ...initialDraft(undefined),
      key: "cta",
      event: "purchase",
      segments: "beta-testers, germans",
      attributes: "os eq ios",
      primaries: "signup",
      guardrails: "refund\ncrash",
    };
    expect(problems(draft)).toEqual([]);
    const doc = JSON.parse(new TextDecoder().decode(buildDocument(draft, "id1")));
    expect(doc.segment).toBe("beta-testers");
    expect(doc.segments).toEqual(["germans"]);
    expect(doc.attributes).toEqual([{ attribute: "os", operator: "eq", value: "ios" }]);
    expect(doc.primaryMetric.event).toBe("purchase");
    expect(doc.primaryMetrics.map((x: { event: string }) => x.event)).toEqual(["signup"]);
    expect(doc.guardrailMetrics.map((x: { event: string }) => x.event)).toEqual(["refund", "crash"]);
  });

  test("refuses a draft past the limits, a repeated segment and a malformed condition", () => {
    const draft = { ...initialDraft(undefined), key: "cta", event: "purchase" };
    const many = Array.from({ length: 11 }, (_, i) => `seg-${i}`).join(",");
    expect(problems({ ...draft, segments: many })).toContain("limits");
    expect(problems({ ...draft, segments: "a,a" })).toContain("targeting");
    expect(problems({ ...draft, attributes: "nonsense" })).toContain("targeting");
    // A user attribute the app does not declare is refused once the app's user context is known (row 325).
    const declared = declaredUserAttributes({ userContext: [{ name: "segment", type: "string?" }] });
    expect(problems({ ...draft, attributes: "user.beta eq true" }, declared)).toContain("targeting");
    expect(problems({ ...draft, attributes: "user.segment eq beta" }, declared)).not.toContain("targeting");
    expect(problems({ ...draft, attributes: "user.beta eq true" })).not.toContain("targeting");
    expect(problems({ ...draft, primaries: "a\nb\nc" })).toContain("limits");
    expect(problems({ ...draft, guardrails: "Bad Name" })).toContain("metrics");
  });

  test("the wizard sends them in the document", async () => {
    const calls: string[] = [];
    open("/new", { experiments: { experiments: [], calls } });
    type(await screen.findByLabelText("Experiment key").then(() => "Experiment key"), "ctaLabel");
    click("Next");
    await screen.findByRole("heading", { name: "Variants" });
    click("Next");
    await screen.findByRole("heading", { name: "Allocation" });
    click("Next");
    await screen.findByRole("heading", { name: "Targeting" });
    type("Audience segments", "beta-testers, germans");
    type("Attribute conditions", "os eq ios");
    click("Next");
    await screen.findByRole("heading", { name: "Metrics" });
    type("Primary metric event", "purchase");
    type("More primary metric events", "signup");
    type("Guardrail events, one per line", "refund");
    click("Next");
    await screen.findByLabelText("Start");
    click("Create experiment");
    await waitFor(() => expect(calls).toHaveLength(1));
    expect(calls[0]).toContain('"segment":"beta-testers"');
    expect(calls[0]).toContain('"segments":["germans"]');
    expect(calls[0]).toContain('"attributes":[{"attribute":"os","operator":"eq","value":"ios"}]');
    expect(calls[0]).toContain('"primaryMetrics":[{"event":"signup"');
    expect(calls[0]).toContain('"guardrailMetrics":[{"event":"refund"');
  });
});

describe("[ABT-003] experiment results and decision (A8, D48)", () => {
  test("shows the definition, the comparison and the verdict", async () => {
    open("/e1", { experiments: { experiments } });
    await screen.findByRole("heading", { name: "Experiment ctaLabel" });
    await screen.findByText("Improved");
    expect(screen.getByText("control (Control)")).toBeTruthy();
    expect(screen.getByRole("heading", { name: "Primary metric: purchase" })).toBeTruthy();
  });

  test("shows every primary metric", async () => {
    open("/e4", { experiments: { experiments: [{ id: "e4", key: "multi", state: RUNNING, definition }] } });
    await screen.findByRole("heading", { name: "Primary metric: purchase" });
    expect(screen.getByRole("heading", { name: "Primary metric: signup" })).toBeTruthy();
  });

  test("without results, says why in the server's words", async () => {
    open("/e5", { experiments: { experiments: [{ id: "e5", key: "early", state: RUNNING, definition }] } });
    await screen.findByText(/No results yet\. PLX-8201: .* has 0 of the 500 subjects needed/);
  });

  test("warns on a sample ratio mismatch", async () => {
    open("/e3", { experiments: { experiments: [{ id: "e3", key: "mismatch", state: RUNNING, definition }] } });
    await screen.findByText(/Sample ratio mismatch/);
  });

  test("a start held for approval says so, with the server's words (ABT-007)", async () => {
    const calls: string[] = [];
    open("/e6", { experiments: { experiments: [{ id: "e6", key: "moneyFlow", state: DRAFT, definition }], calls } });
    click(await screen.findByRole("button", { name: "Start experiment" }).then((b) => b.textContent ?? ""));
    await screen.findByText(/The start needs approval\. A request was opened in Approvals/);
    expect(screen.getByRole("link", { name: "Open Approvals" }).getAttribute("href")).toBe(
      `/o/${orgA}/approvals?app=app1`,
    );
    expect(screen.getByText(/needs approval \(policy money-experiments\); request r1 was opened/)).toBeTruthy();
    expect(calls).toEqual([]);
  });

  test("a double click starts a draft once", async () => {
    const calls: string[] = [];
    open("/e7", { experiments: { experiments: [{ id: "e7", key: "plain", state: DRAFT, definition }], calls } });
    const start = await screen.findByRole("button", { name: "Start experiment" });
    fireEvent.click(start);
    fireEvent.click(start);
    await waitFor(() => expect(start.getAttribute("aria-disabled")).not.toBe("true"));
    expect(calls).toEqual(["start:e7"]);
  });

  test("stopping needs the step-up and sends nothing before it verifies", async () => {
    stubAssertion();
    const calls: string[] = [];
    open("/e1", { experiments: { experiments, calls }, security: { stepUps: [] } });
    click(await screen.findByRole("button", { name: "Stop experiment" }).then((b) => b.textContent ?? ""));
    await screen.findByRole("button", { name: "Use security key or passkey" });
    expect(calls).toEqual([]);
    click("Use security key or passkey");
    await waitFor(() => expect(calls).toEqual(["stop:e1"]));
  });

  test("shipping a variant names it and needs the step-up", async () => {
    stubAssertion();
    const calls: string[] = [];
    open("/e1", { experiments: { experiments, calls }, security: { stepUps: [] } });
    type(await screen.findByLabelText("Release label").then(() => "Release label"), "ship bold");
    click("Ship bold");
    click(await screen.findByRole("button", { name: "Use security key or passkey" }).then((b) => b.textContent ?? ""));
    await waitFor(() => expect(calls).toEqual(["ship:e1:bold:ship bold"]));
    await screen.findByText("Shipped as a publish job.");
  });

  test("a person without experiments.manage cannot decide", async () => {
    open("/e1", { experiments: { experiments } }, ["app.read"]);
    const stop = await screen.findByRole("button", { name: "Stop experiment" });
    expect(stop.getAttribute("aria-disabled")).toBe("true");
  });
});

describe("[STU-103] feature flags (A9, D49)", () => {
  const flags = [{ key: "newCheckout", type: 1, defaultJson: "false" }];

  test("lists flags and edits the default of one", async () => {
    const calls: string[] = [];
    open("/flags", { experiments: { experiments: [], flags, calls } });
    await screen.findByText("newCheckout");
    click("Edit newCheckout");
    type("Default value (JSON)", "true");
    click("Save flag");
    await waitFor(() => expect(calls).toEqual(["updateFlag:newCheckout:true"]));
    await screen.findByText("true");
  });

  test("creates a flag and rejects invalid JSON", async () => {
    const calls: string[] = [];
    open("/flags", { experiments: { experiments: [], flags: [], calls } });
    await screen.findByText("No flags yet.");
    type("Flag key", "dark");
    type("Default value (JSON)", "{");
    await screen.findByText("The default value must be valid JSON.");
    expect(screen.getByRole("button", { name: "Save flag" }).getAttribute("aria-disabled")).toBe("true");
    type("Default value (JSON)", "true");
    click("Save flag");
    await waitFor(() => expect(calls).toEqual(["createFlag:dark:true"]));
  });

  test("keeps the values per segment of a flag and adds one", async () => {
    const calls: string[] = [];
    const withSegments = [
      { key: "newCheckout", type: 1, defaultJson: "false", segments: [{ segment: "germans", valueJson: "true" }] },
    ];
    open("/flags", { experiments: { experiments: [], flags: withSegments, calls } });
    await screen.findByText("germans: true");
    click("Edit newCheckout");
    expect((screen.getByLabelText("Segment key") as HTMLInputElement).value).toBe("germans");
    click("Add segment value");
    const keys = screen.getAllByLabelText("Segment key");
    fireEvent.change(keys[1] as HTMLElement, { target: { value: "beta-testers" } });
    fireEvent.change(screen.getAllByLabelText("Value for the segment (JSON)")[1] as HTMLElement, {
      target: { value: "false" },
    });
    click("Save flag");
    await waitFor(() =>
      expect(calls).toEqual(["updateFlag:newCheckout:false", "segments:newCheckout:germans=true,beta-testers=false"]),
    );
  });

  test("creates a flag with a value for a segment and blocks an invalid one", async () => {
    const calls: string[] = [];
    open("/flags", { experiments: { experiments: [], flags: [], calls } });
    await screen.findByText("No flags yet.");
    type("Flag key", "dark");
    click("Add segment value");
    expect(screen.getByRole("button", { name: "Save flag" }).getAttribute("aria-disabled")).toBe("true");
    type("Segment key", "germans");
    type("Value for the segment (JSON)", "{");
    expect(screen.getByRole("button", { name: "Save flag" }).getAttribute("aria-disabled")).toBe("true");
    type("Value for the segment (JSON)", "true");
    click("Save flag");
    await waitFor(() => expect(calls).toEqual(["createFlag:dark:false", "segments:dark:germans=true"]));
  });

  test("shows the server's reason when a save or a delete is refused (SRV-006)", async () => {
    const reason = 'PLX-1005: "a3-new-checkout" is not a flag key: a lowerCamelCase name';
    open("/flags", { experiments: { experiments: [], flags, refuseFlag: reason } });
    await screen.findByText("newCheckout");
    click("Delete newCheckout");
    await screen.findByText(`The action failed. Nothing was changed. ${reason}`);
    type("Flag key", "a3-new-checkout");
    click("Save flag");
    await screen.findByText(`The action failed. Nothing was changed. ${reason}`);
  });

  test("deletes a flag", async () => {
    const calls: string[] = [];
    open("/flags", { experiments: { experiments: [], flags, calls } });
    await screen.findByText("newCheckout");
    click("Delete newCheckout");
    await waitFor(() => expect(calls).toEqual(["deleteFlag:newCheckout"]));
  });

  test("offers the flags the app declares and warns about a key or type the app does not declare", async () => {
    const calls: string[] = [];
    const app = {
      flags: [
        { name: "maxWorkshops", type: "int", default: 2, description: "Workshops a DevHarbor attendee may pick." },
        { name: "newCheckout", type: "bool", default: false },
      ],
    };
    open("/flags", {
      experiments: { experiments: [], flags, calls },
      appDocuments: [{ kind: "app", path: "app.json", json: app }],
    });
    await screen.findByText("Flags the app declares");
    expect(screen.queryByRole("button", { name: "Set values of newCheckout" })).toBeNull();
    click("Set values of maxWorkshops");
    expect((screen.getByLabelText("Flag key") as HTMLInputElement).value).toBe("maxWorkshops");
    expect((screen.getByLabelText("Default value (JSON)") as HTMLInputElement).value).toBe("2");
    expect(screen.queryByText(/devices ignore/)).toBeNull();
    click("Add segment value");
    type("Segment key", "beta");
    type("Value for the segment (JSON)", "3");
    click("Save flag");
    await waitFor(() => expect(calls).toEqual(["createFlag:maxWorkshops:2", "segments:maxWorkshops:beta=3"]));
    type("Flag key", "dark");
    await screen.findByText("The app declares no flag dark: devices ignore its values.");
    type("Flag key", "maxWorkshops");
    await screen.findByText("The app declares maxWorkshops as int: devices ignore values of another type.");
  });

  test("maps declared PXL types to flag types", () => {
    expect([flagTypeOf("bool"), flagTypeOf("int?"), flagTypeOf("double"), flagTypeOf("string")]).toEqual([1, 2, 2, 3]);
    expect(flagTypeOf("list<string>")).toBe(4);
    expect(declaredFlags({ flags: [{ name: "a", type: "bool", default: true }, { type: "int" }, 3] })).toEqual([
      { name: "a", type: "bool", defaultJson: "true", description: "" },
    ]);
    expect(declaredFlags(undefined)).toEqual([]);
  });

  test("a person without flags.manage cannot edit", async () => {
    open("/flags", { experiments: { experiments: [], flags } }, ["app.read"]);
    const edit = await screen.findByRole("button", { name: "Edit newCheckout" });
    expect(edit.getAttribute("aria-disabled")).toBe("true");
  });
});
