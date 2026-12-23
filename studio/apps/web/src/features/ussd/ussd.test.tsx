// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { afterEach, describe, expect, test } from "bun:test";
import { ShortCodeState } from "@plux/api";
import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { orgA, renderApp, type Upstream } from "../../test-harness.tsx";
import { moved } from "./route-model.ts";

afterEach(cleanup);

// The first screen of a file loads the area's code, which takes a while on a busy machine.
const slow = { timeout: 10_000 };

const manage = ["ussd.view", "ussd.shortcodes.manage"];

const open = (path: string, state: Upstream = {}) =>
  renderApp(`/o/${orgA}/ussd${path}`, { permissions: manage, ...state });

const type = (label: string, value: string) =>
  fireEvent.change(screen.getByRole("textbox", { name: label }), { target: { value } });

describe("short codes", () => {
  // Verifies: STU-140.
  test("registers a code and shows what to dial to prove it [STU-140]", async () => {
    const sent: unknown[] = [];
    open("", { ussd: { sent } });
    await screen.findByText("No short code is registered yet.", {}, slow);
    type("Code, without star and hash", "804");
    type("Country (two letters)", "et");
    fireEvent.click(screen.getByRole("button", { name: "Register short code" }));
    await screen.findByText("Not proven");
    fireEvent.click(screen.getByRole("button", { name: "Prove ownership" }));
    await screen.findByText(/\*804\*4471#/);
    expect(sent).toEqual([{ register: "804", country: "ET" }, { prove: "sc1" }]);
  });

  // Verifies: STU-140.
  test("asks before a code is released [STU-140]", async () => {
    const sent: unknown[] = [];
    open("", { ussd: { sent, codes: [{ id: "sc1", code: "804" }] } });
    fireEvent.click(await screen.findByRole("button", { name: "Release" }, slow));
    const dialog = await screen.findByRole("alertdialog", { name: "Release 804?" });
    expect(sent).toEqual([]);
    fireEvent.click(within(dialog).getByRole("button", { name: "Release" }));
    await screen.findByText("No short code is registered yet.");
    expect(sent).toEqual([{ release: "sc1" }]);
  });

  // Verifies: STU-140.
  test("disables changes without the permission [STU-140]", async () => {
    renderApp(`/o/${orgA}/ussd`, { permissions: ["ussd.view"], ussd: { codes: [{ id: "sc1", code: "804" }] } });
    const release = await screen.findByRole("button", { name: "Release" }, slow);
    expect(release.getAttribute("aria-disabled")).toBe("true");
    expect(screen.getByRole("button", { name: "Register short code" }).getAttribute("aria-disabled")).toBe("true");
  });

  // Verifies: STU-140.
  test("lets an installation administrator approve a proven code, and refuse only with a note [STU-140]", async () => {
    const sent: unknown[] = [];
    renderApp("/installation/ussd", {
      installationAdmin: true,
      ussd: { sent, codes: [{ id: "sc1", code: "804", orgId: orgA, state: ShortCodeState.PROVEN }] },
    });
    const refuse = await screen.findByRole("button", { name: "Refuse" }, slow);
    expect(refuse.getAttribute("aria-disabled")).toBe("true");
    fireEvent.click(screen.getByRole("button", { name: "Approve" }));
    await screen.findByText("No short code waits for a decision.");
    expect(sent).toEqual([{ decide: "sc1", approve: true, note: "" }]);
  });
});

describe("routes and menu", () => {
  const menu = [
    { appId: "app1", environment: "production", label: "Pay" },
    { appId: "app2", environment: "production", label: "Save" },
  ];
  const state = (extra: object): Upstream => ({
    ussd: { codes: [{ id: "sc1", code: "804" }], routes: { version: 3, menu }, ...extra },
  });

  // Verifies: STU-139.
  test("reorders the menu from the keyboard, previews it and saves the version it read [STU-139]", async () => {
    const sent: unknown[] = [];
    open("/codes/sc1", state({ sent }));
    fireEvent.click(await screen.findByRole("button", { name: "Move entry 2 up" }, slow));
    expect(screen.getByText("1. Save")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await screen.findByText("Saved.");
    expect(sent).toEqual([{ version: 3, menu: ["app2", "app1"] }]);
  });

  // Verifies: STU-139.
  test("reorders the menu by dragging an entry onto another [STU-139]", async () => {
    open("/codes/sc1", state({}));
    fireEvent.dragStart(await screen.findByRole("button", { name: "Drag to reorder entry 2" }, slow));
    fireEvent.drop(screen.getByRole("listitem", { name: "Entry 1" }));
    await screen.findByText("1. Save");
  });

  // Verifies: STU-140.
  test("says on the entry why the server blocks it [STU-140]", async () => {
    open("/codes/sc1", state({ refuseRoutes: "PLX-3201: menu entry 2 opens an app the organisation does not have" }));
    fireEvent.click(await screen.findByRole("button", { name: "Save" }, slow));
    const entry = screen.getByRole("listitem", { name: "Entry 2" });
    await waitFor(() => expect(within(entry).queryByRole("alert") !== null).toBe(true));
    expect(within(entry).getByRole("alert").textContent).toContain("the organisation does not have");
  });

  // Verifies: STU-140.
  test("offers to reload after someone else changed the routes [STU-140]", async () => {
    open("/codes/sc1", state({ refuseRoutes: "PLX-1030: the routes are at version 4, not 3; read them again" }));
    fireEvent.click(await screen.findByRole("button", { name: "Save" }, slow));
    await screen.findByText("Someone else changed the routes. Reload to see them.");
    expect(screen.getByRole("button", { name: "Reload" })).toBeTruthy();
  });

  test("moving past either end leaves the order", () => {
    expect(moved([1, 2], 0, -1)).toEqual([1, 2]);
    expect(moved([1, 2, 3], 2, 0)).toEqual([3, 1, 2]);
  });
});
