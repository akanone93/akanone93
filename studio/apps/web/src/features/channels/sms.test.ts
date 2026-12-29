// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { describe, expect, test } from "bun:test";
import { addAfterPortRecipe, buildCatalogue } from "../action-graph/graph-model.ts";
import { readsAny, sensitivePaths, smsTemplatesOf } from "./model.ts";

describe("sendSms on the canvas", () => {
  test("the quick add continues a failure branch with a sendSms step, as one change [STU-148]", () => {
    const catalogue = buildCatalogue();
    const entry = catalogue.find((e) => e.action === "sendSms");
    const doc = { steps: [{ id: "call", action: "apiCall" }] };
    if (entry !== undefined) {
      addAfterPortRecipe({ kind: "graph", path: "graph.json" }, entry, "send", catalogue, "call", {
        name: "onError",
        kind: "onError",
        type: "",
      })(doc);
    }
    // The template is left out, so that the compiler says it is missing.
    expect(doc.steps).toEqual([
      { id: "call", action: "apiCall", onError: "send" },
      { id: "send", action: "sendSms" },
    ] as never);
  });

  test("the form's fields come from the plugin's templates [STU-148]", () => {
    const templates = smsTemplatesOf({
      smsTemplates: [{ key: "receipt", params: [{ name: "code", type: "string" }] }],
    });
    expect(templates).toEqual([{ key: "receipt", params: [{ name: "code", type: "string", required: false }] }]);
    expect(smsTemplatesOf({})).toEqual([]);
  });

  test("a sensitive value is refused as an SMS parameter [STU-148]", () => {
    const paths = sensitivePaths(
      { state: [{ name: "token", sensitive: true }] },
      { state: [{ name: "count" }] },
      { forms: [{ name: "login", fields: [{ name: "pin", sensitive: true }, { name: "user" }] }] },
    );
    expect(paths).toEqual(["app.token", "page.login.values.pin"]);
    expect(readsAny({ $expr: '"PIN " + page.login.values.pin' }, paths)).toBe(true);
    expect(readsAny({ $expr: "app.token" }, paths)).toBe(true);
    expect(readsAny({ $expr: "app.tokens + page.login.values.user" }, paths)).toBe(false);
    expect(readsAny("app.token", paths)).toBe(false);
  });
});
