// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { afterEach, describe, expect, test } from "bun:test";
import { create } from "@bufbuild/protobuf";
import { createRouterTransport } from "@connectrpc/connect";
import {
  AppSchema,
  AppService,
  AssetService,
  EnvironmentSchema,
  HostBuildSchema,
  NativeCatalogueService,
} from "@plux/api";
import { createStudioI18n } from "@plux/i18n";
import { QueryClientProvider } from "@tanstack/react-query";
import { cleanup, render, waitFor } from "@testing-library/react";
import { useEffect } from "react";
import { useNativeActions } from "../features/action-graph/use-native-actions.ts";
import { useEnvironments } from "../features/functions/use-functions.ts";
import { useDeviceFonts } from "../features/plugin-canvas/device-fonts.ts";
import { useHostFonts } from "../features/plugin-canvas/host-fonts.ts";
import { useAssetNames } from "../features/plugin-canvas/use-asset-facts.ts";
import { useNativeRoutes, useNativeWidgets } from "../features/plugin-canvas/use-native-widgets.ts";
import { useProductionRelease } from "../features/safety/use-safety.ts";
import { loadSourceCatalogue } from "../test-harness.tsx";
import { createSession } from "./session.ts";
import { AppContextProvider } from "./use-app.tsx";

afterEach(cleanup);

/** A server for one app that counts each call by its method. */
function countingServer() {
  const calls: Record<string, number> = {};
  const count = (name: string) => {
    calls[name] = (calls[name] ?? 0) + 1;
  };
  const transport = createRouterTransport(({ service }) => {
    service(AppService, {
      getApp: () => {
        count("getApp");
        return { app: create(AppSchema, { id: "a1", hostFonts: [{ family: "Brand", assetId: "f1" }] }) };
      },
      listEnvironments: () => {
        count("listEnvironments");
        return { environments: [create(EnvironmentSchema, { id: "e1", key: "production", production: true })] };
      },
      listChannels: () => ({ channels: [] }),
    });
    service(AssetService, {
      listAssets: () => {
        count("listAssets");
        return { assets: [] };
      },
    });
    service(NativeCatalogueService, {
      listHostBuilds: () => {
        count("listHostBuilds");
        return { hostBuilds: [create(HostBuildSchema, { appId: "a1", hostBuild: "1.0.0+1" })] };
      },
      getNativeCatalogue: () => {
        count("getNativeCatalogue");
        const doc = { actions: [], routes: [{ name: "native/home" }], slots: [] };
        return { catalogue: new TextEncoder().encode(JSON.stringify(doc)) };
      },
    });
  });
  return { calls, session: createSession("/api", transport) };
}

/** The parts of a plugin canvas that each read one of the app's shared lists. */
function CanvasParts({ loaded }: { readonly loaded: () => void }) {
  const routes = useNativeRoutes("a1");
  useNativeActions("a1");
  useNativeWidgets("a1");
  useAssetNames("a1");
  useEnvironments("a1");
  useProductionRelease("a1");
  const hostFonts = useHostFonts("a1");
  const deviceFonts = useDeviceFonts("a1");
  useEffect(() => {
    void Promise.all([hostFonts(), deviceFonts()]).then(loaded);
  }, [hostFonts, deviceFonts, loaded]);
  return <span>{routes.join(",")}</span>;
}

describe("the app's shared lists (systematic audit AUD-API-08)", () => {
  test("the parts of a canvas read the assets, the app, the environments and the native catalogue once each", async () => {
    const { calls, session } = countingServer();
    const studio = createStudioI18n({ load: async () => loadSourceCatalogue(), pseudo: false });
    let fontsLoaded = false;
    const view = render(
      <QueryClientProvider client={session.queryClient}>
        <AppContextProvider value={{ session, studio }}>
          <CanvasParts
            loaded={() => {
              fontsLoaded = true;
            }}
          />
        </AppContextProvider>
      </QueryClientProvider>,
    );
    await waitFor(() => expect(view.getByText("native/home")).toBeTruthy());
    await waitFor(() => expect(fontsLoaded).toBe(true));
    await waitFor(() => expect(calls["listEnvironments"]).toBe(1));
    expect(calls).toEqual({
      getApp: 1,
      listAssets: 1,
      listEnvironments: 1,
      listHostBuilds: 1,
      getNativeCatalogue: 1,
    });
  });
});
