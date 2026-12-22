// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { useLingui } from "@lingui/react";
import { Field, Select } from "@plux/ui";
import { useNavigate } from "@tanstack/react-router";
import type { ReactElement } from "react";
import { releasesMessages } from "./releases.messages.ts";
import { defaultChannel } from "./releases.schema.ts";
import { useChannelKey, useChannels } from "./use-releases.ts";

/**
 * The channel of a page whose content is per channel (the timeline, the kill switches), written to `?channel` so the
 * address keeps it; the default channel leaves the address without one. A channel of the address the environment does
 * not have stays chosen, so the page says what it shows.
 */
export function ChannelPicker({
  app,
  environmentId,
}: {
  readonly app: string;
  readonly environmentId: string | undefined;
}): ReactElement {
  const m = releasesMessages(useLingui().i18n);
  const channel = useChannelKey();
  const navigate = useNavigate();
  const channels = useChannels(app, environmentId);
  const keys = new Set([channel, ...(channels.data ?? []).map((c) => c.key)]);
  return (
    <Field label={m.channelLabel}>
      <Select
        options={[...keys].sort().map((key) => ({ value: key, label: key }))}
        value={channel}
        onValueChange={(key) =>
          void navigate({
            to: ".",
            resetScroll: false,
            replace: true,
            search: (s: object) => ({ ...s, channel: key === defaultChannel ? undefined : key }),
          } as never)
        }
      />
    </Field>
  );
}
