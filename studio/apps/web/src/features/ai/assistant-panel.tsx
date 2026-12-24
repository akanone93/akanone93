// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { createClient } from "@connectrpc/connect";
import { AiStage, type Diagnostic, PluginService } from "@plux/api";
import { Button, Icon, notify } from "@plux/ui";
import { Alert, AlertDescription, AlertTitle } from "@plux/ui/components/alert";
import { Field, FieldLabel } from "@plux/ui/components/field";
import { Spinner } from "@plux/ui/components/spinner";
import { Textarea } from "@plux/ui/components/textarea";
import { ToggleGroup, ToggleGroupItem } from "@plux/ui/components/toggle-group";
import { useQueryClient } from "@tanstack/react-query";
import { type ReactElement, useId, useMemo, useState } from "react";
import { useMessages } from "../../lib/steady.ts";
import { useApp } from "../../lib/use-app.tsx";
import { useEditSession, useLock } from "../editor/editor-provider.tsx";
import { useAppSession } from "../localisation/index.ts";
import { useAppDocuments } from "../plugin-canvas/use-plugin-documents.ts";
import type { Drafts } from "./accept.ts";
import { type AiMessages, aiMessages } from "./ai.messages.ts";
import type { PromptTarget } from "./asking.ts";
import type { Progress, Subject } from "./assistant.ts";
import { useAssistant, useAssistantState } from "./assistant-provider.tsx";
import { ChangeList } from "./change-list.tsx";
import { Composer, sendsOnEnter } from "./composer.tsx";
import { changeIds, groupsOf, nodeTypes, pluginFolders } from "./model.ts";
import { failureText } from "./words.ts";
import "./ai.css";

export interface AssistantPanelProps {
  readonly appId: string;
  readonly pluginId: string;
  readonly editorSessionId: string;
  /** What a change would be about, from the canvas's selection. */
  readonly target: PromptTarget | undefined;
  /** The document whose data sources get mock data when no other pane named one. */
  readonly data: Subject | undefined;
  /** Selects a node or a screen and brings it into view; undefined for one that is not on the canvas. */
  readonly nodeAction: (id: string) => (() => void) | undefined;
  /** Opens the comparison of before and after over the canvas. */
  readonly onCompare: () => void;
}

/** What the running request is doing, in words. */
function progressText(p: Progress, m: AiMessages): string {
  if (p.queued) {
    return m.queued;
  }
  switch (p.stage) {
    case AiStage.READING:
      return m.reading(p.items.length);
    case AiStage.WRITING:
      return m.writing(p.applied);
    case AiStage.CHECKING:
      return m.checking;
    case AiStage.REPAIRING:
      return m.repairing(p.attempt, p.findings);
    default:
      return m.thinking;
  }
}

/** The person's own words, over what became of them. */
function Request({ prompt, label }: { readonly prompt: string; readonly label: string }): ReactElement {
  return (
    <blockquote aria-label={label} className="ai-request">
      {prompt}
    </blockquote>
  );
}

/** The switch between the draft and the draft with the changes (AI-005). */
function ShownSwitch({ m, children }: { readonly m: AiMessages; readonly children?: ReactElement }): ReactElement {
  const assistant = useAssistant();
  const shown = useAssistantState((s) => s.shown);
  return (
    <div className="flex flex-wrap items-center justify-between gap-2">
      <ToggleGroup
        aria-label={m.shown}
        variant="outline"
        size="sm"
        spacing={0}
        value={[shown]}
        onValueChange={(v) => {
          if (v[0] === "before" || v[0] === "after") {
            void assistant.look(v[0]);
          }
        }}
      >
        <ToggleGroupItem value="before">{m.before}</ToggleGroupItem>
        <ToggleGroupItem value="after">{m.after}</ToggleGroupItem>
      </ToggleGroup>
      {children}
    </div>
  );
}

/** A request on its way: what the model does now, and the way to stop it. The canvas shows what has arrived. */
function Running({ m }: { readonly m: AiMessages }): ReactElement {
  const assistant = useAssistant();
  const prompt = useAssistantState((s) => s.proposal?.prompt ?? "");
  const progress = useAssistantState((s) => s.progress);
  const arrived = useAssistantState((s) => Object.keys(s.documents).length > 0);
  const busy = useAssistantState((s) => s.busy);
  const failure = useAssistantState((s) => s.failure);
  return (
    <div className="ai-pane">
      <Request prompt={prompt} label={m.request} />
      <div className="flex flex-col gap-1">
        <p className="flex items-center gap-2 text-sm">
          <Spinner aria-hidden="true" role="presentation" />
          <output>{progressText(progress, m)}</output>
        </p>
        {progress.items.length > 0 && <p className="ai-items">{progress.items.join(", ")}</p>}
        {progress.lost && <p className="text-xs text-muted-foreground">{m.lost}</p>}
      </div>
      {arrived && <ShownSwitch m={m} />}
      {failure !== undefined && (
        <p role="alert" className="text-xs text-destructive">
          {failureText(failure, m)}
        </p>
      )}
      <Button variant="secondary" loading={busy === "stop"} onClick={() => void assistant.stop()}>
        {m.stop}
      </Button>
    </div>
  );
}

/** Findings of the check, a line each. */
function Findings({ title, list }: { readonly title: string; readonly list: readonly Diagnostic[] }): ReactElement {
  return (
    <section aria-label={title} className="flex flex-col gap-1">
      <h3 className="text-label">{title}</h3>
      <ul className="flex flex-col gap-1 text-xs text-muted-foreground">
        {list.map((d, i) => (
          // biome-ignore lint/suspicious/noArrayIndexKey: a finding has no identity beyond its place in the list
          <li key={i}>
            {d.message} <span className="font-mono">{d.code}</span>
          </li>
        ))}
      </ul>
    </section>
  );
}

/** Why a request ended without a proposal, with the way back to its text. */
function Failed({ m }: { readonly m: AiMessages }): ReactElement {
  const assistant = useAssistant();
  const proposal = useAssistantState((s) => s.proposal);
  const prompt = proposal?.prompt ?? "";
  return (
    <div className="ai-pane">
      <Request prompt={prompt} label={m.request} />
      <Alert variant="destructive">
        <Icon name="warning-circle" />
        <AlertTitle>{m.failed}</AlertTitle>
        <AlertDescription>
          {proposal?.errorMessage} {proposal?.errorCode}
        </AlertDescription>
      </Alert>
      {(proposal?.errors.length ?? 0) > 0 && <Findings title={m.problemsLeft} list={proposal?.errors ?? []} />}
      <Button variant="primary" onClick={() => assistant.close(prompt)}>
        {m.again}
      </Button>
    </div>
  );
}

/** What accepting writes to: the open plugin's draft, and the app's own beside it. */
function useDrafts(props: Pick<AssistantPanelProps, "appId" | "pluginId" | "editorSessionId">): Drafts {
  const { appId, pluginId, editorSessionId } = props;
  const { session } = useApp();
  const edit = useEditSession();
  const lock = useLock();
  const app = useAppSession();
  const documents = useAppDocuments(appId).data;
  return useMemo(
    () => ({
      appId,
      pluginId,
      editorSessionId,
      plugin: { edit, lock },
      app: app === null ? undefined : { edit: app.session, lock: app.lock },
      folders: pluginFolders(documents ?? []),
      plugins: createClient(PluginService, session.transport),
    }),
    [appId, pluginId, editorSessionId, edit, lock, app, documents, session.transport],
  );
}

/** The field that asks for a change of the proposal; the new proposal takes its place. */
function Refine({ m }: { readonly m: AiMessages }): ReactElement {
  const assistant = useAssistant();
  const busy = useAssistantState((s) => s.busy);
  const [text, setText] = useState("");
  const id = useId();
  const send = () => {
    if (text.trim() !== "" && busy === undefined) {
      void assistant.refine(text.trim());
    }
  };
  return (
    <form
      className="flex flex-col gap-2"
      onSubmit={(e) => {
        e.preventDefault();
        send();
      }}
    >
      <Field>
        <FieldLabel htmlFor={id}>{m.refine}</FieldLabel>
        <Textarea
          id={id}
          rows={2}
          value={text}
          placeholder={m.refineExample}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={sendsOnEnter(send)}
        />
      </Field>
      <Button
        type="submit"
        variant="secondary"
        loading={busy === "start"}
        disabled={text.trim() === "" || busy !== undefined}
      >
        {m.send}
      </Button>
    </form>
  );
}

/** A finished proposal: its changes to choose from, the two versions, and the decision (AI-005). */
function Decision(props: AssistantPanelProps & { readonly m: AiMessages }): ReactElement {
  const { m } = props;
  const assistant = useAssistant();
  const queryClient = useQueryClient();
  const { proposal, chosen, conflicts, before, documents, busy, failure } = useAssistantState((s) => s);
  const drafts = useDrafts(props);
  const changes = proposal?.changes ?? [];
  const groups = useMemo(() => groupsOf(proposal?.changes ?? []), [proposal]);
  const types = useMemo(() => nodeTypes(documents, before), [documents, before]);
  const count = changeIds(changes, chosen).length;
  const accept = async () => {
    const done = await assistant.accept(drafts);
    if (done === undefined) {
      return;
    }
    notify("success", (done.undoable ? m.accepted : m.acceptedElsewhere)(done.written));
    if (done.conflicts.length > 0) {
      notify("info", m.leftOut(done.conflicts.length));
    }
    await Promise.all(
      ["plugin-documents", "project-documents", "ai-proposals"].map((key) =>
        queryClient.invalidateQueries({ queryKey: [key, props.appId] }),
      ),
    );
  };
  return (
    <div className="ai-pane">
      <Request prompt={proposal?.prompt ?? ""} label={m.request} />
      {proposal?.summary !== "" && <p className="text-sm">{proposal?.summary}</p>}
      <ShownSwitch m={m}>
        <Button variant="ghost" size="sm" disabled={count === 0} onClick={props.onCompare}>
          {m.compare}
        </Button>
      </ShownSwitch>
      {conflicts.length > 0 && (
        <Alert>
          <Icon name="warning" />
          <AlertDescription>{m.conflicts(conflicts.length)}</AlertDescription>
        </Alert>
      )}
      <section aria-label={m.changes(changes.length)} className="flex flex-col gap-2">
        <h3 className="text-label">{m.changes(changes.length)}</h3>
        {changes.length === 0 ? (
          <p className="text-sm text-muted-foreground">{m.nothingChanged}</p>
        ) : (
          <ChangeList
            groups={groups}
            chosen={chosen}
            conflicts={conflicts}
            types={types}
            disabled={busy !== undefined}
            onToggle={(g) => void assistant.toggle(g)}
            nodeAction={props.nodeAction}
            m={m}
          />
        )}
      </section>
      {(proposal?.warnings.length ?? 0) > 0 && <Findings title={m.hints} list={proposal?.warnings ?? []} />}
      {failure !== undefined && (
        <Alert variant="destructive">
          <Icon name="warning-circle" />
          <AlertDescription>{failureText(failure, m)}</AlertDescription>
        </Alert>
      )}
      <div className="flex flex-col gap-2">
        <Button
          variant="primary"
          loading={busy === "accept"}
          disabled={count === 0 || busy !== undefined}
          onClick={() => void accept()}
        >
          {count === changes.length ? m.acceptAll(count) : m.acceptSome(count, changes.length)}
        </Button>
        <Button
          variant="secondary"
          loading={busy === "reject"}
          disabled={busy !== undefined}
          onClick={() => void assistant.reject()}
        >
          {m.reject}
        </Button>
      </div>
      <Refine m={m} />
    </div>
  );
}

/**
 * The assistant's pane in the inspector (AI-005, AI-006, STU-060): the prompt, then what the model does, then its
 * changes with the decision. Its state lives with the canvas, so another pane can be open meanwhile.
 */
export function AssistantPanel(props: AssistantPanelProps): ReactElement {
  const m = useMessages(aiMessages);
  const phase = useAssistantState((s) => s.phase);
  switch (phase) {
    case "running":
      return <Running m={m} />;
    case "ready":
      return <Decision {...props} m={m} />;
    case "failed":
      return <Failed m={m} />;
    default:
      return <Composer appId={props.appId} pluginId={props.pluginId} target={props.target} data={props.data} />;
  }
}
