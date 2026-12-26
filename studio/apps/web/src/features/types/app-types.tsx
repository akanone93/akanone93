// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { useLingui } from "@lingui/react";
import type { Document } from "@plux/api";
import { Dialog } from "@plux/ui";
import type { ReactElement } from "react";
import { typesMessages } from "./types.messages.ts";
import { TypesSection, type TypeUser } from "./types-section.tsx";

/** The app's own types on the app canvas (`app.json` › `types`, SCH-010), which every plugin of the app can use. */
export function AppTypes(props: {
  readonly appId: string;
  /** The app's own documents, which the app canvas's session edits, and the whole project's. */
  readonly documents: readonly Document[] | undefined;
  readonly project: readonly Document[] | undefined;
  readonly editorSessionId: string;
  readonly onOpenEditor: (editor: TypeUser) => void;
  readonly onClose: () => void;
}): ReactElement {
  const m = typesMessages(useLingui().i18n);
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) {
          props.onClose();
        }
      }}
      title={m.appTitle}
      description={m.appIntro}
      size="lg"
      labels={{ close: m.close }}
    >
      <TypesSection
        appId={props.appId}
        pluginId=""
        documents={props.documents}
        project={props.project}
        editorSessionId={props.editorSessionId}
        onOpenEditor={props.onOpenEditor}
      />
    </Dialog>
  );
}
