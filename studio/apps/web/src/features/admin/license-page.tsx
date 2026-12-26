// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { useLingui } from "@lingui/react";
import { LicenseService } from "@plux/api";
import { Button, FileDrop, Tooltip } from "@plux/ui";
import { type ReactElement, useState } from "react";
import { useCurrentUser } from "../../lib/use-current-user.ts";
import { adminMessages } from "./admin.messages.ts";
import { Frame, fmt } from "./parts.tsx";
import { useAdminQuery, useRpc, useRun } from "./use-admin.ts";

/** O30: the enterprise licence (GOV-030); only an installation administrator uploads one (§4.3 #23). */
export function LicensePage(): ReactElement {
  const m = adminMessages(useLingui().i18n);
  const license = useRpc(LicenseService);
  const { run, failed, error: saveError } = useRun();
  const user = useCurrentUser();
  const state = useAdminQuery(["license"], () => license.getLicenseState({}));
  const [file, setFile] = useState<File>();
  const s = state.data;
  const rows: readonly (readonly [string, string])[] =
    s === undefined
      ? []
      : [
          [m.licenseState, m.licenseStateOf(s.state)],
          [m.licenseId, s.licenseId],
          [m.licenseOrg, s.organization],
          [m.colExpires, fmt(s.expiresAt, "")],
          [m.licenseFeatures, s.features.join(", ")],
        ];
  return (
    <Frame
      id="admin-license"
      title={m.licenseTitle}
      caption={m.licenseCaption}
      loading={state.isPending}
      failed={state.isError}
      error={state.error}
      saveFailed={failed}
      saveError={saveError}
    >
      <dl className="flex flex-col gap-1 text-body">
        {/* Without a verified licence the server knows its state alone: a line without a value is left out. */}
        {rows
          .filter(([, v]) => v !== "")
          .map(([k, v]) => (
            <div key={k} className="flex gap-4">
              <dt className="w-48 text-muted-foreground">{k}</dt>
              <dd className={k === m.licenseId ? "font-mono" : undefined}>{v}</dd>
            </div>
          ))}
      </dl>
      {s?.message !== undefined && s.message !== "" && <p className="text-body text-muted-foreground">{s.message}</p>}
      <p className="text-body text-muted-foreground">{m.licenseNote}</p>
      <form
        className="flex max-w-xl flex-col items-start gap-3"
        onSubmit={async (e) => {
          e.preventDefault();
          if (file !== undefined) {
            const bytes = new Uint8Array(await file.arrayBuffer());
            await run(() => license.installLicense({ license: bytes }));
          }
        }}
      >
        <FileDrop
          label={m.licenseFile}
          chosen={file?.name}
          icon="key"
          className="w-full"
          onFiles={(files) => setFile(files[0])}
        />
        <Tooltip
          content={user.data?.installationAdmin === true ? undefined : m.noPermission}
          disabledTrigger={user.data?.installationAdmin !== true || file === undefined}
        >
          <Button type="submit" disabled={user.data?.installationAdmin !== true || file === undefined}>
            {m.licenseUpload}
          </Button>
        </Tooltip>
      </form>
    </Frame>
  );
}
