// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { timestampDate } from "@bufbuild/protobuf/wkt";
import { createClient } from "@connectrpc/connect";
import { useLingui } from "@lingui/react";
import {
  type AiProposal,
  AiProposalStatus,
  AiService,
  AiTask,
  type AiTaskAvailability,
  type GetAiAvailabilityResponse,
} from "@plux/api";
import { Button, Icon } from "@plux/ui";
import { Alert, AlertDescription, AlertTitle } from "@plux/ui/components/alert";
import { Field, FieldDescription, FieldError, FieldGroup, FieldLabel } from "@plux/ui/components/field";
import { Item, ItemContent, ItemDescription, ItemTitle } from "@plux/ui/components/item";
import { Textarea } from "@plux/ui/components/textarea";
import { ToggleGroup, ToggleGroupItem } from "@plux/ui/components/toggle-group";
import { useQuery } from "@tanstack/react-query";
import { type KeyboardEvent, type ReactElement, useEffect, useId, useRef } from "react";
import { withReason } from "../../components/refusal.tsx";
import { useMessages } from "../../lib/steady.ts";
import { useApp } from "../../lib/use-app.tsx";
import { type AiMessages, aiMessages } from "./ai.messages.ts";
import type { AskMode, AskTarget } from "./assistant.ts";
import { useAiAvailability, useAssistant, useAssistantState } from "./assistant-provider.tsx";
import { failureText, statusText, unavailableText } from "./words.ts";

/** What a change would be about, from the canvas's selection. */
export interface PromptTarget extends AskTarget {
  /** The title of the screen. */
  readonly screen: string;
  /** The selection reaches over several screens, which one request cannot. */
  readonly spread: boolean;
}

/** The task a request of this kind runs. */
const taskOf = (mode: AskMode): AiTask => (mode === "create" ? AiTask.PAGE : AiTask.EDIT);

/** Sends with Ctrl or Command and Enter, as other prompt fields do; Enter alone starts a new line. */
export function sendsOnEnter(send: () => void): (e: KeyboardEvent) => void {
  return (e) => {
    if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
      e.preventDefault();
      send();
    }
  };
}

/** Which model answers and where it runs, and how much of the hour's requests is used once that is most of them. */
function Answering(props: {
  readonly task: AiTaskAvailability | undefined;
  readonly availability: GetAiAvailabilityResponse | undefined;
  readonly m: AiMessages;
}): ReactElement | null {
  const { task, m } = props;
  if (task?.available !== true) {
    return null;
  }
  const hour = props.availability?.limits.find((l) => l.key === "ai.requestsPerHourPerUser");
  return (
    <>
      <FieldDescription>
        {task.local ? m.answeredHere(task.model) : m.answeredBy(task.model, task.provider)}
      </FieldDescription>
      {hour?.warning === true && (
        <FieldDescription>{m.quota(Number(hour.value), Number(hour.effective))}</FieldDescription>
      )}
    </>
  );
}

function targetText(target: PromptTarget | undefined, m: AiMessages): string {
  if (target === undefined) {
    return m.targetNone;
  }
  if (target.spread) {
    return m.targetScreens;
  }
  const { nodeIds, screen } = target;
  return nodeIds.length === 0 ? m.targetScreen(screen) : m.targetWidgets(nodeIds.length, screen);
}

/** The form that asks for a new screen or a change (AI-010), and the person's requests of before. */
export function Composer(props: {
  readonly appId: string;
  readonly pluginId: string;
  readonly target: PromptTarget | undefined;
}): ReactElement {
  const m = useMessages(aiMessages);
  const assistant = useAssistant();
  const mode = useAssistantState((s) => s.mode);
  const prompt = useAssistantState((s) => s.prompt);
  const busy = useAssistantState((s) => s.busy);
  const failure = useAssistantState((s) => s.failure);
  const availability = useAiAvailability(props.appId);
  const id = useId();
  const field = useRef<HTMLTextAreaElement>(null);
  // Opening the pane to write a prompt puts the cursor where it goes.
  useEffect(() => field.current?.focus({ preventScroll: true }), []);
  const task = availability.data?.tasks.find((t) => t.task === taskOf(mode));
  const create = mode === "create";
  const ready = task?.available === true && (create || (props.target !== undefined && !props.target.spread));
  const send = () => {
    if (ready && prompt.trim() !== "" && busy === undefined) {
      void assistant.start(mode, prompt.trim(), props.target);
    }
  };
  return (
    <div className="ai-pane">
      {availability.isError && (
        <Alert variant="destructive">
          <Icon name="warning-circle" />
          <AlertDescription>{withReason(m.availabilityFailed, availability.error)}</AlertDescription>
        </Alert>
      )}
      {task !== undefined && !task.available && (
        <Alert>
          <Icon name="info" />
          <AlertTitle>{m.unavailable}</AlertTitle>
          <AlertDescription>{unavailableText(task, m)}</AlertDescription>
        </Alert>
      )}
      <form
        onSubmit={(e) => {
          e.preventDefault();
          send();
        }}
      >
        <FieldGroup>
          <ToggleGroup
            aria-label={m.mode}
            variant="outline"
            size="sm"
            spacing={0}
            value={[mode]}
            onValueChange={(v) => {
              if (v[0] === "create" || v[0] === "change") {
                assistant.setMode(v[0]);
              }
            }}
          >
            <ToggleGroupItem value="create">{m.modeCreate}</ToggleGroupItem>
            <ToggleGroupItem value="change">{m.modeChange}</ToggleGroupItem>
          </ToggleGroup>
          <Field data-invalid={failure !== undefined || undefined}>
            <FieldLabel htmlFor={id}>{create ? m.describeScreen : m.describeChange}</FieldLabel>
            <Textarea
              id={id}
              ref={field}
              rows={4}
              value={prompt}
              placeholder={create ? m.exampleScreen : m.exampleChange}
              aria-invalid={failure !== undefined || undefined}
              aria-describedby={create ? undefined : `${id}-about`}
              onChange={(e) => assistant.setPrompt(e.target.value)}
              onKeyDown={sendsOnEnter(send)}
            />
            {failure !== undefined && <FieldError>{failureText(failure, m)}</FieldError>}
            {!create && <FieldDescription id={`${id}-about`}>{targetText(props.target, m)}</FieldDescription>}
            <Answering task={task} availability={availability.data} m={m} />
          </Field>
          <Button
            type="submit"
            variant="primary"
            loading={busy === "start"}
            disabled={!ready || prompt.trim() === "" || busy !== undefined}
          >
            {create ? m.create : m.change}
          </Button>
        </FieldGroup>
      </form>
      <EarlierRequests appId={props.appId} pluginId={props.pluginId} m={m} />
    </div>
  );
}

const OPEN: ReadonlySet<AiProposalStatus> = new Set([
  AiProposalStatus.QUEUED,
  AiProposalStatus.RUNNING,
  AiProposalStatus.READY,
]);

/**
 * The person's requests for this plugin, newest first. One that still runs or waits for a decision opens again, also
 * after a reload; the text of one that has ended goes back to the prompt field.
 */
function EarlierRequests(props: {
  readonly appId: string;
  readonly pluginId: string;
  readonly m: AiMessages;
}): ReactElement | null {
  const { m, pluginId } = props;
  const { i18n } = useLingui();
  const { session } = useApp();
  const assistant = useAssistant();
  const list = useQuery({
    queryKey: ["ai-proposals", props.appId],
    // Another request, or a decision, may have come since the pane was open.
    staleTime: 0,
    queryFn: () =>
      createClient(AiService, session.transport).listProposals({ appId: props.appId, page: { pageSize: 50 } }),
  });
  if (list.isError) {
    return (
      <p role="alert" className="text-xs text-destructive">
        {withReason(m.earlierFailed, list.error)}
      </p>
    );
  }
  const proposals = (list.data?.proposals ?? []).filter((p) => p.pluginId === pluginId).slice(0, 10);
  if (proposals.length === 0) {
    return null;
  }
  const time = new Intl.DateTimeFormat(i18n.locale, { dateStyle: "short", timeStyle: "short" });
  const open = (p: AiProposal) => {
    if (OPEN.has(p.status)) {
      void assistant.open(p);
    } else {
      assistant.setPrompt(p.prompt);
    }
  };
  return (
    <section aria-label={m.earlier} className="flex flex-col gap-2">
      <h3 className="text-label">{m.earlier}</h3>
      <ul className="flex flex-col gap-2">
        {proposals.map((p) => (
          <li key={p.id}>
            <Item
              size="xs"
              variant={OPEN.has(p.status) ? "outline" : "muted"}
              render={
                <button
                  type="button"
                  aria-label={(OPEN.has(p.status) ? m.openRequest : m.reuseRequest)(p.prompt)}
                  onClick={() => open(p)}
                />
              }
            >
              <ItemContent>
                <ItemTitle>{p.prompt}</ItemTitle>
                <ItemDescription>
                  {statusText(p.status, m)}
                  {p.createdAt !== undefined && ` · ${time.format(timestampDate(p.createdAt))}`}
                </ItemDescription>
              </ItemContent>
            </Item>
          </li>
        ))}
      </ul>
    </section>
  );
}
