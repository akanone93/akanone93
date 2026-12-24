// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { useLingui } from "@lingui/react";
import { type SimulatedScreen, SimulatedScreenKind } from "@plux/api";
import { Button, Field, Icon, Input, Select } from "@plux/ui";
import { type ReactElement, useEffect, useRef, useState } from "react";
import { withReason } from "../../components/refusal.tsx";
import { DraftErrors, type NodeAction, ScreenFacts } from "./screen-facts.tsx";
import { type SimulatorMessages, simulatorMessages } from "./simulator.messages.ts";
import { type Phase, type SimulatorClient, useSimulator } from "./use-simulator.ts";
import "./simulator.css";

export interface Choice {
  readonly value: string;
  readonly label: string;
}

export interface SimulatorPanelProps {
  readonly client: SimulatorClient;
  readonly appId: string;
  readonly environments: readonly Choice[];
  readonly profiles: readonly Choice[];
  /** The app's languages. */
  readonly locales: readonly Choice[];
  readonly nodeAction: NodeAction;
  readonly onClose: () => void;
}

/** A Base UI select needs a value for "none". */
const NONE = "-";

/** The phone's display. It is a live region, so that each screen is read out as it arrives, the same text again too. */
function Display({ phase, lang, m }: { readonly phase: Phase; readonly lang: string; readonly m: SimulatorMessages }) {
  const screen = phase.kind === "screen" ? phase.screen : undefined;
  return (
    <section aria-label={m.screen} className="simulator-display">
      <div role="status" aria-live="polite">
        {screen === undefined ? (
          <p className="text-muted-foreground">{m.idle}</p>
        ) : (
          <div key={phase.kind === "screen" ? phase.step : 0}>
            <p dir="auto" className="whitespace-pre-wrap" {...(lang !== "" && { lang })}>
              {screen.text}
            </p>
            {screen.kind === SimulatedScreenKind.END && <p className="pt-2 text-muted-foreground">{m.ended}</p>}
          </div>
        )}
      </div>
    </section>
  );
}

interface ReplyFormProps {
  /** The screen that waits for a reply; undefined when none does. */
  readonly screen: SimulatedScreen | undefined;
  readonly text: string;
  readonly onText: (text: string) => void;
  readonly onReply: (reply: string) => void;
  readonly m: SimulatorMessages;
}

/** What the person answers: a text, or the keys that the screen itself names for back and the main menu. */
function ReplyForm({ screen, text, onText, onReply, m }: ReplyFormProps) {
  const form = useRef<HTMLFormElement>(null);
  const open = screen !== undefined;
  const back = screen?.backReply ?? "";
  const home = screen?.homeReply ?? "";
  useEffect(() => {
    if (open) {
      form.current?.querySelector("input")?.focus();
    }
  }, [open]);
  return (
    <form
      ref={form}
      className="flex flex-col gap-2"
      onSubmit={(e) => {
        e.preventDefault();
        if (open) {
          onReply(text);
        }
      }}
    >
      <Field label={m.reply}>
        <Input
          value={text}
          dir="auto"
          autoComplete="off"
          spellCheck={false}
          disabled={!open}
          onChange={(e) => onText(e.target.value)}
        />
      </Field>
      <div className="flex flex-wrap gap-2">
        <Button type="submit" size="sm" disabled={!open}>
          {m.send}
        </Button>
        <Button type="button" size="sm" variant="secondary" disabled={back === ""} onClick={() => onReply(back)}>
          {m.back}
        </Button>
        <Button type="button" size="sm" variant="secondary" disabled={home === ""} onClick={() => onReply(home)}>
          {m.home}
        </Button>
      </div>
    </form>
  );
}

/**
 * The USSD simulator beside the canvas (STU-135): a phone that dials the saved draft and what a developer wants to know
 * about each screen. Everything works from the keyboard: Enter dials and replies, the reply field keeps the focus, and
 * Escape closes.
 */
export function SimulatorPanel(props: SimulatorPanelProps): ReactElement {
  const m = simulatorMessages(useLingui().i18n);
  const { phase, error, expired, busy, start, reply, hangUp } = useSimulator(props.client);
  const [chosen, setChosen] = useState({ environmentId: "", profile: "", locale: "" });
  const [dial, setDial] = useState("*847#");
  const [text, setText] = useState("");
  const dialForm = useRef<HTMLFormElement>(null);
  const screen = phase.kind === "screen" ? phase.screen : undefined;
  const open = screen !== undefined && screen.kind !== SimulatedScreenKind.END;
  const ended = screen !== undefined && !open;
  const environmentId = chosen.environmentId || (props.environments[0]?.value ?? "");

  const call = (next: Partial<typeof chosen> = {}) => {
    setText("");
    void start({ appId: props.appId, dial, ...chosen, environmentId, ...next });
  };
  // A setting counts from the first screen, so a session that runs begins again with it.
  const change = (next: Partial<typeof chosen>) => {
    setChosen({ ...chosen, ...next });
    if (screen !== undefined) {
      call(next);
    }
  };
  const answer = (value: string) => {
    if (busy) {
      return;
    }
    // What was typed may be a PIN: it leaves the field at once.
    setText("");
    void reply(value);
  };
  // The reply field is off after the last screen; the focus goes on to Restart.
  useEffect(() => {
    if (ended) {
      dialForm.current?.querySelector("button")?.focus();
    }
  }, [ended]);

  return (
    <section
      aria-label={m.title}
      className="simulator-panel canvas-panel canvas-side glass"
      onKeyDown={(e) => {
        if (e.key === "Escape" && !e.defaultPrevented) {
          e.stopPropagation();
          props.onClose();
        }
      }}
    >
      <header className="flex items-start justify-between gap-2">
        <div className="flex flex-col gap-1">
          <h2 className="text-section">{m.title}</h2>
          <p className="text-caption text-muted-foreground">{m.caption}</p>
        </div>
        <Button size="sm" variant="ghost" aria-label={m.close} onClick={props.onClose}>
          <Icon name="x" size="pill" />
        </Button>
      </header>
      <div className="grid grid-cols-2 gap-2">
        <Field label={m.profile}>
          <Select
            value={chosen.profile || NONE}
            options={[{ value: NONE, label: m.defaultProfile }, ...props.profiles]}
            onValueChange={(v) => change({ profile: v === NONE ? "" : v })}
          />
        </Field>
        <Field label={m.language}>
          <Select
            value={chosen.locale || NONE}
            options={[{ value: NONE, label: m.languageUnset }, ...props.locales]}
            onValueChange={(v) => change({ locale: v === NONE ? "" : v })}
          />
        </Field>
        {props.environments.length > 1 && (
          <div className="col-span-2">
            <Field label={m.environment}>
              <Select
                value={environmentId}
                options={[...props.environments]}
                onValueChange={(v) => change({ environmentId: v })}
              />
            </Field>
          </div>
        )}
      </div>
      <form
        ref={dialForm}
        className="flex flex-col gap-2"
        onSubmit={(e) => {
          e.preventDefault();
          call();
        }}
      >
        <Field label={m.dial} description={m.dialHint}>
          <Input value={dial} dir="ltr" autoComplete="off" onChange={(e) => setDial(e.target.value)} />
        </Field>
        <div className="flex gap-2">
          <Button type="submit" size="sm" disabled={dial.trim() === "" || environmentId === ""}>
            {screen === undefined ? m.call : m.restart}
          </Button>
          <Button type="button" size="sm" variant="secondary" disabled={!open} onClick={hangUp}>
            {m.hangUp}
          </Button>
        </div>
      </form>
      <div className="simulator-phone" aria-busy={busy}>
        <Display phase={phase} lang={chosen.locale} m={m} />
        <ReplyForm screen={open ? screen : undefined} text={text} onText={setText} onReply={answer} m={m} />
      </div>
      {expired && (
        <p role="alert" className="text-caption">
          {m.expired}
        </p>
      )}
      {error !== null && (
        <p role="alert" className="text-caption text-danger">
          {withReason(m.failed, error)}
        </p>
      )}
      {phase.kind === "invalid" && <DraftErrors diagnostics={phase.diagnostics} />}
      {screen !== undefined && <ScreenFacts screen={screen} nodeAction={props.nodeAction} />}
    </section>
  );
}
