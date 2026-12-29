// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { afterEach, beforeAll, describe, expect, test } from "bun:test";
import { create } from "@bufbuild/protobuf";
import { Code, ConnectError, createClient, createRouterTransport } from "@connectrpc/connect";
import { AssetSchema, AssetService } from "@plux/api";
import { createStudioI18n } from "@plux/i18n";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import type { ReactElement } from "react";
import { I18nProvider } from "../../i18n-provider.tsx";
import { createSession } from "../../lib/session.ts";
import { AppContextProvider } from "../../lib/use-app.tsx";
import { loadSourceCatalogue } from "../../test-harness.tsx";
import { showEverything } from "../../test-visible.ts";
import type { DeliveryControl } from "./asset-delivery.ts";
import { AssetsTab, assetKind } from "./assets-tab.tsx";
import { assetNameOf } from "./upload-asset.ts";

beforeAll(showEverything);
afterEach(cleanup);

interface Server {
  assets: {
    id: string;
    name: string;
    mediaType?: string;
    variants?: { kind: string; artifact: { urls: string[] } }[];
  }[];
  held: Uint8Array;
  declared: Uint8Array;
  failNextChunk: boolean;
  calls: string[];
  deleted: string[];
}

function stub(server: Server) {
  const transport = createRouterTransport(({ service }) => {
    service(AssetService, {
      listAssets: () => ({
        assets: server.assets.map((a) => create(AssetSchema, { mediaType: "image/png", size: 2048n, ...a })),
      }),
      deleteAsset: (req) => {
        server.deleted.push(req.id);
        server.assets = server.assets.filter((a) => a.id !== req.id);
        return {};
      },
      beginAssetUpload: (req) => {
        server.calls.push("begin");
        server.declared = req.sha256;
        return { uploadId: "u1", chunkSize: 4n };
      },
      getAssetUpload: () => {
        server.calls.push("get");
        return { size: 10n, received: BigInt(server.held.length) };
      },
      uploadAssetChunk: (req) => {
        server.calls.push(`chunk@${req.offset}`);
        if (server.failNextChunk && req.offset > 0n) {
          server.failNextChunk = false;
          throw new ConnectError("down", Code.Unavailable);
        }
        if (BigInt(server.held.length) !== req.offset) {
          throw new ConnectError("order", Code.OutOfRange);
        }
        server.held = new Uint8Array([...server.held, ...req.chunk]);
        return { received: BigInt(server.held.length) };
      },
      finishAssetUpload: () => {
        server.calls.push("finish");
        server.assets.push({ id: "new", name: "images/logo.png" });
        return { asset: create(AssetSchema, { id: "new", name: "images/logo.png" }) };
      },
    });
  });
  return createClient(AssetService, transport);
}

/** The stored files the tab may read, by path below `/v1/objects/`; any other is a 404. */
const files: Readonly<Record<string, string>> = { "assets/svg": "<svg/>" };

/** Renders the tab in a signed-in page; its session reads the stored files with the session's headers only. */
function renderIn(tab: ReactElement) {
  const studio = createStudioI18n({ load: async () => loadSourceCatalogue(), pseudo: false });
  const session = createSession("/api", undefined, async (url, init) => {
    const body = files[url.replace("/api/v1/objects/", "")];
    const known = new Headers(init.headers).get("X-CSRF-Token") === "csrf-1";
    return known && body !== undefined
      ? new Response(body, { headers: { "Content-Type": "image/svg+xml" } })
      : new Response("404 page not found", { status: 404 });
  });
  session.setCsrfToken("csrf-1");
  return render(
    <QueryClientProvider client={new QueryClient()}>
      <AppContextProvider value={{ session, studio }}>
        <I18nProvider studio={studio}>{tab}</I18nProvider>
      </AppContextProvider>
    </QueryClientProvider>,
  );
}

const renderTab = (server: Server) => renderIn(<AssetsTab client={stub(server)} appId="app1" session="tab-1" />);

const fresh = (): Server => ({
  assets: [{ id: "a1", name: "images/old.png" }],
  held: new Uint8Array(),
  declared: new Uint8Array(),
  failNextChunk: false,
  calls: [],
  deleted: [],
});

describe("S2.6 the Assets tab [SRV-060]", () => {
  test("lists the app's assets", async () => {
    renderTab(fresh());
    expect(await screen.findByText("images/old.png")).toBeDefined();
  });

  test("uploads in chunks with the file's SHA-256, then lists the new asset", async () => {
    const server = fresh();
    renderTab(server);
    await screen.findByText("images/old.png");
    const file = new File([new Uint8Array([1, 2, 3, 4, 5, 6, 7, 8, 9, 10])], "Logo.png", { type: "image/png" });
    fireEvent.change(screen.getByLabelText("Upload file"), { target: { files: [file] } });
    await waitFor(() => expect(server.calls).toContain("finish"));
    expect(server.calls).toEqual(["begin", "chunk@0", "chunk@4", "chunk@8", "finish"]);
    const digest = new Uint8Array(await crypto.subtle.digest("SHA-256", await file.arrayBuffer()));
    expect(Array.from(server.declared)).toEqual(Array.from(digest));
    expect(await screen.findByText("images/logo.png")).toBeDefined();
  });

  test("an upload is named in the folder of its kind, in lower case with safe characters only", () => {
    expect(assetNameOf({ name: "Brand Sans.TTF" })).toBe("fonts/brand-sans.ttf");
    expect(assetNameOf({ name: "Display.otf" })).toBe("fonts/display.otf");
    expect(assetNameOf({ name: "success.lottie" })).toBe("motion/success.lottie");
    expect(assetNameOf({ name: "welcome.json" })).toBe("motion/welcome.json");
    expect(assetNameOf({ name: "goal-meter.riv" })).toBe("motion/goal-meter.riv");
    expect(assetNameOf({ name: "Hero Image.PNG" })).toBe("images/hero-image.png");
    expect(assetNameOf({ name: "Intro.MP4" })).toBe("media/intro.mp4");
    expect(assetNameOf({ name: "steps.mp3" })).toBe("media/steps.mp3");
    expect(assetNameOf({ name: "voice.m4a" })).toBe("media/voice.m4a");
    expect(assetNameOf({ name: "../../etc/passwd" })).toBe("images/..-..-etc-passwd");
  });

  test("a failed chunk offers Resume, which continues at the server's offset", async () => {
    const server = fresh();
    server.failNextChunk = true;
    renderTab(server);
    await screen.findByText("images/old.png");
    const file = new File([new Uint8Array([1, 2, 3, 4, 5, 6, 7, 8, 9, 10])], "logo.png");
    fireEvent.change(screen.getByLabelText("Upload file"), { target: { files: [file] } });
    fireEvent.click(await screen.findByRole("button", { name: "Resume" }));
    await waitFor(() => expect(server.calls).toContain("finish"));
    expect(server.calls).toEqual(["begin", "chunk@0", "chunk@4", "get", "chunk@4", "chunk@8", "finish"]);
    expect(Array.from(server.held)).toEqual([1, 2, 3, 4, 5, 6, 7, 8, 9, 10]);
  });

  test("an SVG is a picture: its stored file is its thumbnail, and it is dragged onto a screen as an image", async () => {
    const server = fresh();
    server.assets = [
      {
        id: "s1",
        name: "icons/star.svg",
        mediaType: "image/svg+xml",
        variants: [
          { kind: "vector", artifact: { urls: ["https://plux.example/v1/objects/assets/vec"] } },
          { kind: "original", artifact: { urls: ["https://plux.example/v1/objects/assets/svg"] } },
        ],
      },
      { id: "f1", name: "fonts/inter.ttf", mediaType: "font/ttf" },
      {
        id: "g1",
        name: "icons/gone.svg",
        mediaType: "image/svg+xml",
        variants: [{ kind: "original", artifact: { urls: ["https://plux.example/v1/objects/assets/gone"] } }],
      },
    ];
    renderTab(server);
    const star = (await screen.findByText("icons/star.svg")).closest("li") as HTMLElement;
    expect(star.getAttribute("draggable")).toBe("true");
    // Shown from the bytes the session reads (DEP-041), here and in the asset's details.
    await waitFor(() => expect(star.querySelector("img")?.getAttribute("src")).toStartWith("blob:"));
    fireEvent.click(screen.getByRole("button", { name: "Show the details of icons/star.svg" }));
    const details = screen.getByRole("region", { name: "Details of icons/star.svg" });
    await waitFor(() => expect(details.querySelector("img")?.getAttribute("src")).toStartWith("blob:"));
    const gone = screen.getByText("icons/gone.svg").closest("li") as HTMLElement;
    await waitFor(() => expect(within(gone).getByTitle("This could not be loaded")).toBeTruthy());
    expect(gone.querySelector("img") === null).toBe(true);
    const font = screen.getByText("fonts/inter.ttf").closest("li") as HTMLElement;
    expect(font.getAttribute("draggable")).toBe("false");
  });

  test("delete asks for confirmation first", async () => {
    const server = fresh();
    renderTab(server);
    fireEvent.click(await screen.findByRole("button", { name: "Delete images/old.png" }));
    expect(server.deleted).toEqual([]);
    fireEvent.click(await screen.findByRole("button", { name: "Delete" }));
    await waitFor(() => expect(server.deleted).toEqual(["a1"]));
    expect(await screen.findByText("No assets yet.")).toBeDefined();
  });
});

describe("PC-36 an asset's uses, details, replacement and limits [AST-001] [AST-003]", () => {
  const uses = new Map([
    [
      "a1",
      [
        { node: "n1", page: "p1" },
        { node: "n2", page: "p1" },
      ],
    ],
  ]);
  function renderWithUses(server: Server) {
    const selected: (readonly string[])[] = [];
    const replaced: [string, string][] = [];
    renderIn(
      <AssetsTab
        client={stub(server)}
        appId="app1"
        session="tab-1"
        uses={uses}
        onSelectUses={(ids) => selected.push(ids)}
        onReplaceUses={(from, to) => void replaced.push([from, to])}
      />,
    );
    return { selected, replaced };
  }

  test("each asset shows how many widgets use it, and the plugin's asset bytes against its limit", async () => {
    renderWithUses(fresh());
    expect(await screen.findByRole("meter", { name: "Assets this plugin uses" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Show the details of images/old.png" }).textContent).toContain("2");
  });

  test("a file above asset.fileSize is refused before any byte is sent", async () => {
    const server = fresh();
    renderWithUses(server);
    await screen.findByRole("button", { name: "Show the details of images/old.png" });
    const big = new File([new Uint8Array(10 * 1024 * 1024 + 1)], "huge.png", { type: "image/png" });
    fireEvent.change(screen.getByLabelText("Upload file"), { target: { files: [big] } });
    expect((await screen.findByRole("alert")).textContent).toContain("asset.fileSize");
    expect(server.calls).toEqual([]);
  });

  test("the details select the asset's uses, and Replace uploads a file and moves the uses to it", async () => {
    const server = fresh();
    const { selected, replaced } = renderWithUses(server);
    fireEvent.click(await screen.findByRole("button", { name: "Show the details of images/old.png" }));
    expect(screen.getByRole("region", { name: "Details of images/old.png" })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Select its uses" }));
    expect(selected).toEqual([["n1", "n2"]]);
    const file = new File([new Uint8Array([1, 2, 3, 4, 5, 6])], "logo.png", { type: "image/png" });
    fireEvent.change(screen.getByLabelText("Replace…", { selector: "input" }), { target: { files: [file] } });
    await waitFor(() => expect(replaced).toEqual([["a1", "new"]]));
    expect(await screen.findByText("Its uses now show images/logo.png.")).toBeTruthy();
    expect(server.calls).toContain("finish");
  });

  test("a replacement whose uses could not be moved says so with the reason (E-A-f7-01)", async () => {
    renderIn(
      <AssetsTab
        client={stub(fresh())}
        appId="app1"
        session="tab-1"
        uses={new Map([["a1", [{ byKey: true as const }]]])}
        onReplaceUses={() => Promise.reject(new ConnectError("PLX-8040 the app is locked", Code.FailedPrecondition))}
      />,
    );
    fireEvent.click(await screen.findByRole("button", { name: "Show the details of images/old.png" }));
    expect(screen.getByText(/gives that file its key/)).toBeTruthy();
    const file = new File([new Uint8Array([1, 2, 3, 4, 5, 6])], "logo.png", { type: "image/png" });
    fireEvent.change(screen.getByLabelText("Replace…", { selector: "input" }), { target: { files: [file] } });
    expect((await screen.findByText(/did not take the key of the old file/)).textContent).toContain("PLX-8040");
  });

  test("deleting a used asset says its widgets lose their image", async () => {
    renderWithUses(fresh());
    fireEvent.click(await screen.findByRole("button", { name: "Delete images/old.png" }));
    expect((await screen.findByRole("alertdialog")).textContent).toContain(
      "Deleting it leaves them without their file",
    );
  });
});

describe("AST-005 video, audio and the delivery of an asset", () => {
  function renderWithDelivery(server: Server, delivery: DeliveryControl) {
    renderIn(<AssetsTab client={stub(server)} appId="app1" session="tab-1" delivery={delivery} />);
  }
  const media = (): Server => ({
    ...fresh(),
    assets: [
      { id: "a1", name: "images/old.png" },
      { id: "v1", name: "media/intro.mp4", mediaType: "video/mp4" },
      { id: "s1", name: "media/steps.mp3", mediaType: "audio/mpeg" },
      { id: "f1", name: "fonts/brand.ttf", mediaType: "font/ttf" },
    ],
  });

  test("video and audio are kinds of their own [AST-005]", () => {
    expect(assetKind({ mediaType: "video/mp4", name: "media/intro.mp4" })).toBe("video");
    expect(assetKind({ mediaType: "audio/mp4", name: "media/voice.m4a" })).toBe("audio");
    expect(assetKind({ mediaType: "audio/mpeg", name: "media/steps.mp3" })).toBe("audio");
    expect(assetKind({ mediaType: "application/riv", name: "motion/meter.riv" })).toBe("animation");
  });

  test(
    "an image's delivery is chosen in its details and written through the control; video and audio are always " +
      "on demand; a font has no choice [AST-005]",
    async () => {
      const written: [string, string][] = [];
      const chosen = new Map<string, "bundled" | "onDemand">();
      renderWithDelivery(media(), {
        of: (id, mediaType) =>
          mediaType.startsWith("video/") || mediaType.startsWith("audio/") ? "onDemand" : (chosen.get(id) ?? "bundled"),
        set: async (id, d) => {
          written.push([id, d]);
          chosen.set(id, d);
        },
      });
      fireEvent.click(await screen.findByRole("button", { name: "Show the details of media/intro.mp4" }));
      expect(screen.getByRole("region", { name: "Details of media/intro.mp4" }).textContent).toContain(
        "video and audio are downloaded the first time a widget shows them",
      );
      expect(screen.queryByRole("combobox", { name: "Delivery" }) === null).toBe(true);

      fireEvent.click(screen.getByRole("button", { name: "Show the details of fonts/brand.ttf" }));
      expect(screen.queryByRole("combobox", { name: "Delivery" }) === null).toBe(true);

      fireEvent.click(screen.getByRole("button", { name: "Show the details of images/old.png" }));
      const select = await screen.findByRole("combobox", { name: "Delivery" });
      expect(select.textContent).toContain("With the release");
      fireEvent.click(select);
      const option = await screen.findByRole("option", { name: "On demand" });
      await new Promise((r) => setTimeout(r, 400));
      for (const type of ["pointerDown", "mouseDown", "pointerUp", "mouseUp", "click"] as const) {
        fireEvent[type](option);
      }
      await waitFor(() => expect(written).toEqual([["a1", "onDemand"]]));
    },
  );

  test("a refused delivery change says why in the details [AST-005]", async () => {
    renderWithDelivery(media(), {
      of: () => "bundled",
      set: async () => {
        throw new ConnectError("held by Ana", Code.FailedPrecondition);
      },
    });
    fireEvent.click(await screen.findByRole("button", { name: "Show the details of images/old.png" }));
    const select = await screen.findByRole("combobox", { name: "Delivery" });
    fireEvent.click(select);
    const option = await screen.findByRole("option", { name: "On demand" });
    await new Promise((r) => setTimeout(r, 400));
    for (const type of ["pointerDown", "mouseDown", "pointerUp", "mouseUp", "click"] as const) {
      fireEvent[type](option);
    }
    expect(await screen.findByText(/The delivery was not changed/)).toBeTruthy();
  });

  test("the kind filters count video and audio apart [AST-005]", async () => {
    renderWithDelivery(media(), { of: () => "bundled", set: async () => undefined });
    expect((await screen.findByRole("button", { name: /^Videos/ })).textContent).toContain("1");
    expect(screen.getByRole("button", { name: /^Audio/ }).textContent).toContain("1");
  });
});
