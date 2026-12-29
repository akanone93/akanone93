// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * The real validator (the compiler built to WebAssembly) over a small app, and pages of many widgets: the error of a
 * widget is one its node has that the same node without the value under test does not.
 */

import "../../../../../../packages/validator/build/wasm_exec.js";
import type { Problem, ProjectFile } from "@plux/validator";

declare class Go {
  importObject: WebAssembly.Imports;
  run(instance: WebAssembly.Instance): Promise<void>;
}

type Obj = Record<string, unknown>;

export const PAGE = "plugins/every/pages/all.page.json";
const uuid = (n: number) => `01e0c450-6c00-7000-8000-${n.toString(16).padStart(12, "0")}`;
export const ASSET = uuid(20);
export const KEY = uuid(21);

/** The theme's tokens the editors may offer: one of each kind a property can bind to. */
export const themeDocument = {
  id: uuid(2),
  kind: "theme",
  key: "theme",
  name: "Theme",
  tokens: {
    color: { $type: "color", brand: { $value: "#336699" } },
    space: { $type: "dimension", md: { $value: { value: 12, unit: "px" } } },
    radius: { $type: "dimension", md: { $value: { value: 8, unit: "px" } } },
    motion: { $type: "cubicBezier", soft: { $value: [0.2, 0, 0, 1] } },
    type: { $type: "typography", headline: { $value: { fontSize: "24px", fontWeight: 700 } } },
  },
};

/** A one-pixel PNG, the file of the app's image asset. */
const PIXEL = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

const icon = { monogram: { background: "#5B3DF5", text: "E" } };

const files = (): ProjectFile[] => {
  const json = (path: string, value: unknown) => ({ path, data: JSON.stringify(value) });
  return [
    json("app.json", {
      id: uuid(1),
      kind: "app",
      key: "every",
      name: "Every",
      defaultLocale: "en",
      supportedLocales: ["en"],
      entryRoute: "all",
      plugins: ["every"],
      schemaVersion: "1.0.0",
      securityProfile: "standard",
      minRuntimeVersion: "1.0.0",
      theme: themeDocument.id,
      icon,
      environments: [{ key: "production", name: "Production" }],
      sync: { activation: "atSafePoint", startup: { mode: "useCacheThenSync" } },
    }),
    json("theme.json", { ...themeDocument, schemaVersion: "1.0.0" }),
    json("translations/keys.json", {
      id: uuid(3),
      kind: "translationKeys",
      schemaVersion: "1.0.0",
      keys: [{ id: KEY, key: "every.title" }],
    }),
    json("translations/en.json", {
      id: uuid(4),
      kind: "translations",
      schemaVersion: "1.0.0",
      locale: "en",
      messages: { [KEY]: "Title" },
    }),
    json("assets/index.json", {
      id: uuid(5),
      kind: "assetIndex",
      schemaVersion: "1.0.0",
      assets: [{ id: ASSET, key: "logo", file: "images/logo.png", mediaType: "image/png" }],
    }),
    { path: "assets/images/logo.png", encoding: "base64" as const, data: PIXEL },
    json("plugins/every/plugin.json", {
      id: uuid(6),
      kind: "plugin",
      key: "every",
      name: "Every",
      schemaVersion: "1.0.0",
      capabilities: { deviceApis: ["camera", "files", "location"] },
      entryPage: uuid(7),
      pages: [uuid(7)],
      team: "every",
      icon,
    }),
  ];
};

export const page = (children: readonly unknown[]) => ({
  id: uuid(7),
  key: "all",
  route: "all",
  kind: "page",
  schemaVersion: "1.0.0",
  pageKind: "screen",
  title: "All",
  root: { id: uuid(8), type: "Column", children },
});

export interface Engine {
  readonly load: () => Problem[];
  readonly validate: (data: unknown) => Problem[];
}

let engine: Promise<Engine> | undefined;

/** The one WebAssembly instance of this process. */
export function validator(): Promise<Engine> {
  engine ??= (async () => {
    const go = new Go();
    const bytes = await Bun.file(
      new URL("../../../../../../packages/validator/build/validator.wasm", import.meta.url),
    ).arrayBuffer();
    const { instance } = await WebAssembly.instantiate(bytes, go.importObject);
    void go.run(instance);
    const call = (globalThis as unknown as { pluxValidatePage: (f: unknown, file: string, data: string) => string })
      .pluxValidatePage;
    const parse = (raw: string): Problem[] => {
      const out = JSON.parse(raw) as Problem[] | { error: string };
      if (!Array.isArray(out)) {
        throw new Error(out.error);
      }
      return out;
    };
    const loaded = parse(call([...files(), { path: PAGE, data: JSON.stringify(page([])) }], "", ""));
    return { load: () => loaded, validate: (data) => parse(call([], PAGE, JSON.stringify(data))) };
  })();
  return engine;
}

/** Errors of the page as a whole that are its size, not a widget's fault. */
const PAGE_BUDGET = new Set(["PLX-1311", "PLX-1312", "PLX-1313"]);

/** The most widgets put on one page, so the page stays well within the registry's limits. */
const PER_PAGE = 100;

/** The errors of each child of a page, with the child's own pointer taken off the path. */
export async function errorsByChild(children: readonly unknown[]): Promise<string[][]> {
  const v = await validator();
  const out: string[][] = children.map(() => []);
  for (let from = 0; from < children.length; from += PER_PAGE) {
    for (const p of v.validate(page(children.slice(from, from + PER_PAGE)))) {
      if (p.severity !== "error" || (p.path === "/root" && PAGE_BUDGET.has(p.code))) {
        continue;
      }
      const at = /^\/root\/children\/(\d+)(.*)$/.exec(p.path);
      if (at === null) {
        throw new Error(`an error outside the widgets: ${p.code} ${p.file} ${p.path} ${p.message}`);
      }
      out[from + Number(at[1])]?.push(`${p.code} ${at[2]} ${p.message}`);
    }
  }
  return out;
}

export type { Obj };
