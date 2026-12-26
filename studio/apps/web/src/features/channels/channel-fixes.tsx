// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { useLingui } from "@lingui/react";
import { Button, Icon } from "@plux/ui";
import type { Problem } from "@plux/validator";
import type { ReactElement } from "react";
import { useCanEdit, useEditor, useEditSession } from "../editor/editor-provider.tsx";
import { uuidv7 } from "../plugin-canvas/screens.ts";
import { channelMessages } from "./channels.messages.ts";
import { type ChannelFix, channelFixes } from "./model.ts";

/**
 * The one-click fixes under a blocked element (STU-136): hide it on USSD, or give it the smallest alternative, then
 * select it so its channel section shows. A fix that cannot apply is not offered.
 */
export function ChannelFixes({
  problem,
  onDone,
}: {
  readonly problem: Problem;
  /** Selects the element the fix changed. */
  readonly onDone?: (() => void) | undefined;
}): ReactElement | null {
  const m = channelMessages(useLingui().i18n);
  const session = useEditSession();
  const canEdit = useCanEdit();
  const doc = useEditor((s) => s.docs[problem.file]?.content);
  const fixes = channelFixes(problem, doc, { id: uuidv7(), text: m.alternativeText });
  if (fixes.length === 0 || !canEdit) {
    return null;
  }
  const run = (fix: ChannelFix) => {
    session.edit(problem.file, fix.recipe, { group: `channel-fix:${problem.file}:${problem.path}:${fix.kind}` });
    onDone?.();
  };
  return (
    <span className="flex flex-wrap gap-1.5">
      {fixes.map((fix) => (
        <Button key={fix.kind} size="sm" variant="secondary" onClick={() => run(fix)}>
          <Icon name={fix.kind === "hide" ? "eye" : "plus"} size="pill" />
          {fix.kind === "hide" ? m.hideFix : m.alternativeFix}
        </Button>
      ))}
    </span>
  );
}
