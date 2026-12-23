// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { Button, Field, Icon, Input, Select } from "@plux/ui";
import type { Problem } from "@plux/validator";
import { type ReactNode, useState } from "react";
import type { AppNavigationMessages } from "./app-navigation.messages.ts";
import { findingsAt, type Target } from "./app-navigation.model.ts";

/** What every part of the form reads: whether it may change, the findings on the document and the app's pages. */
export interface FormContext {
  readonly canEdit: boolean;
  readonly problems: readonly Problem[];
  readonly targets: readonly Target[];
  readonly m: AppNavigationMessages;
}

/** The findings on a value, as its field shows them. */
export function errorAt(form: FormContext, pointer: string): string | undefined {
  const found = findingsAt(form.problems, pointer);
  return found.length === 0 ? undefined : found.map((p) => p.message).join(" ");
}

/**
 * A text that is written when the field loses the focus or on Enter, and only in a form the server takes: until then
 * the field says what is wrong with it. Escape takes the typing back. With nothing typed it shows the findings.
 */
export function CommitField(props: {
  readonly label: string;
  readonly value: string;
  readonly fault: (text: string) => string | undefined;
  readonly error: string | undefined;
  readonly canEdit: boolean;
  /** A text people read, in the direction of its language; anything else is code. */
  readonly prose?: boolean;
  readonly onCommit: (text: string) => void;
}): ReactNode {
  const { value } = props;
  const [typed, setTyped] = useState<string | undefined>(undefined);
  const text = typed ?? value;
  const changed = typed !== undefined && typed !== value;
  const fault = changed ? props.fault(text) : undefined;
  const commit = () => {
    if (changed && fault === undefined) {
      props.onCommit(text);
    }
    if (fault === undefined) {
      setTyped(undefined);
    }
  };
  return (
    <Field label={props.label} error={fault ?? (changed ? undefined : props.error)}>
      <Input
        value={text}
        dir={props.prose === true ? "auto" : "ltr"}
        spellCheck={props.prose === true}
        disabled={!props.canEdit}
        onChange={(e) => setTyped(e.currentTarget.value)}
        onBlur={commit}
        onKeyDown={(e) => {
          if (e.key === "Enter") {
            commit();
          } else if (e.key === "Escape" && typed !== undefined) {
            e.stopPropagation();
            setTyped(undefined);
          }
        }}
      />
    </Field>
  );
}

const optionOf = (t: Target, m: AppNavigationMessages) => ({
  value: t.route,
  label: t.page === undefined ? m.nativeOption(t.route) : m.pageOption(t.page.plugin, t.page.title, t.route),
});

/** The value of a select's first option that stands for no page: no route name has this form. */
const NO_PAGE = "-";

/** A page of the app, picked by its plugin and title; a route no page has any more stays shown. */
export function PageField(props: {
  readonly form: FormContext;
  readonly label: string;
  readonly route: string;
  /** Only the pages of the app, not its native screens: what a deep link opens. */
  readonly pagesOnly?: boolean;
  /** Offered first, for no page. */
  readonly none?: string;
  readonly description?: ReactNode;
  readonly error?: string | undefined;
  readonly onPick: (route: string) => void;
}): ReactNode {
  const { m } = props.form;
  const targets = props.form.targets.filter((t) => props.pagesOnly !== true || t.page !== undefined);
  const gone = props.route !== "" && !targets.some((t) => t.route === props.route);
  return (
    <Field
      label={props.label}
      error={props.error}
      {...(props.description === undefined ? {} : { description: props.description })}
    >
      <Select
        label={props.label}
        value={props.route === "" && props.none !== undefined ? NO_PAGE : props.route}
        placeholder={m.choosePage}
        disabled={!props.form.canEdit}
        options={[
          ...(props.none === undefined ? [] : [{ value: NO_PAGE, label: props.none }]),
          ...(gone ? [{ value: props.route, label: m.missingOption(props.route) }] : []),
          ...targets.map((t) => optionOf(t, m)),
        ]}
        onValueChange={(v) => props.onPick(v === NO_PAGE ? "" : v)}
      />
    </Field>
  );
}

/** A list of short values, each removable, with a field that adds one more in a form the server takes. */
export function ValueList(props: {
  readonly form: FormContext;
  readonly title: string;
  readonly none: string;
  readonly values: readonly string[];
  /** The list's place in the document, for the findings on its values. */
  readonly pointer: string;
  readonly newLabel: string;
  readonly addLabel: string;
  readonly removeLabel: (value: string) => string;
  readonly fault: (value: string) => string | undefined;
  readonly onAdd: (value: string) => void;
  readonly onRemove: (at: number) => void;
}): ReactNode {
  const { form } = props;
  const [text, setText] = useState("");
  const fault = text === "" ? undefined : props.fault(text);
  const add = () => {
    if (text !== "" && fault === undefined) {
      props.onAdd(text);
      setText("");
    }
  };
  return (
    <section aria-label={props.title} className="flex flex-col gap-2">
      <h4 className="text-xs font-semibold">{props.title}</h4>
      {props.values.length === 0 && <p className="text-caption text-muted-foreground">{props.none}</p>}
      <ul className="flex flex-col gap-1">
        {props.values.map((value, at) => {
          const error = errorAt(form, `${props.pointer}/${at}`);
          return (
            <li key={value} className="flex flex-wrap items-center gap-2">
              <span className="font-mono text-xs" dir="ltr">
                {value}
              </span>
              <Button
                variant="ghost"
                size="sm"
                aria-label={props.removeLabel(value)}
                disabled={!form.canEdit}
                onClick={() => props.onRemove(at)}
              >
                <Icon name="trash" />
              </Button>
              {error !== undefined && <p className="text-caption text-destructive">{error}</p>}
            </li>
          );
        })}
      </ul>
      <Field label={props.newLabel} error={fault}>
        <Input
          value={text}
          dir="ltr"
          disabled={!form.canEdit}
          onChange={(e) => setText(e.currentTarget.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") {
              add();
            }
          }}
        />
      </Field>
      <div>
        <Button variant="secondary" disabled={!form.canEdit || text === "" || fault !== undefined} onClick={add}>
          <Icon name="plus" />
          {props.addLabel}
        </Button>
      </div>
    </section>
  );
}
