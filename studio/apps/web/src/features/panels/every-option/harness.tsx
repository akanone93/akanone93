// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * Mounts a property's editor as the inspector does, with a theme, translation keys and an image to choose from, keeps
 * the value it writes, and operates it by role and label.
 */

import { createRouterTransport } from "@connectrpc/connect";
import { setupI18n } from "@lingui/core";
import { I18nProvider } from "@lingui/react";
import { AssetService } from "@plux/api";
import { colorSchemeFromSeed, type PaintTheme } from "@plux/layout";
import type { PropDescriptor } from "@plux/schema";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import {
  createMemoryHistory,
  createRootRoute,
  createRoute,
  createRouter,
  RouterProvider,
} from "@tanstack/react-router";
import { act, cleanup, fireEvent, render } from "@testing-library/react";
import { type ReactElement, type ReactNode, useState } from "react";
import { AppContextProvider } from "../../../lib/use-app.tsx";
import { loadSourceCatalogue } from "../../../test-harness.tsx";
import { loadIconNames } from "../../plugin-canvas/icons.ts";
import { panelMessages } from "../panels.messages.ts";
import { BoundValueEditor, type Sources } from "../right-dock.tsx";
import { PaintThemeContext, RuntimePinContext } from "../style-editors.tsx";
import { ASSET, KEY } from "./validator.ts";

export const i18n = setupI18n();
i18n.loadAndActivate({ locale: "en", messages: loadSourceCatalogue() });
export const m = panelMessages(i18n);
await loadIconNames((url) => Bun.file(new URL(url)).text());

export const theme: PaintTheme = {
  scheme: colorSchemeFromSeed(0xff6750a4, false),
  tokens: { "color.brand": 0x336699ff },
  dimensions: { "space.md": 12, "radius.md": 8 },
  textTokens: { "type.headline": { size: 24, weight: 700 } },
};

export const sources: Sources = {
  tokens: ["color.brand"],
  curves: { "motion.soft": [0.2, 0, 0, 1] },
  keys: [{ id: KEY, key: "every.title" }],
  check: undefined,
};

const transport = createRouterTransport(({ service }) => {
  service(AssetService, {
    listAssets: () => ({
      assets: [
        {
          id: ASSET,
          name: "images/logo.png",
          mediaType: "image/png",
          variants: [{ kind: "png", density: 1, artifact: { urls: ["https://example.com/logo.png"] } }],
        },
      ],
    }),
  });
});

/** The providers every editor may need: the catalogue, the canvas's theme and an app with one image. */
function Providers({ children }: { readonly children: ReactNode }): ReactElement {
  return (
    <I18nProvider i18n={i18n}>
      <RuntimePinContext.Provider value="1.0.0">
        <PaintThemeContext.Provider value={theme}>{children}</PaintThemeContext.Provider>
      </RuntimePinContext.Provider>
    </I18nProvider>
  );
}

export interface Mounted {
  /** Every value the editor wrote, in order; `undefined` is a clear. */
  readonly log: unknown[];
  /** The value the editor now shows. */
  readonly value: () => unknown;
}

/** Renders the editor of a property of `type`, holding the value as the document would. */
export async function mount(
  type: string,
  name: string,
  initial?: unknown,
  withApp = false,
  limits?: PropDescriptor["constraints"],
  literal = false,
): Promise<Mounted> {
  cleanup();
  const log: unknown[] = [];
  let current = initial;
  function Held(): ReactElement {
    const [value, setValue] = useState(initial);
    current = value;
    return (
      <BoundValueEditor
        type={type}
        limits={limits}
        literal={literal}
        name={name}
        value={value}
        mixed={false}
        unit=""
        readOnly={false}
        sources={sources}
        m={m}
        onChange={(v) => {
          log.push(v);
          current = v;
          setValue(() => v);
        }}
        onEnd={() => undefined}
      />
    );
  }
  if (withApp) {
    const root = createRootRoute();
    const route = createRoute({
      getParentRoute: () => root,
      path: "/$app",
      component: () => <Held />,
    });
    const router = createRouter({
      routeTree: root.addChildren([route]),
      history: createMemoryHistory({ initialEntries: ["/app1"] }),
    });
    render(
      <AppContextProvider value={{ session: { transport } as never, studio: { i18n } as never }}>
        <QueryClientProvider client={new QueryClient()}>
          <Providers>
            <RouterProvider router={router as never} />
          </Providers>
        </QueryClientProvider>
      </AppContextProvider>,
    );
    await settle(20);
  } else {
    render(
      <Providers>
        <Held />
      </Providers>,
    );
  }
  return { log, value: () => current };
}

export const settle = (ms = 0) => act(() => new Promise<void>((r) => setTimeout(r, ms)));

const quoted = (s: string) => s.replace(/["\\]/g, "\\$&");

export const all = <T extends Element = HTMLElement>(selector: string): T[] =>
  [...document.body.querySelectorAll<T & Element>(selector)] as T[];

/** The one element with this accessible name; fails naming it when there is none. */
export function labelled<T extends Element = HTMLElement>(label: string, role = ""): T {
  const found = all<T>(`${role}[aria-label="${quoted(label)}"]`)[0];
  if (found === undefined) {
    throw new Error(
      `no control labelled ${label}; there are: ${all("[aria-label]")
        .map((e) => e.getAttribute("aria-label"))
        .join(", ")}`,
    );
  }
  return found;
}

/** The button or option whose name is `name`, by its label or its text. */
export function named(selector: string, name: string): HTMLElement {
  const found = all(selector).find((e) => (e.getAttribute("aria-label") ?? e.textContent?.trim()) === name);
  if (found === undefined) {
    throw new Error(
      `no ${selector} named ${name}; there are: ${all(selector)
        .map((e) => e.getAttribute("aria-label") ?? e.textContent)
        .join(", ")}`,
    );
  }
  return found;
}

/** A click as a pointer makes it, which Base UI needs for its popups. */
export function click(element: Element): void {
  fireEvent.pointerDown(element, { pointerType: "mouse" });
  fireEvent.mouseDown(element);
  fireEvent.pointerUp(element, { pointerType: "mouse" });
  fireEvent.mouseUp(element);
  fireEvent.click(element);
}

export function type(input: Element, text: string): void {
  fireEvent.change(input, { target: { value: text } });
}

export const blur = (element: Element) => fireEvent.blur(element);

export const enter = (element: Element) => fireEvent.keyDown(element, { key: "Enter" });

/** Opens the select labelled `label` and answers its options' texts. */
export async function openSelect(label: string): Promise<string[]> {
  click(labelled(label, "[role=combobox]"));
  await settle();
  return all("[role=option]").map((o) => o.textContent?.trim() ?? "");
}

/** Picks an option of the open select by its text. */
export async function pickOpen(text: string): Promise<void> {
  click(named("[role=option]", text));
  await settle();
}

export async function select(label: string, text: string): Promise<void> {
  await openSelect(label);
  await pickOpen(text);
}

/** Opens the menu of the button labelled `label` and picks the item `text` (all items when `text` is absent). */
export async function menuItems(label: string): Promise<string[]> {
  click(labelled(label));
  await settle();
  return all("[role=menuitem]").map((o) => o.textContent?.trim() ?? "");
}

export async function menu(label: string, text: string): Promise<void> {
  await menuItems(label);
  click(named("[role=menuitem]", text));
  await settle();
}
