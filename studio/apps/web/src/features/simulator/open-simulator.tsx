// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { useLingui } from "@lingui/react";
import { AppService, UssdAdapterService, UssdSimulatorService } from "@plux/api";
import { useQuery } from "@tanstack/react-query";
import { type ReactElement, useMemo, useState } from "react";
import { pageSize, useCan, useRpc } from "../admin/use-admin.ts";
import { localeChoices } from "../preview/switches.ts";
import type { SimulatorHostProps } from "./simulator-host.tsx";
import { SimulatorPanel } from "./simulator-panel.tsx";

/** The simulator with what it reads from the server: the environments and the operator profiles. */
export default function OpenSimulator({
  appId,
  locales,
  nodeAction,
  onClose,
}: SimulatorHostProps & { readonly appId: string; readonly onClose: () => void }): ReactElement {
  const { i18n } = useLingui();
  const client = useRpc(UssdSimulatorService);
  const apps = useRpc(AppService);
  const adapters = useRpc(UssdAdapterService);
  const canView = useCan("ussd.view");
  const environments = useQuery({
    queryKey: ["simulator", "environments", appId],
    queryFn: () => apps.listEnvironments({ appId, page: { pageSize } }),
  });
  // Without ussd.view the simulator still plays, with the standard limits.
  const profiles = useQuery({
    queryKey: ["simulator", "profiles"],
    queryFn: () => adapters.listGatewayProfiles({}),
    enabled: canView,
  });
  // One client for as long as the panel is open: a new one would hang up.
  const [held] = useState(client);
  // A draft is played against development rather than production.
  const choices = useMemo(
    () =>
      [...(environments.data?.environments ?? [])]
        .sort((a, b) => Number(a.production) - Number(b.production))
        .map((e) => ({ value: e.id, label: e.name || e.key })),
    [environments.data],
  );
  return (
    <SimulatorPanel
      client={held}
      appId={appId}
      environments={choices}
      profiles={(profiles.data?.profiles ?? [])
        .filter((p) => p.kind !== "simulator")
        .map((p) => ({ value: p.id, label: p.title || p.id }))}
      locales={locales.length === 0 ? [] : localeChoices(locales, false, locales[0] ?? i18n.locale)}
      nodeAction={nodeAction}
      onClose={onClose}
    />
  );
}
