// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import "../../../../../packages/validator/build/wasm_exec.js";
import { describe, expect, test } from "bun:test";
import { widgets } from "@plux/schema";
import { applyPatches, enablePatches, produceWithPatches } from "immer";
import { at, channelFixes, labelBudget, screenLength, smsSegments, USSD } from "./model.ts";

enablePatches();

declare class Go {
  importObject: WebAssembly.Imports;
  run(instance: WebAssembly.Instance): Promise<void>;
}

interface Found {
  readonly code: string;
  readonly file: string;
  readonly path: string;
  readonly message: string;
}

const go = new Go();
const wasm = await Bun.file(
  new URL("../../../../../packages/validator/build/validator.wasm", import.meta.url),
).arrayBuffer();
void go.run((await WebAssembly.instantiate(wasm, go.importObject)).instance);
const validate = (docs: Record<string, unknown>): readonly Found[] => {
  const all = [
    ...Object.entries(docs).map(([path, d]) => ({ path, data: JSON.stringify(d) })),
    ...binary.map((f) => ({ path: f.path, data: Buffer.from(f.bytes).toString("base64"), encoding: "base64" })),
  ];
  const run = (globalThis as unknown as { pluxValidatePage: (f: unknown, file: string, data: string) => string })
    .pluxValidatePage;
  return JSON.parse(run(all, "", "")) as Found[];
};

const STARTER = new URL("../../../../../../schema/testdata/documents/starter/", import.meta.url);
const files = await Promise.all(
  [...new Bun.Glob("**/*").scanSync({ cwd: STARTER.pathname })].sort().map(async (path) => {
    const bytes = await Bun.file(new URL(path, STARTER)).arrayBuffer();
    return { path, bytes };
  }),
);
const starter: Record<string, unknown> = {};
for (const f of files) {
  if (f.path.endsWith(".json")) {
    starter[f.path] = JSON.parse(new TextDecoder().decode(f.bytes));
  }
}
const binary = files.filter((f) => !f.path.endsWith(".json"));

const blockedType = widgets.find((w) => w.channels[USSD]?.class === "blocked" && w.props.every((p) => !p.required));
const PLUGIN = "plugins/welcome/plugin.json";
const entry = (starter[PLUGIN] as { entryPage: string }).entryPage;
const PAGE = Object.keys(starter).find((p) => (starter[p] as { id?: string }).id === entry) ?? "";
const id = (n: number) => `01920000-0000-7000-8000-${String(n).padStart(12, "0")}`;

/** The starter app on USSD, with one blocked widget in the first page. */
function project(): Record<string, unknown> {
  const docs = structuredClone(starter);
  Object.assign(docs[PLUGIN] as object, { channels: { ussd: { enabled: true } } });
  Object.assign(docs["app.json"] as object, { channels: { ussd: {} } });
  const root = (docs[PAGE] as { root: Record<string, unknown> }).root;
  docs[PAGE] = {
    ...(docs[PAGE] as object),
    root: { id: id(1), type: "Column", children: [root, { id: id(2), type: blockedType?.type }] },
  };
  return docs;
}

const blocked = (p: Record<string, unknown>) => validate(p).filter((f) => f.code === "PLX-2400");
const words = { id: id(9), text: "Available in the app" };

describe("the fixes of a blocked element", () => {
  const before = project();
  const found = blocked(before).find((f) => f.file === PAGE);

  test("the validator reports the element with its flow [STU-136]", () => {
    expect(found?.file).toBe(PAGE);
    expect(found?.path).toBe("/root/children/1");
    expect(found?.message).toContain("Reached by");
  });

  test.each(["hide", "alternative"] as const)("%s turns the finding away, and undo restores [STU-136]", (kind) => {
    const fix = channelFixes(found ?? { code: "", path: "" }, before[PAGE], words).find((f) => f.kind === kind);
    expect(fix).toBeDefined();
    const [after, , undo] = produceWithPatches(before[PAGE] as object, (d) => fix?.recipe(d));
    expect(blocked({ ...before, [PAGE]: after }).filter((f) => f.file === PAGE)).toEqual([]);
    expect(validate({ ...before, [PAGE]: after }).filter((f) => f.code === "PLX-2401")).toEqual([]);
    expect(applyPatches(after, undo)).toEqual(before[PAGE] as object);
  });

  test.each(["hide", "alternative"] as const)("%s turns a blocked action away [STU-136]", (kind) => {
    const step = blocked(before).find((f) => f.path.endsWith("/steps/0/action"));
    const file = step?.file ?? "";
    const fix = channelFixes(step ?? { code: "", path: "" }, before[file], words).find((f) => f.kind === kind);
    const [after] = produceWithPatches(before[file] as object, (d) => fix?.recipe(d));
    expect(blocked({ ...before, [file]: after }).map((f) => f.path)).not.toContain(step?.path);
  });

  test("a page's root is not offered to hide [STU-136]", () => {
    const fixes = channelFixes({ code: "PLX-2400", path: "/root" }, before[PAGE], words);
    expect(fixes.map((f) => f.kind)).toEqual(["alternative"]);
  });

  test("a step with branches is only offered to hide [STU-136]", () => {
    const doc = { steps: [{ id: "a", action: "scanCode", branches: { x: "b" } }] };
    expect(channelFixes({ code: "PLX-2400", path: "/steps/0/action" }, doc, words).map((f) => f.kind)).toEqual([
      "hide",
    ]);
    expect(at(doc, "/steps/0/id")).toBe("a");
  });
});

describe("text budgets", () => {
  test("GSM-7 counts an extension character twice and other scripts in UCS-2 [STU-137]", () => {
    expect(screenLength("a€")).toEqual({ length: 3, unicode: false });
    expect(screenLength("مرحبا")).toEqual({ length: 5, unicode: true });
    expect(labelBudget("abc").limit).toBeGreaterThan(labelBudget("مرحبا").limit);
  });

  test("SMS segments follow the encoding [STU-148]", () => {
    expect(smsSegments("a".repeat(160)).segments).toBe(1);
    expect(smsSegments("a".repeat(161)).segments).toBe(2);
    expect(smsSegments("ø".repeat(100) + "م").segments).toBe(2);
  });
});
