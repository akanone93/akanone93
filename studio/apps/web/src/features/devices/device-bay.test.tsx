// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { afterEach, describe, expect, test } from "bun:test";
import { create } from "@bufbuild/protobuf";
import { timestampFromMs } from "@bufbuild/protobuf/wkt";
import { DevCommandStatus, DevEventSchema, DevJoinState, type DevSessionServiceSendCommandRequest } from "@plux/api";
import { createStudioI18n } from "@plux/i18n";
import { QueryClientProvider } from "@tanstack/react-query";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { type ReactNode, useState } from "react";
import { I18nProvider, useStudioI18n } from "../../i18n-provider.tsx";
import { createSession } from "../../lib/session.ts";
import { AppContextProvider } from "../../lib/use-app.tsx";
import { loadSourceCatalogue, orgA, renderApp } from "../../test-harness.tsx";
import { createUpstream, type UpstreamData } from "../../test-upstream.ts";
import type { CanvasSurface } from "../plugin-canvas/surface.ts";
import { consoleStatus, DeviceBay, type DeviceBayProps } from "./device-bay.tsx";
import { type InspectScreen, nodePathOf, resolveNodePath } from "./inspect-path.ts";
import { createLatencyMeter } from "./latency.ts";
import { screenshotAssetName, storeScreenshot } from "./screenshots.ts";

afterEach(cleanup);

function Host({ state, children }: { state: UpstreamData; children: ReactNode }) {
  const studio = useStudioI18n();
  const [session] = useState(() => createSession("/api", createUpstream(state)));
  return (
    <AppContextProvider value={{ session, studio }}>
      <QueryClientProvider client={session.queryClient}>{children}</QueryClientProvider>
    </AppContextProvider>
  );
}

function renderBay(state: UpstreamData, props: Partial<DeviceBayProps> = {}) {
  const studio = createStudioI18n({ load: async () => loadSourceCatalogue(), pseudo: false });
  const full: DeviceBayProps = {
    appId: "a1",
    problems: <p>Problems body</p>,
    selectedPath: undefined,
    onInspect: () => undefined,
    accepted: 0,
    store: { upload: async () => undefined },
    route: "home",
    ...props,
  };
  const view = (p: DeviceBayProps) => (
    <I18nProvider studio={studio}>
      <Host state={state}>
        <DeviceBay {...p} />
      </Host>
    </I18nProvider>
  );
  const out = render(view(full));
  return { ...out, update: (next: Partial<DeviceBayProps>) => out.rerender(view({ ...full, ...next })) };
}

const devices = [{ id: "d1", name: "Pixel 9", connected: true }];
const screens: InspectScreen[] = [
  { id: "home", root: { id: "r", children: [{ id: "a" }, { id: "b", children: [{ id: "c" }] }] } },
];

describe("S6.4 device bay ([STU-131] to [STU-134], [WGT-031], [NFR-030])", () => {
  test("the toolbar opens the drawer, which pauses [DEV-020]", async () => {
    renderBay({ devSession: { devices } });
    expect(screen.queryByRole("complementary")).toBeNull();
    fireEvent.click(await screen.findByRole("button", { name: "Developer console" }));
    // The device tabs sit in the rail beside Problems; their filters, pause among them, are above their rows.
    fireEvent.click(await screen.findByRole("tab", { name: "Logs" }));
    expect(await screen.findByRole("button", { name: "Pause" })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Pause" }));
    expect(screen.getByRole("button", { name: "Resume" })).toBeTruthy();
  });

  test("pairing and send are not in the bay toolbar: the action bar runs their commands [STU-060]", async () => {
    renderBay({ devSession: { devices } });
    await screen.findByRole("button", { name: "Developer console" });
    expect(screen.queryByRole("button", { name: "Pair a device" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Send to device" })).toBeNull();
  });

  test("selecting a node in Studio highlights it on the device [STU-131]", async () => {
    const commands: DevSessionServiceSendCommandRequest[] = [];
    const bay = renderBay({ devSession: { devices, commands } });
    fireEvent.click(await screen.findByRole("button", { name: "Developer console" }));
    fireEvent.click(await screen.findByRole("button", { name: "Highlight selection on device" }));
    bay.update({ selectedPath: "/pages/home/root/children/1/children/0" });
    await waitFor(() => expect(commands.map((c) => c.command.case)).toContain("inspectSelect"));
    const sent = commands.find((c) => c.command.case === "inspectSelect");
    expect(sent?.command.value).toMatchObject({ nodePath: "/pages/home/root/children/1/children/0" });
  });

  test("a device that cannot highlight the selection says why, once [STU-131]", async () => {
    const commands: DevSessionServiceSendCommandRequest[] = [];
    const failed = create(DevEventSchema, {
      sequence: 1n,
      deviceId: "d1",
      payload: {
        case: "commandResult",
        value: {
          commandId: "c1",
          status: DevCommandStatus.FAILED,
          error: { code: "PLX-9201", reason: "NODE_NOT_FOUND", message: "no node /pages/home/root is on screen" },
        },
      },
    });
    const bay = renderBay({ devSession: { devices, commands, events: [failed] } });
    fireEvent.click(await screen.findByRole("button", { name: "Developer console" }));
    fireEvent.click(await screen.findByRole("button", { name: "Highlight selection on device" }));
    bay.update({ selectedPath: "/pages/home/root" });
    const alert = await screen.findByRole("alert");
    expect(alert.textContent).toContain("The device could not highlight the selected widget");
    expect(alert.textContent).toContain("no node /pages/home/root is on screen");
    expect(screen.getAllByRole("alert")).toHaveLength(1);
  });

  test("with the editor open the session runs without the console: a tap still selects in Studio [STU-131]", async () => {
    const inspected: string[] = [];
    const tap = create(DevEventSchema, {
      sequence: 1n,
      deviceId: "d1",
      payload: { case: "inspect", value: { nodePath: "/pages/home/root/children/1/children/0", widget: "Text" } },
    });
    renderBay({ devSession: { devices, events: [tap] } }, { live: true, onInspect: (p) => inspected.push(p) });
    await waitFor(() => expect(inspected).toEqual(["/pages/home/root/children/1/children/0"]));
    // Live means a device has its connection open while the stream runs, not merely that a session exists (the test
    // catalogue does not format the plural "Live · 1 device", so the state is read).
    await waitFor(() => expect(document.querySelector(".dev-console-live")?.getAttribute("data-state")).toBe("live"));
    expect(screen.getByRole("button", { name: "Developer console" }).getAttribute("aria-expanded")).toBe("false");
  });

  test("a tap on the device selects the node in Studio [STU-131]", async () => {
    const inspected: string[] = [];
    const tap = create(DevEventSchema, {
      sequence: 1n,
      deviceId: "d1",
      payload: { case: "inspect", value: { nodePath: "/pages/home/root/children/1/children/0", widget: "Text" } },
    });
    renderBay({ devSession: { devices, events: [tap] } }, { onInspect: (p) => inspected.push(p) });
    fireEvent.click(await screen.findByRole("button", { name: "Developer console" }));
    await waitFor(() => expect(inspected).toEqual(["/pages/home/root/children/1/children/0"]));
    expect(resolveNodePath(screens, "/pages/home/root/children/1/children/0")).toEqual({ screen: "home", node: "c" });
  });

  test("device controls send one OpenScreen with locale, theme and text scale [STU-132]", async () => {
    const commands: DevSessionServiceSendCommandRequest[] = [];
    renderBay({ devSession: { devices, commands } });
    fireEvent.click(await screen.findByRole("button", { name: "Developer console" }));
    // The controls are the console's Device tab, beside the event tabs, not a section above them.
    fireEvent.click(await screen.findByRole("tab", { name: "Device" }));
    fireEvent.change(await screen.findByLabelText("Language"), { target: { value: "de" } });
    fireEvent.click(screen.getByRole("button", { name: "Apply" }));
    await waitFor(() => expect(commands.length).toBe(1));
    expect(commands[0]?.command.case).toBe("openScreen");
    expect(commands[0]?.command.value).toMatchObject({ route: "home", locale: "de", textScale: 1 });
  });

  test("a screenshot is requested, shown and stored as the screen thumbnail [STU-134] [WGT-031]", async () => {
    URL.createObjectURL = () => "blob:shot";
    URL.revokeObjectURL = () => undefined;
    const commands: DevSessionServiceSendCommandRequest[] = [];
    const uploads: string[] = [];
    const shot = create(DevEventSchema, {
      sequence: 1n,
      deviceId: "d1",
      payload: { case: "screenshot", value: { png: new Uint8Array([137, 80]), platformViewsNotCaptured: true } },
    });
    renderBay(
      { devSession: { devices, commands, events: [shot] } },
      {
        store: {
          upload: async (job) => {
            uploads.push(job.name);
          },
        },
      },
    );
    fireEvent.click(await screen.findByRole("button", { name: "Developer console" }));
    fireEvent.click(await screen.findByRole("button", { name: "Capture screenshot" }));
    await waitFor(() => expect(commands.some((c) => c.command.case === "captureScreenshot")).toBe(true));
    expect(await screen.findByAltText("Screenshot of the paired device")).toBeTruthy();
    expect(screen.getByText("Native views on the screen are not part of the capture.")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Save screenshot" }));
    await waitFor(() => expect(uploads).toEqual(["thumbnails/screen-home.png"]));
  });

  test("the autosave-to-device time is measured and shown [NFR-030]", async () => {
    let release: () => void = () => undefined;
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    const applied = create(DevEventSchema, {
      sequence: 1n,
      deviceId: "d1",
      payload: { case: "hotApply", value: { bundleSha256: "ab", pagesApplied: ["home"], applyMicros: 90_000n } },
    });
    const ticks = [1000, 1180];
    const bay = renderBay({ devSession: { devices, events: [applied], gate } }, { now: () => ticks.shift() ?? 0 });
    fireEvent.click(await screen.findByRole("button", { name: "Developer console" }));
    await screen.findByRole("tab", { name: "Logs" });
    bay.update({ accepted: 1 });
    await act(async () => release());
    expect((await screen.findByText("Autosave to device: 180 ms")).getAttribute("role")).toBe("status");
  });
});

describe("S6.4 pure parts", () => {
  test("a node path is the screen and the node's JSON Pointer in it, as the device names it from its source map, and round-trips [DEV-030] [CMP-041] (build log row 499)", () => {
    expect(nodePathOf(screens, "c")).toBe("/pages/home/root/children/1/children/0");
    expect(resolveNodePath(screens, "/pages/home/root/children/1/children/0")).toEqual({ screen: "home", node: "c" });
    expect(resolveNodePath(screens, "/pages/home/root")).toEqual({ screen: "home", node: "r" });
    expect(nodePathOf(screens, "missing")).toBeUndefined();
    expect(resolveNodePath(screens, "/pages/home/root/children/9")).toBeUndefined();
    expect(resolveNodePath(screens, "/pages/other/root")).toBeUndefined();
    expect(resolveNodePath(screens, "/root/children/0")).toBeUndefined();
    expect(resolveNodePath(screens, "elsewhere")).toBeUndefined();
  });

  test("the meter reports the time of the oldest unanswered autosave [NFR-030]", () => {
    const clock = [10, 20, 100, 150];
    const meter = createLatencyMeter(() => clock.shift() ?? 0);
    meter.accepted();
    meter.accepted();
    expect(meter.applied()).toBe(90);
    expect(meter.applied()).toBe(130);
    expect(meter.applied()).toBeUndefined();
  });

  test("screenshots are stored under per-use asset names [STU-134] [WGT-031]", async () => {
    expect(screenshotAssetName("slotPreview", "map")).toBe("previews/slot-map.png");
    expect(screenshotAssetName("translationContext", "home")).toBe("l10n-context/screen-home.png");
    const names: string[] = [];
    const out = await storeScreenshot(
      { upload: async (j) => void names.push(j.name) },
      "thumbnail",
      "home",
      new Uint8Array([1]),
    );
    expect(names).toEqual(["thumbnails/screen-home.png"]);
    expect(out.sha256).toHaveLength(64);
  });
});

describe("the console's state (DEV-020)", () => {
  test("says where the stream is and whether a device is connected", () => {
    expect(consoleStatus(false, "live", 1)).toEqual({ kind: "idle" });
    expect(consoleStatus(true, undefined, 0)).toEqual({ kind: "connecting" });
    expect(consoleStatus(true, "connecting", 1)).toEqual({ kind: "connecting" });
    expect(consoleStatus(true, "reconnecting", 1)).toEqual({ kind: "reconnecting" });
    expect(consoleStatus(true, "ended", 1)).toEqual({ kind: "ended" });
    expect(consoleStatus(true, "live", 0)).toEqual({ kind: "noDevice" });
    expect(consoleStatus(true, "live", 2)).toEqual({ kind: "live", devices: 2 });
  });
});

describe("a phone asking to join the session [DEV-002] (ADR-0104)", () => {
  const joinEvent = (state: DevJoinState) =>
    create(DevEventSchema, {
      sequence: 1n,
      payload: {
        case: "joinRequest",
        value: { requestId: "r1", phoneName: "Pixel 8", state, expiresAt: timestampFromMs(Date.now() + 60_000) },
      },
    });

  test("shows the number to pick on the phone, which only the session's person reads, and Deny refuses it", async () => {
    const calls: string[] = [];
    renderBay(
      {
        devSession: { devices, events: [joinEvent(DevJoinState.WAITING)] },
        phones: {
          phones: [],
          signIn: [],
          calls,
          joins: { r1: { state: DevJoinState.WAITING, number: 42, phoneName: "Pixel 8" } },
        },
      },
      { live: true },
    );
    const prompt = await screen.findByRole("alertdialog");
    expect(prompt.textContent).toContain("42");
    fireEvent.click(screen.getByRole("button", { name: "Deny" }));
    await waitFor(() => expect(calls).toEqual(["deny:r1"]));
    await waitFor(() => expect(screen.queryByRole("alertdialog") === null).toBe(true));
  });

  test("a request whose event never arrived still shows, from the open requests Studio reads", async () => {
    const calls: string[] = [];
    const waiting = { state: DevJoinState.WAITING, number: 57, phoneName: "Pixel 8" };
    renderBay(
      {
        devSession: { devices, events: [] },
        phones: { phones: [], signIn: [], calls, joins: { r2: waiting }, listed: { r2: waiting } },
      },
      { live: true },
    );
    const prompt = await screen.findByRole("alertdialog");
    expect(prompt.textContent).toContain("57");
  });

  test("a request that no longer waits, as one replayed from an earlier visit, shows nothing", async () => {
    const calls: string[] = [];
    renderBay(
      {
        devSession: { devices, events: [joinEvent(DevJoinState.WAITING)] },
        phones: {
          phones: [],
          signIn: [],
          calls,
          joins: { r1: { state: DevJoinState.EXPIRED, number: 0, phoneName: "Pixel 8" } },
        },
      },
      { live: true },
    );
    await waitFor(() => expect(document.querySelector(".dev-console-live")?.getAttribute("data-state")).toBe("live"));
    await new Promise((r) => setTimeout(r, 50));
    expect(screen.queryByRole("alertdialog")).toBeNull();
  });

  test("after a wrong number the phone stays out until the person lets it try again", async () => {
    const calls: string[] = [];
    renderBay(
      {
        devSession: { devices, events: [joinEvent(DevJoinState.FAILED)] },
        phones: {
          phones: [],
          signIn: [],
          calls,
          joins: { r1: { state: DevJoinState.FAILED, number: 0, phoneName: "Pixel 8" } },
        },
      },
      { live: true },
    );
    await screen.findByRole("alertdialog");
    expect(screen.queryByText("42")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Let it try again" }));
    await waitFor(() => expect(calls).toEqual(["retry:r1"]));
  });
});

describe("the screen editor opens a screen on a device with the action bar's data states [STU-130] [DEV-011]", () => {
  const documents = [
    {
      kind: "plugin",
      path: "plugin.json",
      json: {
        id: "pl",
        key: "pay",
        kind: "plugin",
        entryPage: "home",
        pages: ["home"],
        dataSources: [{ id: "d1", name: "rates", mock: { rate: 1 } }],
      },
    },
    {
      kind: "page",
      path: "pages/home.page.json",
      json: {
        id: "home",
        key: "home",
        route: "home",
        kind: "page",
        pageKind: "screen",
        root: { id: "r", type: "Column" },
      },
    },
  ];
  const surface = (): CanvasSurface => ({
    layoutScreens: (docs) => Promise.resolve(docs.map((d) => ({ id: d.id, contentHeight: 300 }))),
    setViewport: () => undefined,
    pan: () => undefined,
    zoomAbout: () => undefined,
    viewport: { x: 0, y: 0, zoom: 1 },
    dispose: () => undefined,
  });
  /** Picks an option of a select as a pointer does (the select ignores a pick made at once after it opens). */
  async function choose(option: HTMLElement): Promise<void> {
    await new Promise((resolve) => setTimeout(resolve, 400));
    fireEvent.pointerDown(option);
    fireEvent.mouseDown(option);
    fireEvent.pointerUp(option);
    fireEvent.mouseUp(option);
    fireEvent.click(option);
  }
  function openEditor(commands: DevSessionServiceSendCommandRequest[]) {
    renderApp(`/o/${orgA}/apps/app1/plugins/pl`, {
      permissions: ["plugin.edit", "devsession.create"],
      documents,
      surface,
      devSession: { devices, commands },
    });
  }
  /** Opens the screen with both senders: the action bar's Send to device, then the console's Device tab. */
  async function openWithBoth(commands: DevSessionServiceSendCommandRequest[]): Promise<void> {
    const bar = await screen.findByRole("toolbar", { name: "Canvas actions" }, { timeout: 5000 });
    const send = within(bar).getByRole("button", { name: "Send to device" }) as HTMLButtonElement;
    await waitFor(() => expect(send.disabled).toBe(false), { timeout: 5000 });
    fireEvent.click(send);
    const dialog = await screen.findByRole("dialog", { name: "Send to device" });
    fireEvent.click(await within(dialog).findByRole("button", { name: "Send" }));
    await waitFor(() => expect(commands.length).toBe(1));
    fireEvent.click(within(dialog).getByRole("button", { name: "Close" }));
    fireEvent.click(await screen.findByRole("button", { name: "Developer console" }));
    fireEvent.click(await screen.findByRole("tab", { name: "Device" }));
    fireEvent.click(await screen.findByRole("button", { name: "Apply" }));
    await waitFor(() => expect(commands.length).toBe(2));
  }
  const mocksOf = (c: DevSessionServiceSendCommandRequest | undefined) =>
    c?.command.case === "openScreen" ? c.command.value.mocks.map((x) => ({ source: x.source, state: x.state })) : null;

  test("a data state chosen in the action bar goes with the screen, as plugin key and source name [STU-130]", async () => {
    const commands: DevSessionServiceSendCommandRequest[] = [];
    openEditor(commands);
    const bar = await screen.findByRole("toolbar", { name: "Canvas actions" }, { timeout: 5000 });
    fireEvent.click(within(bar).getByRole("button", { name: "Preview" }));
    const popover = await screen.findByRole("dialog", { name: "Preview" });
    fireEvent.click(within(popover).getByRole("combobox", { name: "Data state" }));
    await choose(await screen.findByRole("option", { name: "Error" }));
    await waitFor(() =>
      expect(within(popover).getByRole("combobox", { name: "Data state" }).textContent).toContain("Error"),
    );
    fireEvent.keyDown(popover, { key: "Escape" });
    await openWithBoth(commands);
    expect(commands.map(mocksOf)).toEqual([
      [{ source: "pay/rates", state: "error" }],
      [{ source: "pay/rates", state: "error" }],
    ]);
  }, 20000);

  test("a source left at its default sends no mock selection [STU-130]", async () => {
    const commands: DevSessionServiceSendCommandRequest[] = [];
    openEditor(commands);
    await openWithBoth(commands);
    expect(commands.map(mocksOf)).toEqual([[], []]);
  }, 20000);
});
