// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { afterEach, expect, test } from "bun:test";
import { createStudioI18n } from "@plux/i18n";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { createSession } from "../../lib/session.ts";
import { AppContextProvider } from "../../lib/use-app.tsx";
import { createUpstream, loadSourceCatalogue } from "../../test-harness.tsx";
import type { UpstreamData } from "../../test-upstream.ts";
import { useAppLockHolder } from "./app-lock.ts";

afterEach(cleanup);

test("the app lock's holder clears once they let go of it", async () => {
  const state: UpstreamData = { lockHeldElsewhere: true };
  const queries = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const studio = createStudioI18n({ load: async () => loadSourceCatalogue(), pseudo: false });
  const session = createSession("/api", createUpstream(state));
  const wrapper = ({ children }: { children: ReactNode }) => (
    <QueryClientProvider client={queries}>
      <AppContextProvider value={{ session, studio }}>{children}</AppContextProvider>
    </QueryClientProvider>
  );
  const view = renderHook(() => useAppLockHolder("app1"), { wrapper });
  await waitFor(() => expect(view.result.current).toBe("Ana"));

  // The next read finds nobody holding it: the Overview stops naming the old holder.
  state.lockHeldElsewhere = false;
  await act(() => queries.refetchQueries({ queryKey: ["app-lock", "app1"] }));
  await waitFor(() => expect(view.result.current).toBe(""));
  expect(queries.getQueryState(["app-lock", "app1"])?.status).toBe("success");
});
