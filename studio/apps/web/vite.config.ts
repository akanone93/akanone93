// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { readFileSync } from "node:fs";
import { lingui } from "@lingui/vite-plugin";
import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { defineConfig, type Plugin } from "vite";

const pkg = JSON.parse(readFileSync(new URL("./package.json", import.meta.url), "utf-8")) as { version: string };

const sonnerPinned = "2.0.8";
const insertCssHead = "function __insertCSS(code) {";

/**
 * sonner injects its stylesheet through a nonce-less <style> element, which the strict CSP blocks
 * (rule book §11.2). Its CSS ships through app.css instead (`sonner/dist/styles.css`), and this
 * transform turns the runtime injection into a no-op. Pinned to one sonner version: any other
 * version, or a changed code shape, fails the build so an upgrade cannot silently regress.
 */
function sonnerNoStyleInjection(): Plugin {
  return {
    name: "plux:sonner-no-style-injection",
    enforce: "pre",
    transform(code, id) {
      if (!/[\\/]sonner[\\/]dist[\\/]index\.mjs$/.test(id)) {
        return null;
      }
      const version = (
        JSON.parse(readFileSync(id.replace(/dist[\\/]index\.mjs$/, "package.json"), "utf-8")) as { version: string }
      ).version;
      if (version !== sonnerPinned || code.split(insertCssHead).length !== 2) {
        throw new Error(
          `sonner ${version}: expected exactly one "${insertCssHead}" in sonner ${sonnerPinned}; review the CSP transform in vite.config.ts and the sonner styles import in app.css`,
        );
      }
      return { code: code.replace(insertCssHead, `${insertCssHead}\n  return;`), map: null };
    },
  };
}

const zodPinned = "4.6.7";
const zodConfigInit = "(_a = globalThis).__zod_globalConfig ?? (_a.__zod_globalConfig = {});";

/**
 * Zod probes `new Function` when it builds its first object schema unless `jitless` is set, and the strict CSP's
 * Trusted Types refuse that (rule book §11.2). `z.config` in main.tsx runs too late in a build: the bundler evaluates
 * every chunk main imports, schemas included, before main's own body. This transform makes Zod's configuration start
 * with `jitless: true`. Pinned to one Zod version: another version, or a changed code shape, fails the build.
 */
function zodJitlessFromStart(): Plugin {
  return {
    name: "plux:zod-jitless-from-start",
    enforce: "pre",
    transform(code, id) {
      if (!/[\\/]zod[\\/]v4[\\/]core[\\/]core\.js$/.test(id)) {
        return null;
      }
      const version = (
        JSON.parse(readFileSync(id.replace(/v4[\\/]core[\\/]core\.js$/, "package.json"), "utf-8")) as {
          version: string;
        }
      ).version;
      if (version !== zodPinned || code.split(zodConfigInit).length !== 2) {
        throw new Error(
          `zod ${version}: expected exactly one "${zodConfigInit}" in zod ${zodPinned}; review the CSP transform in vite.config.ts`,
        );
      }
      return {
        code: code.replace(zodConfigInit, zodConfigInit.replace("= {})", "= { jitless: true })")),
        map: null,
      };
    },
  };
}

const monacoPinned = "0.57.0";
const monacoStyle = "const style = document.createElement('style');";
const monacoStyleFiles =
  /[\\/]monaco-editor[\\/]esm[\\/]vs[\\/]base[\\/]browser[\\/](domStylesheets|ui[\\/]contextview[\\/]contextview)\.js$/;

/**
 * Monaco creates its runtime <style> elements without a nonce, which the strict CSP blocks for
 * elements (style attributes are allowed, ADR-0014 Revision 2026-10-26). This transform gives each
 * one the nonce of the page's scripts, as CodeMirror's fields do. Pinned to one Monaco version:
 * another version, or a changed code shape, fails the build.
 */
function monacoStyleNonce(): Plugin {
  return {
    name: "plux:monaco-style-nonce",
    enforce: "pre",
    transform(code, id) {
      if (!monacoStyleFiles.test(id)) {
        return null;
      }
      const version = (
        JSON.parse(readFileSync(id.replace(/esm[\\/]vs[\\/].*$/, "package.json"), "utf-8")) as { version: string }
      ).version;
      if (version !== monacoPinned || code.split(monacoStyle).length !== 2) {
        throw new Error(
          `monaco-editor ${version}: expected exactly one "${monacoStyle}" in ${id} of monaco-editor ${monacoPinned}; review the CSP transform in vite.config.ts`,
        );
      }
      return {
        code: code.replace(
          monacoStyle,
          `${monacoStyle} style.nonce = document.querySelector('script[nonce]')?.nonce ?? '';`,
        ),
        map: null,
      };
    },
  };
}

export default defineConfig({
  plugins: [sonnerNoStyleInjection(), monacoStyleNonce(), zodJitlessFromStart(), lingui(), react(), tailwindcss()],
  build: {
    target: "es2023",
    sourcemap: true,
    manifest: true,
    outDir: "dist",
    emptyOutDir: true,
  },
  worker: { format: "es" },
  define: { __STUDIO_VERSION__: JSON.stringify(pkg.version) },
  server: {
    host: "127.0.0.1",
    // In development the BFF runs beside Vite (`make studio-dev`): its routes are forwarded to it, so
    // the dev app goes through the same session, CSRF and proxy rules as production (STU-002). The
    // Host header is kept, so the BFF's same-origin checks see Vite's origin.
    proxy: Object.fromEntries(
      ["/api", "/auth", "/version", "/telemetry", "/csp-report"].map((path) => [
        path,
        { target: process.env["PLUX_STUDIO_DEV_BFF"] ?? "http://127.0.0.1:8081", changeOrigin: false },
      ]),
    ),
  },
});
