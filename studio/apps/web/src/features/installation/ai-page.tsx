// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import type { ReactElement } from "react";
import { PageFrame } from "../../components/page.tsx";
import { useMessages } from "../../lib/steady.ts";
import { aiAdminMessages } from "../admin/ai-admin.messages.ts";
import { AiSetupSections } from "../admin/ai-page.tsx";
import { useAiSetup } from "../admin/ai-parts.tsx";

/** I8: the AI providers and models the installation offers its organisations, and which model does which task (AI-001). */
export function InstallationAiPage(): ReactElement {
  const m = useMessages(aiAdminMessages);
  return (
    <PageFrame id="inst-ai" title={m.title} caption={m.captionInstallation} labels={m}>
      <AiSetupSections wide={true} setup={useAiSetup(true)} />
    </PageFrame>
  );
}
