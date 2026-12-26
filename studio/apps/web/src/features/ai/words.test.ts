// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { describe, expect, test } from "bun:test";
import { create } from "@bufbuild/protobuf";
import { Code, ConnectError } from "@connectrpc/connect";
import { setupI18n } from "@lingui/core";
import { AiChangeSchema, AiProposalStatus, AiTaskAvailabilitySchema } from "@plux/api";
import { change } from "../../test-ai.ts";
import { loadSourceCatalogue } from "../../test-harness.tsx";
import { LockUnavailable } from "../editor/lock-controller.ts";
import { aiMessages } from "./ai.messages.ts";
import { failureText, describe as say, statusText, unavailableText } from "./words.ts";

const i18n = setupI18n({ locale: "en", messages: { en: loadSourceCatalogue() } });
const m = aiMessages(i18n);
const types = new Map([
  ["title", "Text"],
  ["body", "Column"],
]);
const words = (...args: Parameters<typeof change>) => say(create(AiChangeSchema, change(...args)), types, m);

describe("[AI-005] what each change says", () => {
  test("a new document by what it is and its name", () => {
    const made = (after: unknown, file = "pages/a.page.json") => words(1, "createDocument", { after, file }).title;
    expect(made({ kind: "page", title: "Sign in" })).toBe("New screen Sign in");
    expect(made({ kind: "component", name: "Price" })).toBe("New component Price");
    expect(made({ kind: "actionGraph", key: "save" })).toBe("New action flow save");
    expect(made({ kind: "mock" }, "mocks/pay.mock.json")).toBe("New document pay.mock.json");
  });

  test("a widget added, replaced, moved or removed, by its type", () => {
    const button = { id: "b", type: "FilledButton" };
    expect(words(1, "insertNode", { node: "b", target: "body", after: button }).title).toBe(
      "Add FilledButton to Column",
    );
    expect(words(1, "replaceNode", { target: "title", after: button }).title).toBe("Replace Text");
    expect(words(1, "moveNode", { node: "title", target: "body" }).title).toBe("Move Text to Column");
    expect(words(1, "deleteNode", { target: "title" }).title).toBe("Remove Text");
  });

  test("a value with what it was and is", () => {
    expect(words(1, "setValue", { target: "title", path: "/props/data", before: "Home", after: "Start" })).toEqual({
      title: "Set data of Text",
      detail: "Home → Start",
    });
    expect(words(1, "setValue", { target: "title", path: "/props/data", after: "Start" }).detail).toBe(
      "nothing → Start",
    );
    expect(words(1, "unsetValue", { target: "unknown", path: "/title", before: "Home" })).toEqual({
      title: "Clear title of the screen",
      detail: "Home → nothing",
    });
  });

  test("a document itself by what it is, since it has no widget type", () => {
    const set = (file: string) => words(1, "setValue", { target: "x", path: "/description", file, after: "A" }).title;
    expect(set("pages/a.page.json")).toBe("Set description of the screen");
    expect(set("actions/pay.graph.json")).toBe("Set description of the flow");
    expect(set("components/price.component.json")).toBe("Set description of the component");
    expect(set("plugins/shop/plugin.json")).toBe("Set description of the plugin");
    expect(set("app.json")).toBe("Set description of the app");
  });

  test("an entry added, changed or removed, by its name", () => {
    const entry = { name: "email", path: "/state" };
    expect(words(1, "upsertEntry", { ...entry, after: {} }).title).toBe("Add email to state");
    expect(words(1, "upsertEntry", { ...entry, before: {}, after: {} }).title).toBe("Change email in state");
    expect(words(1, "removeEntry", { ...entry, before: {} }).title).toBe("Remove email from state");
  });

  test("a change this version of Studio does not know is still named", () => {
    expect(words(1, "renameNode", { path: "/key" }).title).toBe("renameNode key");
  });
});

describe("[AI-006] refusals and states in words", () => {
  test("a refusal keeps the reason of the server, and of the lock", () => {
    const refused = new ConnectError("PLX-9007: 30 requests were used this hour", Code.ResourceExhausted);
    expect(failureText({ doing: "start", error: refused }, m)).toContain("30 requests were used this hour");
    expect(failureText({ doing: "accept", error: new LockUnavailable() }, m)).toEndWith(m.locked);
  });

  test("why a task cannot be used, and in the server's words where Studio has none", () => {
    const reason = (code: string) =>
      unavailableText(create(AiTaskAvailabilitySchema, { code, reason: "The model is being replaced." }), m);
    expect(reason("PLX-9005")).toContain("No model");
    expect(reason("PLX-9006")).toContain("does not use AI");
    expect(reason("PLX-8030")).toContain("ai.use");
    expect(reason("PLX-9999")).toBe("The model is being replaced.");
  });

  test("every state of a request has its own word", () => {
    const states = [1, 2, 3, 4, 5, 6, 7, 8, 9].map((s) => statusText(s as AiProposalStatus, m));
    expect(new Set(states).size).toBe(states.length);
    expect(statusText(AiProposalStatus.READY, m)).toBe("Waits for your decision");
  });
});
