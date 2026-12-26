// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { AiProviderService } from "@plux/api";
import { Icon } from "@plux/ui";
import { Alert, AlertDescription, AlertTitle } from "@plux/ui/components/alert";
import { useQuery } from "@tanstack/react-query";
import type { ReactElement } from "react";
import { reasonOf } from "../../components/refusal.tsx";
import { useMessages } from "../../lib/steady.ts";
import { aiAdminMessages } from "./ai-admin.messages.ts";
import { isTesting } from "./ai-setup.ts";
import { useOrgId, useRpc } from "./use-admin.ts";

/** How often the list is read again while a model is being tested, in milliseconds. */
const testPollMs = 3000;

/**
 * The providers with their models and the choices per task: an organisation's with those it is offered, or, with
 * `wide`, the installation's. While a model is being tested it is read again until the test has ended. Returning to
 * the window reads nothing: the server wants a recent step-up for this list, and the page would lose what it shows.
 */
export function useAiSetup(wide: boolean) {
  const rpc = useRpc(AiProviderService);
  const org = useOrgId();
  return useQuery({
    queryKey: ["admin", "ai-setup", wide ? "installation" : org],
    queryFn: () => rpc.listAiProviders({ installationWide: wide }),
    refetchOnWindowFocus: false,
    refetchInterval: ({ state }) =>
      state.status === "success" && isTesting(state.data?.providers) ? testPollMs : false,
  });
}

export type AiSetup = NonNullable<ReturnType<typeof useAiSetup>["data"]>;

/** A refused change, with the server's code and reason. */
export function Refused({ error }: { readonly error: unknown }): ReactElement | null {
  const m = useMessages(aiAdminMessages);
  if (error === null) {
    return null;
  }
  const reason = reasonOf(error);
  return (
    <Alert variant="destructive" role="alert">
      <Icon name="warning-circle" />
      <AlertTitle>{m.refused}</AlertTitle>
      {reason !== "" && <AlertDescription>{reason}</AlertDescription>}
    </Alert>
  );
}
