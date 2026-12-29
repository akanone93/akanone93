// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { useLingui } from "@lingui/react";
import type { ReactElement } from "react";
import { Choice } from "../new-app/choice.tsx";
import { shellSettingsMessages } from "./shell-settings.messages.ts";

/** The device APIs the generator knows, in the order the forms list them (permissions.go of the generator). */
export const deviceApis = [
  "camera",
  "photos",
  "files",
  "location",
  "contacts",
  "biometrics",
  "notifications",
  "clipboard",
  "share",
  "haptics",
] as const;

/** One checkbox per device API: those a host app offers, or those a plugin asks for. */
export function DeviceApiChoices({
  value,
  disabled,
  onChange,
}: {
  readonly value: readonly string[];
  readonly disabled: boolean;
  readonly onChange: (value: readonly string[]) => void;
}): ReactElement {
  const m = shellSettingsMessages(useLingui().i18n);
  const names: Readonly<Record<(typeof deviceApis)[number], string>> = {
    camera: m.deviceCamera,
    photos: m.devicePhotos,
    files: m.deviceFiles,
    location: m.deviceLocation,
    contacts: m.deviceContacts,
    biometrics: m.deviceBiometrics,
    notifications: m.deviceNotifications,
    clipboard: m.deviceClipboard,
    share: m.deviceShare,
    haptics: m.deviceHaptics,
  };
  return (
    <fieldset className="flex flex-col gap-2">
      <legend className="text-label font-medium text-foreground">{m.fieldDeviceApis}</legend>
      <div className="grid grid-cols-2 gap-2">
        {deviceApis.map((api) => (
          <Choice
            key={api}
            type="checkbox"
            checked={value.includes(api)}
            disabled={disabled}
            label={names[api]}
            onChange={(on) => onChange(on ? [...value, api] : value.filter((a) => a !== api))}
          />
        ))}
      </div>
    </fieldset>
  );
}
