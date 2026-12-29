// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import { act, cleanup, render, screen } from "@testing-library/react";
import type { CanvasSurface } from "../plugin-canvas/surface.ts";
import { browserSurface } from "../plugin-canvas/surface.ts";
import { FollowedZoomControls } from "./canvas-chrome.tsx";
import { ViewMap } from "./view-map.tsx";

/** The frames the page asked for and that have not run: a test runs them one at a time. */
let frames: Map<number, FrameRequestCallback>;
const real = { request: globalThis.requestAnimationFrame, cancel: globalThis.cancelAnimationFrame };

beforeEach(() => {
  frames = new Map();
  let id = 0;
  globalThis.requestAnimationFrame = (run) => {
    id += 1;
    frames.set(id, run);
    return id;
  };
  globalThis.cancelAnimationFrame = (at) => void frames.delete(at);
});

afterEach(() => {
  cleanup();
  globalThis.requestAnimationFrame = real.request;
  globalThis.cancelAnimationFrame = real.cancel;
});

/** Runs the frames asked for so far, as one screen refresh does. */
const refresh = () =>
  act(() => {
    const due = [...frames.values()];
    frames.clear();
    for (const run of due) {
      run(0);
    }
  });

/** A surface that says when its view changes, as the browser's does. */
function telling(zoom: number) {
  const listeners = new Set<() => void>();
  let viewport = { x: 0, y: 0, zoom };
  return {
    surface: {
      get viewport() {
        return viewport;
      },
      onView: (changed: () => void) => {
        listeners.add(changed);
        return () => void listeners.delete(changed);
      },
    } as unknown as CanvasSurface,
    zoomTo: (z: number) => {
      viewport = { ...viewport, zoom: z };
      for (const l of listeners) {
        l();
      }
    },
    listeners,
  };
}

const zoomLabels = {
  zoomControls: "Zoom",
  zoomIn: "Zoom in",
  zoomOut: "Zoom out",
  zoomToFit: "Zoom to fit",
  zoomReset: (percent: number) => `Reset zoom from ${percent}%`,
  zoomPercent: (percent: number) => `${percent}%`,
};
const noop = () => undefined;

/** The two readers of the view that every canvas shows: the zoom controls and the view map. */
function Readers({ surface }: { readonly surface: () => CanvasSurface | null }) {
  return (
    <>
      <FollowedZoomControls
        surface={surface}
        zoom={1}
        messages={zoomLabels}
        onZoomIn={noop}
        onZoomOut={noop}
        onReset={noop}
        onFit={noop}
      />
      <ViewMap
        surface={surface}
        canvas={() => ({ clientWidth: 1000, clientHeight: 600 }) as unknown as HTMLElement}
        items={[{ id: "home", l: 0, t: 0, r: 390, b: 844 }]}
        labels={{ label: "Map", hide: "Hide the map", show: "Show the map" }}
        onView={noop}
      />
    </>
  );
}

describe("[STU-120] a canvas nobody touches", () => {
  test("runs no frames, and its readers follow the view when it moves", () => {
    const { surface, zoomTo } = telling(0.5);
    render(<Readers surface={() => surface} />);
    refresh();
    expect(frames.size).toBe(0);
    expect(screen.getByRole("button", { name: "Reset zoom from 50%" })).toBeTruthy();
    zoomTo(0.4);
    zoomTo(0.25);
    refresh();
    expect(screen.getByRole("button", { name: "Reset zoom from 25%" })).toBeTruthy();
    expect(frames.size).toBe(0);
  });

  test("a surface that comes later, or takes the place of another, is followed", () => {
    const first = telling(0.5);
    const second = telling(2);
    let now: CanvasSurface | null = null;
    const view = render(<Readers surface={() => now} />);
    refresh();
    now = first.surface;
    refresh();
    expect(screen.getByRole("button", { name: "Reset zoom from 50%" })).toBeTruthy();
    // The page disposes the first surface, which says so, and starts another.
    now = second.surface;
    first.zoomTo(0.5);
    refresh();
    expect(screen.getByRole("button", { name: "Reset zoom from 200%" })).toBeTruthy();
    expect(first.listeners.size).toBe(0);
    view.unmount();
    expect(second.listeners.size).toBe(0);
    expect(frames.size).toBe(0);
  });

  test("the browser's surface says when its view or size changes and when it ends", () => {
    const surface = browserSurface(document.createElement("canvas"), { width: 10, height: 10, dpr: 1 });
    let told = 0;
    const leave = surface.onView?.(() => {
      told += 1;
    });
    surface.setViewport(1, 2, 0.5);
    expect([told, surface.viewport.zoom]).toEqual([1, 0.5]);
    surface.setViewport(Number.NaN, 2, 0.5);
    expect(told).toBe(1);
    surface.resize?.(20, 20, 1);
    expect(told).toBe(2);
    surface.dispose();
    expect(told).toBe(3);
    leave?.();
    surface.dispose();
    expect(told).toBe(3);
  });
});
