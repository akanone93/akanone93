// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/** Registers happy-dom globally so component tests run under `bun test` (studio-development §12). */

import { afterEach } from "bun:test";
import { GlobalRegistrator } from "@happy-dom/global-registrator";

// Keep Bun's own network and binary globals: the BFF tests serve files through them.
const native = {
  AbortController: globalThis.AbortController,
  AbortSignal: globalThis.AbortSignal,
  Blob: globalThis.Blob,
  File: globalThis.File,
  FormData: globalThis.FormData,
  Headers: globalThis.Headers,
  Request: globalThis.Request,
  Response: globalThis.Response,
  fetch: globalThis.fetch,
};

GlobalRegistrator.register();
Object.assign(globalThis, native);

// Vite's `?worker&url` imports name a built worker's address; under `bun test` they resolve to a
// fixed address of the same shape, so modules that start workers load (the tests stub the worker).
Bun.plugin({
  name: "vite-worker-url",
  setup(build) {
    build.onResolve({ filter: /\?worker&url$/ }, () => ({
      path: new URL("./test-worker-url.ts", import.meta.url).pathname,
    }));
  },
});

// Testing Library waits one second for what a test looks for; a first render on a busy machine takes longer, and the
// test failed though nothing was wrong. It reads the document when it loads, so it loads after happy-dom.
const { configure } = await import("@testing-library/react");
configure({ asyncUtilTimeout: 5000 });

// All test files share one process. A test that puts its own object URLs in the place of the browser's must not change
// what the next file sees.
const { createObjectURL, revokeObjectURL } = URL;
afterEach(() => {
  Object.assign(URL, { createObjectURL, revokeObjectURL });
});
