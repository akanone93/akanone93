// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { afterEach, beforeAll, describe, expect, test } from "bun:test";
import { createStudioI18n } from "@plux/i18n";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import { type ReactElement, StrictMode } from "react";
import { I18nProvider } from "../i18n-provider.tsx";
import { createSession } from "../lib/session.ts";
import { AppContextProvider } from "../lib/use-app.tsx";
import { loadSourceCatalogue } from "../test-harness.tsx";
import { showEverything } from "../test-visible.ts";
import { StoredImage } from "./stored-image.tsx";

beforeAll(showEverything);
afterEach(cleanup);

const at = (name: string): string => `/api/v1/objects/assets/ab/${name}`;

/** A page whose session reads `files` from memory, with the reads made and the `blob:` URLs revoked. */
function page(files: Readonly<Record<string, string>>) {
  const reads: string[] = [];
  const session = createSession("/api", undefined, async (url) => {
    reads.push(url);
    const body = files[url];
    return body === undefined
      ? new Response("404 page not found", { status: 404 })
      : new Response(body, { headers: { "Content-Type": "image/svg+xml" } });
  });
  const studio = createStudioI18n({ load: async () => loadSourceCatalogue(), pseudo: false });
  const around = (content: ReactElement): ReactElement => (
    <I18nProvider studio={studio}>
      <AppContextProvider value={{ session, studio }}>{content}</AppContextProvider>
    </I18nProvider>
  );
  return { reads, around };
}

/** Records the `blob:` URLs revoked while `run` runs. */
async function revoked(run: (gone: readonly string[]) => Promise<void>): Promise<void> {
  const real = URL.revokeObjectURL;
  const gone: string[] = [];
  URL.revokeObjectURL = (url) => {
    gone.push(url);
    real.call(URL, url);
  };
  try {
    await run(gone);
  } finally {
    URL.revokeObjectURL = real;
  }
}

const srcOf = async (name: string): Promise<string> =>
  (await screen.findByAltText<HTMLImageElement>(name)).getAttribute("src") ?? "";

describe("a picture of the object store [DEP-041] [AST-001]", () => {
  test("two pictures of one file share a request and a blob: URL, revoked when the last one goes", async () => {
    await revoked(async (gone) => {
      const { reads, around } = page({ [at("star")]: "<svg/>" });
      const one = <StoredImage key="1" url={at("star")} alt="one" />;
      const two = <StoredImage key="2" url={at("star")} alt="two" />;
      const view = render(around(<>{[one, two]}</>));
      const src = await srcOf("one");
      expect(src).toStartWith("blob:");
      expect(await srcOf("two")).toBe(src);
      expect(reads).toEqual([at("star")]);
      view.rerender(around(<>{[two]}</>));
      expect(await srcOf("two")).toBe(src);
      expect(gone).toEqual([]);
      view.unmount();
      expect(gone).toEqual([src]);
    });
  });

  test("a picture whose file changes shows the new one and lets the old one go", async () => {
    await revoked(async (gone) => {
      const { around } = page({ [at("old")]: "<svg/>", [at("new")]: "<svg id='n'/>" });
      const view = render(around(<StoredImage url={at("old")} alt="icon" />));
      const old = await srcOf("icon");
      view.rerender(around(<StoredImage url={at("new")} alt="icon" />));
      await waitFor(() => expect(screen.getByAltText("icon").getAttribute("src")).not.toBe(old));
      expect(gone).toEqual([old]);
    });
  });

  test("under StrictMode, which mounts twice, it is still one request and a live URL", async () => {
    await revoked(async (gone) => {
      const { reads, around } = page({ [at("star")]: "<svg/>" });
      render(<StrictMode>{around(<StoredImage url={at("star")} alt="icon" />)}</StrictMode>);
      expect(gone).not.toContain(await srcOf("icon"));
      expect(reads).toHaveLength(1);
    });
  });

  test("the placeholder stands in until it is read, and says so when it cannot be", async () => {
    const { around } = page({});
    render(around(<StoredImage url={at("gone")} alt="icon" placeholder={<i>shape</i>} />));
    expect(await screen.findByText("shape")).toBeTruthy();
    const failed = await screen.findByRole("img", { name: "This could not be loaded" });
    expect(failed.tagName).toBe("SPAN");
    expect(failed.textContent).toBe("shape");
    expect(document.querySelector("img") === null).toBe(true);
  });

  test("an address outside the object store is shown as it is, and nothing is read for it", async () => {
    const { reads, around } = page({});
    render(around(<StoredImage url="/assets/logo.png" alt="logo" />));
    expect(await srcOf("logo")).toBe("/assets/logo.png");
    expect(reads).toEqual([]);
  });
});
