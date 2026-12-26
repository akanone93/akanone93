// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { AlertDialog, Icon, type IconName, TypeTag } from "@plux/ui";
import type { Problem } from "@plux/validator";
import { type ReactElement, useState } from "react";
import { UnsavedChangesDialog } from "../../components/dialogs/unsaved-changes-dialog.tsx";
import type { DesignerMessages } from "./designers.messages.ts";
import type { Check } from "./use-document.ts";

interface StatusProps {
  readonly check: Check;
  readonly valid: boolean;
  readonly changed: boolean;
  readonly note: string;
  /** What a valid draft still needs before it can be released. */
  readonly warning?: string | undefined;
  readonly m: DesignerMessages;
}

/** What the status line says, and its tone: the last apply's note, else how the check of the draft went. */
function statusOf({ check, valid, changed, note, warning, m }: StatusProps): {
  readonly text: string;
  readonly tone: string;
} {
  if (note !== "") {
    return { text: note, tone: "ok" };
  }
  if (check.state !== "done") {
    return check.state === "checking" ? { text: m.checking, tone: "busy" } : { text: m.unavailable, tone: "idle" };
  }
  if (!valid) {
    return { text: m.invalid, tone: "error" };
  }
  if (!changed) {
    return { text: m.nothingToApply, tone: "idle" };
  }
  return warning === undefined ? { text: m.valid, tone: "ok" } : { text: warning, tone: "warning" };
}

/** The one-line status of a designer's draft: checking, invalid, valid, nothing to apply, or the note of the last apply. */
export function Status(props: StatusProps) {
  const { text, tone } = statusOf(props);
  return (
    <span role="status" aria-live="polite" className="sheet-status" data-tone={tone}>
      <span className="sheet-status-dot" aria-hidden="true" />
      {text}
    </span>
  );
}

const severityIcon: Readonly<Record<string, IconName>> = { error: "x-circle", warning: "warning", info: "info" };

/** The validator's findings for the draft, with their severity, at the foot of the sheet. */
export function ProblemList({ problems, m }: { problems: readonly Problem[]; m: DesignerMessages }) {
  return (
    <section aria-label={m.problems} className="flex flex-col gap-1.5">
      <h3 className="flex items-center gap-2 text-xs font-semibold">
        {m.problems}
        <span className="sheet-count">{problems.length}</span>
      </h3>
      {problems.length === 0 ? (
        <p className="flex items-center gap-1.5 text-xs text-muted-foreground">
          <Icon name="check-circle" size="pill" />
          {m.noProblems}
        </p>
      ) : (
        <ul className="flex flex-col gap-1">
          {problems.map((p) => (
            <li key={`${p.code}${p.path}${p.message}`} className="sheet-problem" data-severity={p.severity}>
              <Icon name={severityIcon[p.severity] ?? "info"} size="pill" />
              {p.code !== "" && <TypeTag>{p.code}</TypeTag>}
              <span className="min-w-0 flex-1">{p.message}</span>
              {p.path !== "" && <code className="text-tag text-muted-foreground">{p.path}</code>}
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}

/**
 * Closing a designer whose draft was not applied asks first, and so does leaving or reloading the page: the draft
 * lives in the overlay only, so either would silently lose the work. `ask` asks the same before anything else that
 * drops the draft, such as opening another document in its place.
 */
export function useDiscardGuard(
  unapplied: boolean,
  onClose: () => void,
  m: DesignerMessages,
): {
  readonly requestClose: () => void;
  readonly ask: (drop: () => void) => void;
  readonly confirm: ReactElement;
} {
  // What the question was asked for, done once the person discards the draft.
  const [asked, setAsked] = useState<{ readonly drop: () => void } | null>(null);
  const ask = (drop: () => void) => (unapplied ? setAsked({ drop }) : drop());
  return {
    requestClose: () => ask(onClose),
    ask,
    confirm: (
      <>
        <AlertDialog
          open={asked !== null}
          onOpenChange={(open) => !open && setAsked(null)}
          title={m.discardTitle}
          description={m.discardBody}
          labels={{ cancel: m.discardKeep, confirm: m.discardConfirm }}
          onConfirm={() => asked?.drop()}
        />
        <UnsavedChangesDialog dirty={unapplied} />
      </>
    ),
  };
}
