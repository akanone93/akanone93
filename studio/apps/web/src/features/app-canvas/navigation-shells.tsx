// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { Button, Field, Icon, Select } from "@plux/ui";
import { type ReactNode, useEffect, useId, useRef } from "react";
import { FieldGrid, SheetEmpty, SheetSection } from "../../components/editor-sheet.tsx";
import { isObject, type Json } from "../designers/use-document.ts";
import { IconField } from "../panels/icon-field.tsx";
import {
  keyFault,
  type LabelKind,
  labelAs,
  labelKind,
  listOf,
  type Navigation,
  newShell,
  newTab,
  type Shell,
  type ShellTab,
  shownText,
  type Translation,
} from "./app-navigation.model.ts";
import { CommitField, errorAt, type FormContext, PageField } from "./navigation-fields.tsx";

/** A shell has at least two tabs (`app.schema.json` › `shells`). */
const LEAST_TABS = 2;

type Write = (recipe: (nav: Json) => void) => void;
/** Changes the tabs of a shell's draft. */
type WriteTabs = (recipe: (tabs: Json[]) => void) => void;

/** A tab's label (NAV-006): its text, a translated one, or an expression over the app's state and flags. */
function LabelFields(props: {
  readonly form: FormContext;
  readonly label: unknown;
  readonly pointer: string;
  readonly translations: readonly Translation[];
  readonly onChange: (label: unknown) => void;
}): ReactNode {
  const { form, label, translations } = props;
  const { m } = form;
  const kind = labelKind(label);
  const error = errorAt(form, props.pointer);
  const kinds: readonly { readonly value: LabelKind; readonly label: string }[] = [
    { value: "text", label: m.kindText },
    ...(translations.length > 0 || kind === "translation"
      ? [{ value: "translation" as const, label: m.kindTranslation }]
      : []),
    { value: "expression", label: m.kindExpression },
  ];
  const id = isObject(label) && typeof label["$t"] === "string" ? label["$t"] : "";
  const known = translations.some((t) => t.id === id);
  return (
    <>
      <Field label={m.labelKind}>
        <Select
          label={m.labelKind}
          value={kind}
          options={kinds}
          disabled={!form.canEdit}
          onValueChange={(v) => {
            const next = kinds.find((k) => k.value === v)?.value;
            if (next !== undefined && next !== kind) {
              props.onChange(labelAs(next, label, translations));
            }
          }}
        />
      </Field>
      {kind === "translation" ? (
        <Field label={m.label} error={error}>
          <Select
            label={m.label}
            value={id}
            disabled={!form.canEdit}
            options={[
              ...(known ? [] : [{ value: id, label: id }]),
              ...translations.map((t) => ({
                value: t.id,
                label: t.text === "" ? t.key : m.translationOption(t.key, t.text),
              })),
            ]}
            onValueChange={(v) => props.onChange({ $t: v })}
          />
        </Field>
      ) : (
        <CommitField
          key={kind}
          label={m.label}
          prose={kind === "text"}
          value={kind === "expression" && isObject(label) ? String(label["$expr"]) : shownText(label, translations)}
          fault={(text) => (kind === "expression" && text.trim() === "" ? m.labelNeeded : undefined)}
          error={error}
          canEdit={form.canEdit}
          onCommit={(text) => props.onChange(kind === "expression" ? { $expr: text } : text)}
        />
      )}
    </>
  );
}

/**
 * A tab's icon, one of either icon set. A group of its own rather than a `Field`, whose label would also name the
 * picker's search field.
 */
function TabIcon(props: {
  readonly form: FormContext;
  readonly icon: unknown;
  readonly pointer: string;
  readonly onChange: (icon: unknown) => void;
}): ReactNode {
  const { form, icon } = props;
  const { m } = form;
  const id = useId();
  const error = errorAt(form, props.pointer);
  const chosen = isObject(icon) && typeof icon["$expr"] === "string" ? icon["$expr"] : undefined;
  const note = error ?? (chosen === undefined ? undefined : m.iconExpression(chosen));
  return (
    <fieldset className="flex min-w-0 flex-col gap-2" aria-describedby={note === undefined ? undefined : id}>
      <legend className="float-start text-sm font-medium">{m.icon}</legend>
      <IconField
        name={m.icon}
        value={icon}
        required
        readOnly={!form.canEdit}
        onChange={props.onChange}
        onEnd={() => undefined}
      />
      {note !== undefined && (
        <p id={id} className={error === undefined ? "text-caption text-muted-foreground" : "text-sm text-destructive"}>
          {note}
        </p>
      )}
    </fieldset>
  );
}

function TabRow(props: {
  readonly form: FormContext;
  readonly shell: Shell;
  readonly tab: ShellTab;
  /** The tab's place among the shell's tabs as they are shown. */
  readonly index: number;
  readonly pointer: string;
  readonly translations: readonly Translation[];
  readonly write: WriteTabs;
  readonly onMove: (by: -1 | 1) => void;
}): ReactNode {
  const { form, shell, tab, index } = props;
  const { m } = form;
  const set = (field: string, value: unknown) =>
    props.write((tabs) => {
      const at = tabs[tab.at];
      if (at !== undefined) {
        at[field] = value;
      }
    });
  const others = shell.tabs.filter((t) => t.at !== tab.at).map((t) => t.key);
  return (
    <li aria-label={m.tabNamed(tab.key)} className="flex flex-col gap-3 rounded-lg border border-border p-3">
      <div className="flex items-center gap-1">
        <span className="min-w-0 flex-1 truncate font-mono text-xs" dir="ltr">
          {tab.key}
        </span>
        <Button
          variant="ghost"
          size="sm"
          data-move={`${index}:-1`}
          aria-label={m.moveUp(tab.key)}
          disabled={!form.canEdit || index === 0}
          onClick={() => props.onMove(-1)}
        >
          <Icon name="caret-up" />
        </Button>
        <Button
          variant="ghost"
          size="sm"
          data-move={`${index}:1`}
          aria-label={m.moveDown(tab.key)}
          disabled={!form.canEdit || index === shell.tabs.length - 1}
          onClick={() => props.onMove(1)}
        >
          <Icon name="caret-down" />
        </Button>
        <Button
          variant="ghost"
          size="sm"
          aria-label={m.removeTab(tab.key)}
          disabled={!form.canEdit || shell.tabs.length <= LEAST_TABS}
          onClick={() => props.write((tabs) => void tabs.splice(tab.at, 1))}
        >
          <Icon name="trash" />
        </Button>
      </div>
      <FieldGrid>
        <PageField
          form={form}
          label={m.page}
          route={tab.route}
          error={errorAt(form, `${props.pointer}/initialRoute`)}
          onPick={(route) => set("initialRoute", route)}
        />
        <CommitField
          label={m.tabKey}
          value={tab.key}
          fault={(text) => {
            const fault = keyFault(text, others);
            return fault === undefined ? undefined : fault === "taken" ? m.tabTaken : m.keyForm;
          }}
          error={errorAt(form, `${props.pointer}/key`)}
          canEdit={form.canEdit}
          onCommit={(text) => set("key", text)}
        />
        <LabelFields
          form={form}
          label={tab.label}
          pointer={`${props.pointer}/label`}
          translations={props.translations}
          onChange={(label) => set("label", label)}
        />
        <TabIcon form={form} icon={tab.icon} pointer={`${props.pointer}/icon`} onChange={(icon) => set("icon", icon)} />
      </FieldGrid>
    </li>
  );
}

function ShellPart(props: {
  readonly form: FormContext;
  readonly nav: Navigation;
  readonly shell: Shell;
  readonly translations: readonly Translation[];
  readonly write: Write;
}): ReactNode {
  const { form, shell, write } = props;
  const { m } = form;
  const pointer = `/navigation/shells/${shell.at}`;
  const others = props.nav.shells.filter((s) => s.at !== shell.at).map((s) => s.key);
  const onShell = (recipe: (shell: Json) => void) =>
    write((draft) => {
      const at = listOf(draft, "shells")[shell.at];
      if (isObject(at)) {
        recipe(at);
      }
    });
  const writeTabs: WriteTabs = (recipe) =>
    onShell((at) => {
      if (Array.isArray(at["tabs"])) {
        recipe(at["tabs"] as Json[]);
      }
    });
  // A moved tab keeps the focus on its button, so that it can be moved on with the keyboard.
  const list = useRef<HTMLUListElement>(null);
  const moved = useRef<{ readonly to: number; readonly by: -1 | 1 } | undefined>(undefined);
  useEffect(() => {
    const m = moved.current;
    if (m === undefined) {
      return;
    }
    moved.current = undefined;
    const button = (by: number) => list.current?.querySelector<HTMLButtonElement>(`[data-move="${m.to}:${by}"]`);
    const same = button(m.by);
    (same?.matches(":disabled, [aria-disabled=true]") === true ? button(-m.by) : same)?.focus();
  });
  const move = (index: number, by: -1 | 1) => {
    const from = shell.tabs[index]?.at;
    const to = shell.tabs[index + by]?.at;
    if (from === undefined || to === undefined) {
      return;
    }
    moved.current = { to: index + by, by };
    writeTabs((tabs) => {
      const [tab] = tabs.splice(from, 1);
      if (tab !== undefined) {
        tabs.splice(to, 0, tab);
      }
    });
  };
  const next = newTab(shell, form.targets);
  const own = form.problems.filter((p) => p.path === pointer || p.path === `${pointer}/tabs`);
  return (
    <section aria-label={m.shellNamed(shell.key)} className="flex flex-col gap-3">
      <div className="flex items-end gap-2">
        <div className="min-w-0 flex-1">
          <CommitField
            label={m.shellKey}
            value={shell.key}
            fault={(text) => {
              const fault = keyFault(text, others);
              return fault === undefined ? undefined : fault === "taken" ? m.shellTaken : m.keyForm;
            }}
            error={errorAt(form, `${pointer}/key`)}
            canEdit={form.canEdit}
            onCommit={(text) =>
              onShell((at) => {
                at["key"] = text;
              })
            }
          />
        </div>
        <Button
          variant="ghost"
          aria-label={m.removeShell(shell.key)}
          disabled={!form.canEdit}
          onClick={() => write((draft) => void listOf(draft, "shells").splice(shell.at, 1))}
        >
          <Icon name="trash" />
        </Button>
      </div>
      {own.map((p) => (
        <p key={`${p.code}${p.message}`} className="text-caption text-destructive">
          {p.message}
        </p>
      ))}
      <ul ref={list} className="flex flex-col gap-3">
        {shell.tabs.map((tab, index) => (
          <TabRow
            key={tab.at}
            form={form}
            shell={shell}
            tab={tab}
            index={index}
            pointer={`${pointer}/tabs/${tab.at}`}
            translations={props.translations}
            write={writeTabs}
            onMove={(by) => move(index, by)}
          />
        ))}
      </ul>
      <div>
        <Button
          variant="secondary"
          disabled={!form.canEdit || next === undefined}
          onClick={() => next !== undefined && writeTabs((tabs) => void tabs.push(next))}
        >
          <Icon name="plus" />
          {m.addTab(shell.key)}
        </Button>
      </div>
    </section>
  );
}

/** The app's tabbed shells (NAV-005, NAV-006): each a key and its tabs in order. */
export function Shells(props: {
  readonly form: FormContext;
  readonly nav: Navigation;
  readonly translations: readonly Translation[];
  readonly write: Write;
}): ReactNode {
  const { form, nav, write } = props;
  const { m } = form;
  const next = newShell(
    nav.shells.map((s) => s.key),
    form.targets,
  );
  return (
    <SheetSection title={m.shells} description={m.shellsHelp} icon="columns">
      {nav.shells.length === 0 && (
        <SheetEmpty icon="columns" title={m.noShells} {...(next === undefined ? { text: m.shellNeeds } : {})} />
      )}
      {nav.shells.map((shell) => (
        <ShellPart key={shell.at} form={form} nav={nav} shell={shell} translations={props.translations} write={write} />
      ))}
      <div>
        <Button
          variant="secondary"
          disabled={!form.canEdit || next === undefined}
          onClick={() => next !== undefined && write((draft) => void listOf(draft, "shells").push(next))}
        >
          <Icon name="plus" />
          {m.addShell}
        </Button>
      </div>
    </SheetSection>
  );
}
