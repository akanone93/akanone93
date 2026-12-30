// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Worker entry of the validator (S2.1): instantiates the Go validator built by
// `make studio-validator` (hashed assets by Vite) and serves the validator protocol.

import "@plux/validator/wasm_exec.js";
import type { ProjectFile, PxlOp, ValidatorEngine } from "@plux/validator";
import wasmURL from "@plux/validator/validator.wasm?url";
import { serveValidatorWorker } from "@plux/validator/worker";

declare class Go {
  importObject: WebAssembly.Imports;
  run(instance: WebAssembly.Instance): Promise<void>;
}
type PluxValidatePage = (files: readonly ProjectFile[], file: string, data: string) => string;
type PluxValidateChannels = (pages: string) => string;
type PluxPxl = (op: PxlOp, scope: string, src: string, offset: number) => string;
type PluxPxlSites = (file: string, data: string) => string;
type PluxPxlEval = (request: string) => string;
type PluxImport = (kind: string, files: readonly { file: string; data: string }[]) => string;
type PluxCollectionsPreview = (previous: string, current: string, dropped: string) => string;
type PluxCheckPlugin = (file: string, data: string, app: string) => string;

const go = new Go();
const { instance } = await WebAssembly.instantiateStreaming(fetch(wasmURL), go.importObject);
void go.run(instance); // runs for the worker's lifetime; the module registers pluxValidatePage first

const module = self as unknown as {
  pluxValidatePage: PluxValidatePage;
  pluxValidateChannels: PluxValidateChannels;
  pluxPxl: PluxPxl;
  pluxPxlSites: PluxPxlSites;
  pluxPxlEval: PluxPxlEval;
  pluxImport: PluxImport;
  pluxCollectionsPreview: PluxCollectionsPreview;
  pluxCheckPlugin: PluxCheckPlugin;
};
const validate = module.pluxValidatePage;
const engine: ValidatorEngine = {
  load: (files) => validate(files, "", ""),
  validatePage: (file, data) => validate([], file, data),
  validateChannels: (pages) => module.pluxValidateChannels(pages),
  pxl: (op, scope, src, offset) => module.pluxPxl(op, scope, src, offset),
  pxlSites: (file, data) => module.pluxPxlSites(file, data),
  pxlEval: (request) => module.pluxPxlEval(request),
  tool: (name, args) => {
    switch (name) {
      case "import":
        return module.pluxImport(args[0] ?? "", JSON.parse(args[1] ?? "[]"));
      case "plugin":
        return module.pluxCheckPlugin(args[0] ?? "", args[1] ?? "", args[2] ?? "");
      case "collections":
        return module.pluxCollectionsPreview(args[0] ?? "[]", args[1] ?? "[]", args[2] ?? "");
    }
  },
};
serveValidatorWorker(self as unknown as Parameters<typeof serveValidatorWorker>[0], engine);
