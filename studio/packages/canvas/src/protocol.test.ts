// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { describe, expect, test } from "bun:test";
import { defaultScreenTheme } from "@plux/layout";
import {
  type HostMessage,
  PROTOCOL_VERSION,
  readHostMessage,
  readWorkerMessage,
  type WorkerMessage,
} from "./protocol.ts";

const v = PROTOCOL_VERSION;

const hostMessages: HostMessage[] = [
  {
    v,
    type: "init",
    canvas: { width: 10, height: 10 },
    width: 10,
    height: 10,
    dpr: 2,
    options: {
      renderer: "auto",
      tileSize: 512,
      background: 0xffffffff,
      grid: { spacing: 20, radius: 1, minGap: 12, color: 0x00000040 },
      fonts: [new ArrayBuffer(4)],
      fontFamily: "Noto Sans",
      measureFrames: false,
    },
  },
  { v, type: "patch", ops: [{ op: "move", id: "a", dx: 1, dy: 2 }, { op: "remove", id: "b" }, { op: "clear" }] },
  { v, type: "viewport", change: { op: "zoom", factor: 1.5, x: 10, y: 20 } },
  { v, type: "interaction", phase: "start", kind: "drag", ids: ["a"] },
  { v, type: "resize", width: 100, height: 50, dpr: 1 },
  { v, type: "snapshot", requestId: 7 },
  {
    v,
    type: "screens",
    requestId: 4,
    screens: [
      {
        id: "home",
        title: "Home",
        x: 10,
        y: 20,
        root: { id: "c", type: "Column", children: [{ id: "t", type: "Text", props: { data: "Hi" } }] },
      },
      { id: "empty", title: "Empty", x: 500, y: 20, root: null },
    ],
    style: {
      deviceHeight: 844,
      theme: { ...defaultScreenTheme },
      frame: 0xffffffff,
      frameStroke: 1,
      box: 2,
      boxStroke: 3,
      placeholder: 4,
      text: 5,
      overflowFill: 6,
      overflowBox: 7,
      overflowText: 8,
      overflowStroke: 9,
    },
  },
  // The device range check (build log row 453): screens, the style and the devices with their text scales.
  {
    v,
    type: "range",
    requestId: 9,
    screens: [
      {
        id: "home",
        root: { id: "r", type: "Row", children: [] },
        scaled: [{ id: "r", path: ["props", "spacing"], expr: "8.0 * device.textScale" }],
      },
    ],
    style: {
      deviceHeight: 844,
      theme: { ...defaultScreenTheme },
      frame: 0xffffffff,
      frameStroke: 1,
      box: 2,
      boxStroke: 3,
      placeholder: 4,
      text: 5,
      overflowFill: 6,
      overflowBox: 7,
      overflowText: 8,
      overflowStroke: 9,
    },
    configs: [
      {
        device: "android-small",
        width: 360,
        height: 800,
        padding: { top: 24, right: 0, bottom: 24, left: 0 },
        textScale: 2,
      },
      {
        device: "ipad",
        width: 820,
        height: 1180,
        padding: { top: 24, right: 0, bottom: 20, left: 0 },
        textScale: 1,
        adaptiveOnly: true,
      },
    ],
  },
  { v, type: "dispose" },
];

const workerMessages: WorkerMessage[] = [
  {
    v,
    type: "ready",
    renderer: {
      kind: "webgl",
      glRenderer: "SwiftShader",
      software: true,
      majorPerformanceCaveat: true,
      tiles: true,
    },
  },
  {
    v,
    type: "snapshot",
    requestId: 7,
    model: { version: 1, viewport: { x: 0, y: 0, zoom: 1, width: 10, height: 10 }, frames: [], nodes: [] },
  },
  {
    v,
    type: "screens",
    requestId: 4,
    ops: [
      { op: "clear" },
      { op: "add", item: { kind: "text", id: "home/t", x: 1, y: 2, w: 3, text: "Hi", size: 16, color: 5, z: 2 } },
      {
        op: "add",
        item: { kind: "text", id: "home/b", x: 1, y: 2, w: 3, text: "Hi", size: 16, color: 5, weight: "bold", z: 2 },
      },
      {
        op: "add",
        item: { kind: "rect", id: "home/r", x: 1, y: 2, w: 3, h: 4, radius: 2, fill: 5, shadow: true, z: 1 },
      },
      // A rotated widget's box, under a rotated ancestor's clip (STU-005).
      {
        op: "add",
        item: {
          kind: "rect",
          id: "home/q",
          x: 1,
          y: 2,
          w: 3,
          h: 4,
          radius: 0,
          turn: [0, 1, -1, 0, 5, 1],
          clips: [{ x: 0, y: 0, w: 9, h: 9, turn: [0, 1, -1, 0, 5, 1] }],
          z: 1,
        },
      },
    ],
    heights: [
      { id: "home", contentHeight: 900 },
      // A flex cut at its box's edge (build log row 423).
      { id: "list", contentHeight: 844, flexOverflows: [{ id: "col", type: "Column", side: "bottom", pixels: 732 }] },
    ],
  },
  {
    v,
    type: "range",
    requestId: 9,
    findings: [
      {
        screen: "home",
        id: "r",
        type: "Row",
        side: "right",
        pixels: 28,
        devices: ["android-small"],
        where: "narrow",
        limit: 380,
      },
      {
        screen: "home",
        id: "t",
        type: "Row",
        side: "right",
        pixels: 4,
        devices: ["iphone-se"],
        where: "some",
        scaleFrom: 1.3,
      },
    ],
  },
  { v, type: "error", message: "boom" },
];

describe("[STU-003] canvas worker protocol", () => {
  test("every host message survives structured clone and is read back", () => {
    for (const message of hostMessages) {
      const copy = structuredClone(message);
      expect(copy).toEqual(message);
      expect(readHostMessage(copy)).toEqual(message);
      if (message.type !== "snapshot" && message.type !== "screens" && message.type !== "range") {
        expect(readWorkerMessage(copy)).toBeUndefined();
      }
    }
  });

  test("every worker message survives structured clone and is read back", () => {
    for (const message of workerMessages) {
      const copy = structuredClone(message);
      expect(readWorkerMessage(copy)).toEqual(message);
    }
  });

  test("[STU-121] a screensUpdate message (changed screens, removed ids) survives structured clone", () => {
    const full = hostMessages.find((m): m is Extract<HostMessage, { type: "screens" }> => m.type === "screens");
    if (full === undefined) {
      throw new Error("no screens message");
    }
    const update: HostMessage = {
      v,
      type: "screensUpdate",
      requestId: 5,
      screens: full.screens.slice(0, 1),
      removed: ["empty"],
      style: full.style,
    };
    const copy = structuredClone(update);
    expect(readHostMessage(copy)).toEqual(update);
    expect(readWorkerMessage({ ...copy })).toBeUndefined();
  });

  test("other versions, unknown types and non-objects are rejected", () => {
    expect(readHostMessage({ v: v + 1, type: "patch", ops: [] })).toBeUndefined();
    expect(readHostMessage({ v, type: "eval" })).toBeUndefined();
    expect(readHostMessage(null)).toBeUndefined();
    expect(readWorkerMessage("frame")).toBeUndefined();
  });
});
