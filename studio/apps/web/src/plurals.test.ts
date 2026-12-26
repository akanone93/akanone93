// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { setupI18n } from "@lingui/core";
import { homeMessages } from "./features/home/home.messages.ts";
import { loadCatalogue } from "./test-harness.tsx";

function messagesOf(locale: "en" | "ar") {
  const i18n = setupI18n();
  i18n.load(locale, loadCatalogue(locale));
  i18n.activate(locale);
  return homeMessages(i18n);
}

/** Argument names that hold a number of things. */
const countLike = new Set(
  (
    "n count total max min limit matched unknown devices days hours minutes seconds months years points running " +
    "warning errors warnings apps nodes pixels height width done ms"
  ).split(" "),
);

/** Counts that cannot be wrong without a plural, or whose word is not theirs. */
const exceptions: Record<string, string> = {
  "ai.acceptSome": "some of the changes but not all, so there are at least two",
  "auth.scene.loan-months": "a fixed sample figure (36) drawn beside the sign-in form",
  "channels.budgetGsm": "used of limit characters, and a screen holds more than one",
  "channels.budgetUcs": "used of limit characters, and a screen holds more than one",
  "devices.latency": "ms is a unit",
  "forms.v.length": "a range, {min} to {max} characters",
  "library.adopt.done": "{n} is a version number",
  "dialog.justification.hint": "count of max characters: the noun belongs to the limit",
  "home.pulse.trend": "pts is an abbreviation",
  "notify.retention": "the registry's default of 90 days, the same form in every language",
  "onboarding.progress-text": "done of total steps",
  "panelTabs.perfBudgetText": "count of limit nodes",
  "appCanvas.quality.nodes": "nodes of limit widgets",
  "pluginCanvas.costNodes": "nodes of limit nodes",
  "pluginCanvas.costTitle": "the registry's fixed page budgets",
  "preview.frameTooLarge": "logical pixels is a unit and the maximum is fixed",
  "shell.icon.size": "pixels is a unit and icons are never one pixel high",
};

/** The message without its plural blocks, whose branches already agree with their number. */
function withoutPlurals(message: string): string {
  let out = message;
  for (let at = out.search(/\{\w+, plural,/); at >= 0; at = out.search(/\{\w+, plural,/)) {
    let depth = 0;
    let end = at;
    do {
      depth += out[end] === "{" ? 1 : out[end] === "}" ? -1 : 0;
      end += 1;
    } while (depth > 0 && end < out.length);
    out = `${out.slice(0, at)}§${out.slice(end)}`;
  }
  return out;
}

describe("counts agree with their nouns [I18N-001]", () => {
  test("no English message puts a count before a plural noun without an ICU plural", () => {
    const po = readFileSync(new URL("./locales/en/messages.po", import.meta.url), "utf-8");
    const found: string[] = [];
    for (const [, id = "", message = ""] of po.matchAll(/msgid "([^"]+)"\nmsgstr "((?:[^"\\]|\\.)*)"/g)) {
      for (const [phrase, name = ""] of withoutPlurals(message).matchAll(
        /\{(\w+)\}(?: [a-z-]+){0,2}? [a-z-]*[a-z](?:s\b|\(s\))/g,
      )) {
        if (countLike.has(name) && exceptions[id] === undefined) {
          found.push(`${id}: ${phrase}`);
        }
      }
    }
    expect(found).toEqual([]);
  });

  test("the home headline and picture in English for one device", () => {
    const m = messagesOf("en");
    expect(m.heroCount(7, 1, "1")).toBe("7 apps on 1 device.");
    expect(m.stackDevices(1, "1")).toBe("1 device");
    expect(m.stackDevices(1000, "184K")).toBe("184K devices");
  });

  test("the home headline in Arabic for two and three devices", () => {
    const m = messagesOf("ar");
    expect(m.heroCount(7, 2, "2")).toContain("على جهازين.");
    expect(m.heroCount(7, 3, "3")).toContain("على 3 أجهزة.");
  });
});
