// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { timestampDate } from "@bufbuild/protobuf/wkt";
import { useLingui } from "@lingui/react";
import { type Device, KeyStorage } from "@plux/api";
import { Button, StatusPill, Tooltip } from "@plux/ui";
import { useParams } from "@tanstack/react-router";
import { type ReactElement, useState } from "react";
import { JustificationDialog } from "../../components/dialogs/index.ts";
import { Frame, fmt } from "./parts.tsx";
import { type SecurityMessages, securityMessages } from "./security.messages.ts";
import { useDevice, usePermissions, useRevokeDevice } from "./use-security.ts";

/** The names `keyStorageOf` puts into words. */
const keyStorageNames: Readonly<Record<KeyStorage, string>> = {
  [KeyStorage.UNSPECIFIED]: "unspecified",
  [KeyStorage.SOFTWARE]: "software",
  [KeyStorage.TEE]: "tee",
  [KeyStorage.STRONGBOX]: "strongbox",
  [KeyStorage.SECURE_ENCLAVE]: "secureEnclave",
};

/** What the server knows of a device, as label and value. */
function deviceRows(d: Device, m: SecurityMessages): readonly (readonly [string, string])[] {
  return [
    [m.colPlatform, d.platform],
    [m.osVersion, d.osVersion],
    [m.runtimeVersion, d.runtimeVersion],
    [m.colBuild, d.hostBuild],
    [m.installedRelease, d.installedSequence === 0n ? m.noRelease : String(d.installedSequence)],
    [m.colAssurance, d.assuranceLevel],
    [m.keyStorage, m.keyStorageOf(keyStorageNames[d.keyStorage])],
    [m.keyId, d.dpopJkt],
    [m.provider, d.attestation?.provider ?? ""],
    [m.colAttested, fmt(d.attestation?.verifiedAt && timestampDate(d.attestation.verifiedAt), m.never)],
    [m.registered, fmt(d.registeredAt && timestampDate(d.registeredAt), m.never)],
    [m.lastSeen, fmt(d.lastSeenAt && timestampDate(d.lastSeenAt), m.never)],
    ...(d.revokedAt === undefined ? [] : [[m.revokedAt, fmt(timestampDate(d.revokedAt), m.never)] as const]),
  ];
}

/** A32: one device with its key storage (SEC-002) and attestation; revoking asks for a reason that the server audits (D62). */
export function DevicePage(): ReactElement {
  const m = securityMessages(useLingui().i18n);
  const id = (useParams({ strict: false }) as { deviceId?: string }).deviceId ?? "";
  const device = useDevice(id);
  const revoke = useRevokeDevice();
  const can = usePermissions().has("app.manage");
  const [open, setOpen] = useState(false);
  const [failed, setFailed] = useState(false);
  const d = device.data?.device;
  return (
    <Frame id="device-title" title={m.deviceOf(id)} loading={device.isPending} failed={device.isError}>
      {d !== undefined && (
        <>
          <dl className="flex flex-col gap-1 text-body">
            {deviceRows(d, m).map(([k, v]) => (
              <div key={k} className="flex gap-4">
                <dt className="w-48 text-muted-foreground">{k}</dt>
                <dd className="font-mono">{v}</dd>
              </div>
            ))}
          </dl>
          <div className="flex items-center gap-3">
            {d.revokedAt === undefined ? (
              <StatusPill status="success" label={m.stateActive} />
            ) : (
              <StatusPill status="danger" label={m.stateRevoked} />
            )}
            <Tooltip
              content={can ? undefined : m.revokeNoPermission}
              disabledTrigger={!can || d.revokedAt !== undefined}
            >
              <Button variant="danger" disabled={!can || d.revokedAt !== undefined} onClick={() => setOpen(true)}>
                {m.revoke}
              </Button>
            </Tooltip>
          </div>
          {failed && (
            <p role="alert" className="text-body text-danger">
              {m.saveFailed}
            </p>
          )}
          <JustificationDialog
            open={open}
            onOpenChange={setOpen}
            title={m.revoke}
            description={m.revokeDescription}
            onSubmit={(reason) => {
              setOpen(false);
              revoke(id, reason).then(
                () => setFailed(false),
                () => setFailed(true),
              );
            }}
          />
        </>
      )}
    </Frame>
  );
}
