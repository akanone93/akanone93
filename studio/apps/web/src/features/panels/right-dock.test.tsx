// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { afterEach, describe, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor } from "@testing-library/react";
import { orgA, renderApp } from "../../test-harness.tsx";
import type { EditSession } from "../editor/edit-session.ts";
import type { CanvasSurface } from "../plugin-canvas/surface.ts";

afterEach(() => {
  cleanup();
  // The sections a test opened stay open for the next one otherwise.
  localStorage.clear();
});

const text = (id: string, data: string) => ({ id, type: "Text", props: { data } });
const documents = [
  { kind: "plugin", path: "plugin.json", json: { id: "pl", kind: "plugin", entryPage: "home", pages: ["home"] } },
  {
    kind: "page",
    path: "pages/home.page.json",
    json: {
      id: "home",
      key: "home",
      route: "home",
      kind: "page",
      pageKind: "screen",
      root: {
        id: "home-root",
        slots: { body: { id: "home-body", children: [text("t1", "Hello"), text("t2", "World")] } },
      },
    },
  },
];
const path = `/o/${orgA}/apps/app1/plugins/pl`;

/** A surface whose hit test answers with the nodes the test names. */
function surface(hits: { current: string[] }): () => CanvasSurface {
  return () => ({
    layoutScreens: (docs) => Promise.resolve(docs.map((d) => ({ id: d.id, contentHeight: 300 }))),
    setViewport: () => undefined,
    pan: () => undefined,
    zoomAbout: () => undefined,
    viewport: { x: 0, y: 0, zoom: 1 },
    hitTest: () => hits.current,
    dispose: () => undefined,
  });
}

function pick(canvas: HTMLElement, shift: boolean) {
  fireEvent.pointerDown(canvas, { clientX: 1, clientY: 1, ctrlKey: true, shiftKey: shift });
  fireEvent.pointerUp(canvas, { clientX: 1, clientY: 1, ctrlKey: true, shiftKey: shift });
}

/** The app's own documents, for a text to move to a translation key. */
const appDocuments = [
  {
    kind: "app",
    path: "app.json",
    json: { id: "app", kind: "app", key: "a", defaultLocale: "en", supportedLocales: ["en"] },
  },
  {
    kind: "translationKeys",
    path: "translations/keys.json",
    json: { id: "k", kind: "translationKeys", schemaVersion: "1.0.0", keys: [] },
  },
  {
    kind: "translations",
    path: "translations/en.json",
    json: { id: "en", kind: "translations", schemaVersion: "1.0.0", locale: "en", messages: {} },
  },
];

describe("S2.6 right dock on the plugin canvas", () => {
  test("[STU-121] the selected node's property is generated from its descriptor and edits through the pipeline", async () => {
    const hits = { current: ["t1"] };
    renderApp(path, { permissions: ["plugin.edit"], documents, surface: surface(hits) });
    const canvas = await screen.findByLabelText("Plugin canvas");
    expect(await screen.findByText("Select a widget on the canvas to edit it.")).toBeTruthy();
    pick(canvas, false);
    const data = (await screen.findByRole("textbox", { name: "data" })) as HTMLInputElement;
    expect(data.value).toBe("Hello");
    fireEvent.change(data, { target: { value: "Hi" } });
    await waitFor(() => expect((screen.getByRole("textbox", { name: "data" }) as HTMLInputElement).value).toBe("Hi"));
  });

  test("the filter finds the fields of the conditions and motion sections (E-A-w2-07) [STU-062]", async () => {
    renderApp(path, { permissions: ["plugin.edit"], documents, surface: surface({ current: ["t1"] }) });
    pick(await screen.findByLabelText("Plugin canvas"), false);
    const filter = await screen.findByRole("textbox", { name: "Filter properties" });
    fireEvent.change(filter, { target: { value: "visible" } });
    expect(await screen.findByRole("textbox", { name: "Visible when" })).toBeDefined();
    expect(screen.queryByRole("textbox", { name: "Hero tag" }) === null).toBe(true);
    expect(screen.queryByText("No property matches.") === null).toBe(true);
    fireEvent.change(filter, { target: { value: "enter" } });
    expect(await screen.findByRole("combobox", { name: "Enter" })).toBeDefined();
    expect(screen.queryByRole("textbox", { name: "Visible when" }) === null).toBe(true);
    fireEvent.change(filter, { target: { value: "zzz" } });
    expect(await screen.findByText("No property matches.")).toBeDefined();
  });

  test("a multi-selection with different values shows Mixed", async () => {
    const hits = { current: ["t1"] };
    renderApp(path, { permissions: ["plugin.edit"], documents, surface: surface(hits) });
    const canvas = await screen.findByLabelText("Plugin canvas");
    pick(canvas, false);
    await screen.findByRole("textbox", { name: "data" });
    hits.current = ["t2"];
    pick(canvas, true);
    await waitFor(() =>
      expect((screen.getByRole("textbox", { name: "data" }) as HTMLInputElement).placeholder).toBe("Mixed"),
    );
  });

  test("a widget's plain property opens the experiment wizard on it (STU-103, build log row 329)", async () => {
    const hits = { current: ["t1"] };
    renderApp(path, { documents, surface: surface(hits), permissions: ["app.read", "plugin.read", "plugin.edit"] });
    pick(await screen.findByLabelText("Plugin canvas"), false);
    fireEvent.click(await screen.findByRole("button", { name: "Experiment on data" }));
    expect(await screen.findByDisplayValue("prop:t1/data")).toBeTruthy();
  });

  test("the screen menu opens the experiment wizard on the screen as a page experiment (STU-103, build log row 329)", async () => {
    renderApp(path, {
      documents,
      surface: surface({ current: [] }),
      permissions: ["app.read", "plugin.read", "plugin.edit"],
    });
    fireEvent.click(await screen.findByRole("button", { name: "Screen menu" }));
    fireEvent.click(await screen.findByRole("menuitem", { name: "Create experiment on this screen" }));
    expect(await screen.findByDisplayValue("page:home")).toBeTruthy();
  });

  test("the Docs tab documents the widget", async () => {
    const hits = { current: ["t1"] };
    renderApp(path, { permissions: ["plugin.edit"], documents, surface: surface(hits) });
    pick(await screen.findByLabelText("Plugin canvas"), false);
    fireEvent.click(await screen.findByRole("tab", { name: "Docs" }));
    expect(await screen.findByRole("heading", { name: "Text" })).toBeTruthy();
  });

  test("[STU-046] the Actions tab names a screen with a translated title by that title", async () => {
    const [plugin, home] = documents;
    const titled = [
      plugin,
      { ...home, json: { ...home?.json, title: { $t: "k1" } } },
      {
        kind: "translations",
        path: "translations/en.json",
        json: { id: "tr", kind: "translations", locale: "en", messages: { k1: "Welcome" } },
      },
    ] as typeof documents;
    const tapped = titled.map((d) =>
      d.kind === "page"
        ? JSON.parse(JSON.stringify(d).replace('"id":"t1","type":"Text"', '"id":"t1","type":"ListTile"'))
        : d,
    );
    renderApp(path, { permissions: ["plugin.edit"], documents: tapped, surface: surface({ current: ["t1"] }) });
    pick(await screen.findByLabelText("Plugin canvas", undefined, { timeout: 15000 }), false);
    fireEvent.click(await screen.findByRole("tab", { name: "Actions" }));
    expect(await screen.findByText("Welcome (This plugin)")).toBeTruthy();
  });

  test("[STU-121] a money property is edited as an amount and a currency", async () => {
    const priced = JSON.parse(
      JSON.stringify(documents).replace('"type":"Text","props":{"data":"Hello"}', '"type":"PriceTag","props":{}'),
    ) as typeof documents;
    renderApp(path, { permissions: ["plugin.edit"], documents: priced, surface: surface({ current: ["t1"] }) });
    pick(await screen.findByLabelText("Plugin canvas", undefined, { timeout: 15000 }), false);
    const fold = await screen.findAllByRole("button", { expanded: false, name: /price|other/i });
    for (const b of fold) {
      fireEvent.click(b);
    }
    for (const b of screen.queryAllByRole("button", { expanded: false, name: /^price/i })) {
      fireEvent.click(b);
    }
    const amount = (await screen.findByRole("textbox", { name: "price.amount" })) as HTMLInputElement;
    fireEvent.change(amount, { target: { value: "12.50" } });
    fireEvent.change(await screen.findByRole("textbox", { name: "price.currency" }), { target: { value: "EUR" } });
    await waitFor(() => {
      expect((screen.getByRole("textbox", { name: "price.amount" }) as HTMLInputElement).value).toBe("12.50");
      expect((screen.getByRole("textbox", { name: "price.currency" }) as HTMLInputElement).value).toBe("EUR");
    });
  });

  test("binding a secure text field marks the form field sensitive in one undo step (E-A-L15) [SCH-012]", async () => {
    let edit: EditSession | undefined;
    const steps: string[] = [];
    const secure = structuredClone(documents) as { json: Record<string, unknown> }[];
    const home = secure[1]?.json as Record<string, unknown>;
    home["forms"] = [{ id: "f", name: "login", fields: [{ name: "pin", type: "string", initial: "" }] }];
    home["root"] = { id: "home-root", slots: { body: { id: "t1", type: "SecureTextField" } } };
    renderApp(path, {
      permissions: ["plugin.edit"],
      documents: secure as typeof documents,
      surface: surface({ current: ["t1"] }),
      editor: (e) => {
        edit = e;
      },
    });
    pick(await screen.findByLabelText("Plugin canvas", undefined, { timeout: 15000 }), false);
    for (const b of await screen.findAllByRole("button", { expanded: false, name: /^Form field/ })) {
      fireEvent.click(b);
    }
    edit?.store.subscribe((st) => steps.push(JSON.stringify(st.docs["pages/home.page.json"]?.content)));
    fireEvent.click(await screen.findByRole("combobox", { name: "Bind to a field" }));
    fireEvent.click(await screen.findByRole("option", { name: "login.pin" }));
    await waitFor(() => expect(steps.at(-1)).toContain("page.login.values.pin"));
    // The first state that holds the binding holds the mark, so one undo takes both away.
    expect(steps.find((x) => x.includes("page.login.values.pin"))).toContain('"sensitive":true');
  });

  test("a media widget's url offers the app's files it plays; the pick is one undo step with its listing (E-A-x2-02) [AST-005]", async () => {
    let edit: EditSession | undefined;
    const uploaded: string[] = [];
    const files = [
      { id: "a-tone", key: "breathing-tone", file: "media/breathing-tone.mp3", mediaType: "audio/mpeg" },
      { id: "a-clip", key: "clip", file: "media/clip.mp4", mediaType: "video/mp4" },
      { id: "a-logo", key: "logo", file: "images/logo.png", mediaType: "image/png" },
    ];
    const played = JSON.parse(
      JSON.stringify(documents).replace(
        '"type":"Text","props":{"data":"Hello"}',
        '"type":"AudioPlayer","props":{"url":"https://a.example/x.mp3"}',
      ),
    ) as typeof documents;
    renderApp(path, {
      permissions: ["plugin.edit"],
      documents: played,
      // The server lists an uploaded file in the asset index under a key of its own.
      get appDocuments() {
        const chime = { id: "svg-0", key: "chime", file: "media/chime.mp3", mediaType: "audio/mpeg" };
        const assets = uploaded.length === 0 ? files : [...files, chime];
        return [
          ...appDocuments,
          { kind: "assetIndex", path: "assets/index.json", json: { kind: "assetIndex", assets } },
        ];
      },
      uploaded,
      surface: surface({ current: ["t1"] }),
      editor: (e) => {
        edit = e;
      },
    });
    const doc = (file: string) => JSON.stringify(edit?.store.getState().docs[file]?.content);
    pick(await screen.findByLabelText("Plugin canvas", undefined, { timeout: 15000 }), false);
    const choose = { name: "Choose a file of the app for url" };
    fireEvent.click(await screen.findByRole("button", choose, { timeout: 5000 }));
    expect(await screen.findByRole("button", { name: "media/breathing-tone.mp3" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "media/clip.mp4" })).toBeNull();
    expect(screen.queryByRole("button", { name: "images/logo.png" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "media/breathing-tone.mp3" }));
    await waitFor(() => expect(doc("pages/home.page.json")).toContain('"url":"asset:breathing-tone"'));
    expect(doc("plugin.json")).toContain('"dynamicAssets":[{"key":"breathing-tone"}]');

    fireEvent.keyDown(screen.getByRole("application", { hidden: true }), { key: "z", code: "KeyZ", ctrlKey: true });
    await waitFor(() => expect(doc("pages/home.page.json")).toContain('"url":"https://a.example/x.mp3"'));
    expect(doc("plugin.json")).not.toContain("dynamicAssets");

    // A file uploaded here is chosen at once, by the key the server gave it.
    fireEvent.click(await screen.findByRole("button", choose));
    const input = await screen.findByLabelText("Upload a new file", { selector: "input" });
    fireEvent.change(input, { target: { files: [new File(["mp3"], "Chime.mp3", { type: "audio/mpeg" })] } });
    await waitFor(() => expect(doc("pages/home.page.json")).toContain('"url":"asset:chime"'), { timeout: 5000 });
    expect(doc("plugin.json")).toContain('"dynamicAssets":[{"key":"chime"}]');
  });

  test("a text moved to a translation key is checked with that key at once (E-A-w2-10) [I18N-007]", async () => {
    const loads: string[] = [];
    const keysOf = (files: readonly { path: string; data: string }[]) =>
      files.find((f) => f.path === "translations/keys.json")?.data ?? "";
    renderApp(path, {
      permissions: ["plugin.edit"],
      documents,
      appDocuments,
      surface: surface({ current: ["t1"] }),
      validator: () => ({
        load: async (files) => {
          loads.push(keysOf(files));
          return [];
        },
        validatePage: async () => [],
        dispose: () => undefined,
      }),
    });
    pick(await screen.findByLabelText("Plugin canvas", undefined, { timeout: 15000 }), false);
    fireEvent.click(await screen.findByRole("button", { name: "Move to a translation key" }, { timeout: 5000 }));
    fireEvent.click(await screen.findByRole("button", { name: "Create key" }));
    await waitFor(() => expect(loads.at(-1)).toContain("text.hello"), { timeout: 10_000 });
  }, 40_000);

  test("a list entry's text and a screen reader's label move to a translation key (E-A-w2-12) [I18N-007]", async () => {
    let edit: EditSession | undefined;
    const bar = {
      id: "t1",
      type: "NavigationBar",
      props: { destinations: [{ label: "Shop", icon: { name: "store", set: "material" } }] },
      semantics: { label: "Sections" },
    };
    const home = structuredClone(documents) as { json: Record<string, unknown> }[];
    (home[1]?.json as Record<string, unknown>)["root"] = { id: "home-root", slots: { bottomNavigationBar: bar } };
    renderApp(path, {
      permissions: ["plugin.edit"],
      documents: home as typeof documents,
      appDocuments,
      surface: surface({ current: ["t1"] }),
      editor: (e) => {
        edit = e;
      },
    });
    const node = () => {
      const page = edit?.store.getState().docs["pages/home.page.json"]?.content as unknown as {
        root: { slots: { bottomNavigationBar: { props: { destinations: { label: unknown }[] }; semantics: unknown } } };
      };
      return page.root.slots.bottomNavigationBar;
    };
    const move = async () => {
      fireEvent.click(await screen.findByRole("button", { name: "Move to a translation key" }, { timeout: 5000 }));
      fireEvent.click(await screen.findByRole("button", { name: "Create key" }));
    };
    pick(await screen.findByLabelText("Plugin canvas", undefined, { timeout: 15000 }), false);
    fireEvent.click(await screen.findByRole("button", { expanded: false, name: /^Other/ }, { timeout: 5000 }));
    await screen.findByRole("textbox", { name: "destinations 1.label" }, { timeout: 5000 });
    await move();
    const reference = { $t: expect.any(String) };
    await waitFor(() => expect(node().props.destinations[0]?.label).toEqual(reference), { timeout: 10_000 });
    fireEvent.click(screen.getByRole("tab", { name: "Accessibility" }));
    await screen.findByRole("textbox", { name: "Semantics label" });
    await move();
    await waitFor(() => expect(node().semantics).toEqual({ label: reference }), { timeout: 10_000 });
    // The key moved to is shown by its name.
    expect(await screen.findByRole("combobox", { name: /Semantics label/ })).toBeTruthy();
  }, 60_000);
});
