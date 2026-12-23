// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { describe, expect, test } from "bun:test";
import { alwaysOnDemand, deliveryOf, withDelivery } from "./asset-delivery.ts";

const index = {
  kind: "assetIndex",
  assets: [
    { id: "a-photo", key: "photo", file: "images/photo.jpg", mediaType: "image/jpeg" },
    { id: "a-meter", key: "meter", file: "motion/meter.riv", mediaType: "application/riv", delivery: "onDemand" },
    { id: "a-clip", key: "clip", file: "media/clip.mp4", mediaType: "video/mp4" },
  ],
};

describe("[AST-005] an asset's delivery in the asset index", () => {
  test("video and audio are always on demand; anything else as its entry says, with the release by default", () => {
    expect(alwaysOnDemand("video/mp4")).toBe(true);
    expect(alwaysOnDemand("audio/mpeg")).toBe(true);
    expect(alwaysOnDemand("image/png")).toBe(false);
    expect(deliveryOf(index, "a-clip", "video/mp4")).toBe("onDemand");
    expect(deliveryOf(index, "a-meter", "application/riv")).toBe("onDemand");
    expect(deliveryOf(index, "a-photo", "image/jpeg")).toBe("bundled");
    expect(deliveryOf(undefined, "a-photo", "image/jpeg")).toBe("bundled");
  });

  test("a choice is written to the asset's entry; with the release drops the field, the default", () => {
    const on = withDelivery(index, "a-photo", "onDemand");
    expect(on?.["assets"]).toEqual([
      { id: "a-photo", key: "photo", file: "images/photo.jpg", mediaType: "image/jpeg", delivery: "onDemand" },
      index.assets[1],
      index.assets[2],
    ]);
    const off = withDelivery(index, "a-meter", "bundled");
    expect(off?.["assets"]).toEqual([
      index.assets[0],
      { id: "a-meter", key: "meter", file: "motion/meter.riv", mediaType: "application/riv" },
      index.assets[2],
    ]);
    expect(off?.["kind"]).toBe("assetIndex");
    expect(withDelivery(index, "a-gone", "onDemand")).toBeUndefined();
  });
});
