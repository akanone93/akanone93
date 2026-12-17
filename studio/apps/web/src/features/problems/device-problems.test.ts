// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { describe, expect, test } from "bun:test";
import { create } from "@bufbuild/protobuf";
import { DevEventSchema } from "@plux/api";
import {
  currentReports,
  type DeviceOverflow,
  deviceOverflowOf,
  deviceProblems,
  noDeviceReports,
  withDeviceOverflow,
  withSession,
} from "./device-problems.ts";

/** The runtime's report of a layout error at a node (build log row 390): PLX-4001 with the node's path. */
const reported = (nodePath: string, what: string, code = "PLX-4001") =>
  create(DevEventSchema, {
    sequence: 1n,
    deviceId: "d1",
    payload: {
      case: "error",
      value: { error: { code, reason: "nodeBuildFailed", message: `node ${nodePath}: ${what}` }, nodePath },
    },
  });

const home = {
  path: "plugins/pl/pages/home.page.json",
  kind: "page",
  parsed: {
    id: "home-id",
    key: "home",
    root: {
      id: "r",
      type: "Scaffold",
      slots: { body: { id: "col", type: "Column", children: [{ id: "t", type: "Text" }] } },
    },
  },
};
const pages = [home];
const words = {
  placed: (widget: string, side: string, pixels: number, device: string) =>
    `${device}: ${widget} by ${pixels} at the ${side}`,
  unplaced: (node: string, side: string, pixels: number, device: string) =>
    `${device}: node ${node} by ${pixels} at the ${side}`,
};
const names = new Map([["d1", "Pixel 9"]]);
const overflow = (nodePath: string, pixels: string, side = "bottom"): DeviceOverflow => {
  const found = deviceOverflowOf(
    reported(nodePath, `A RenderFlex overflowed by ${pixels} pixels on the ${side}.`),
    "s1",
  );
  if (found === undefined) {
    throw new Error("not an overflow");
  }
  return found;
};

describe("a paired device's layout overflows in Problems (build log row 423) [DEV-020]", () => {
  test("only a RenderFlex overflow the device reports as PLX-4001 at a node is one", () => {
    expect(overflow("pl/home/8", "732")).toEqual({
      session: "s1",
      deviceId: "d1",
      nodePath: "pl/home/8",
      pixels: 732,
      side: "bottom",
    });
    expect(overflow("pl/home/8", "5.5", "right").pixels).toBe(5.5);
    expect(deviceOverflowOf(reported("pl/home/8", "RenderFlex children have non-zero flex"), "s1")).toBeUndefined();
    expect(
      deviceOverflowOf(reported("pl/home/8", "A RenderFlex overflowed by 3 pixels on the bottom.", "PLX-5301"), "s1"),
    ).toBeUndefined();
    expect(deviceOverflowOf(reported("", "A RenderFlex overflowed by 3 pixels on the bottom."), "s1")).toBeUndefined();
    const log = create(DevEventSchema, { payload: { case: "log", value: { message: "A RenderFlex overflowed" } } });
    expect(deviceOverflowOf(log, "s1")).toBeUndefined();
  });

  test("a document path is placed at its node, as the device inspector places a tap (STU-131)", () => {
    const reports = withDeviceOverflow(
      noDeviceReports,
      overflow("/pages/home-id/root/slots/body", "732"),
      pages,
      undefined,
    );
    expect(deviceProblems(currentReports(reports, pages), names, words)).toEqual([
      {
        code: "PLX-4001",
        severity: "warning",
        file: "plugins/pl/pages/home.page.json",
        path: "/root/slots/body",
        message: "Pixel 9: Column by 732 at the bottom",
      },
    ]);
  });

  test("a runtime path names its page by key but not its node: it stands at the page's root, with the device's path", () => {
    const reports = withDeviceOverflow(noDeviceReports, overflow("pl/home/8", "12"), pages, "pl");
    expect(deviceProblems(reports, names, words)).toEqual([
      {
        code: "PLX-4001",
        severity: "warning",
        file: "plugins/pl/pages/home.page.json",
        path: "/root",
        message: "Pixel 9: node pl/home/8 by 12 at the bottom",
      },
    ]);
    // Another plugin's page, or a page this plugin does not have, is not this canvas's.
    expect(withDeviceOverflow(noDeviceReports, overflow("other/home/8", "12"), pages, "pl").byNode.size).toBe(0);
    expect(withDeviceOverflow(noDeviceReports, overflow("pl/gone/8", "12"), pages, "pl").byNode.size).toBe(0);
  });

  test("a report names the device's screen size and text scale when the session knows them from its screenshot (build log row 453)", () => {
    const screen = { width: 411, height: 891, textScale: 1.3 };
    const found = deviceOverflowOf(
      reported("/pages/home-id/root/slots/body", "A RenderFlex overflowed by 28 pixels on the bottom."),
      "s1",
      screen,
    );
    expect(found).toMatchObject({ pixels: 28, screen });
    const sized = {
      placed: (widget: string, _side: string, pixels: number, device: string, on?: typeof screen) =>
        `${device} ${on === undefined ? "?" : `${on.width}x${on.height}@${on.textScale}`}: ${widget} by ${pixels}`,
      unplaced: (node: string, _side: string, pixels: number, device: string, on?: typeof screen) =>
        `${device} ${on === undefined ? "?" : `${on.width}x${on.height}@${on.textScale}`}: ${node} by ${pixels}`,
    };
    const reports =
      found === undefined ? noDeviceReports : withDeviceOverflow(noDeviceReports, found, pages, undefined);
    expect(deviceProblems(reports, names, sized).map((p) => p.message)).toEqual(["Pixel 9 411x891@1.3: Column by 28"]);
    // Without a screenshot of the device, the report stays as it was.
    const plain = withDeviceOverflow(noDeviceReports, overflow("pl/home/8", "12"), pages, "pl");
    expect(deviceProblems(plain, names, sized).map((p) => p.message)).toEqual(["Pixel 9 ?: pl/home/8 by 12"]);
  });

  test("one entry per node: the latest report wins, from whichever device; a device without a name shows its id", () => {
    let reports = withDeviceOverflow(
      noDeviceReports,
      overflow("/pages/home-id/root/slots/body", "732"),
      pages,
      undefined,
    );
    reports = withDeviceOverflow(
      reports,
      { ...overflow("/pages/home-id/root/slots/body", "40"), deviceId: "d2" },
      pages,
      undefined,
    );
    expect(deviceProblems(reports, names, words).map((p) => p.message)).toEqual(["d2: Column by 40 at the bottom"]);
  });

  test("the reports go when the session ends or another starts, and when their page's draft changes", () => {
    const reports = withDeviceOverflow(
      noDeviceReports,
      overflow("/pages/home-id/root/slots/body", "732"),
      pages,
      undefined,
    );
    expect(withSession(reports, "s1")).toBe(reports);
    expect(withSession(reports, undefined).byNode.size).toBe(0);
    expect(withSession(reports, "s2").byNode.size).toBe(0);
    // A report of another session starts that session's list.
    const next = withDeviceOverflow(reports, { ...overflow("pl/home/8", "9"), session: "s2" }, pages, "pl");
    expect([...next.byNode.keys()]).toEqual(["pl/home/8"]);
    // The same draft, parsed again, keeps them; an edited page drops them.
    expect(currentReports(reports, [structuredClone(home)])).toBe(reports);
    const edited = { ...home, parsed: { ...home.parsed, root: { id: "r", type: "Scaffold" } } };
    expect(currentReports(reports, [edited]).byNode.size).toBe(0);
  });
});
