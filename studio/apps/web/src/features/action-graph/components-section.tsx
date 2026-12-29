// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { useLingui } from "@lingui/react";
import type { Document } from "@plux/api";
import { Button, Dialog, Icon, TypeTag } from "@plux/ui";
import { type ReactElement, useMemo, useState } from "react";
import { sourceMessages } from "../designers/source.messages.ts";
import { TypePicker } from "../designers/source-fields.tsx";
import { useCanEdit, useContents, useEditSession } from "../editor/editor-provider.tsx";
import { CommitText } from "../panels/commit-text.tsx";
import { documentJson } from "../plugin-canvas/plugin-model.ts";
import { baseTypes, declaredTypes } from "../state-designer/state-model.ts";
import { componentEventsMessages } from "./component-events.messages.ts";
import {
  addEvent,
  type ComponentInfo,
  componentsIn,
  type DeclaredEvent,
  eventNameProblem,
  freshEventName,
  namesEvent,
  removeEvent,
  renameEvent,
  setEventPayload,
} from "./declared-events.ts";

type Messages = ReturnType<typeof componentEventsMessages>;

/** One declared event: its name, the type of what it carries, and its removal. */
function EventCard(p: {
  readonly event: DeclaredEvent;
  readonly others: readonly string[];
  readonly types: readonly string[];
  readonly canEdit: boolean;
  readonly m: Messages;
  readonly onRename: (name: string) => void;
  readonly onPayload: (type: string | undefined) => void;
  readonly onRemove: () => void;
}): ReactElement {
  const { event, m, canEdit } = p;
  const sm = sourceMessages(useLingui().i18n);
  return (
    <li className="page-param">
      <div className="page-param-head">
        <CommitText
          label={m.name}
          value={event.name}
          readOnly={!canEdit}
          mono
          error={(t) => {
            const problem = eventNameProblem(t, p.others);
            return problem === "form" ? m.nameForm : problem === "taken" ? m.nameTaken(t) : undefined;
          }}
          onCommit={p.onRename}
        />
        <Button variant="ghost" size="sm" aria-label={m.remove(event.name)} disabled={!canEdit} onClick={p.onRemove}>
          <Icon name="trash" />
        </Button>
      </div>
      <TypePicker
        label={m.payload}
        value={event.payload ?? ""}
        names={p.types}
        disabled={!canEdit}
        optional
        m={sm}
        onChange={p.onPayload}
      />
    </li>
  );
}

/**
 * The plugin's own components in the Editors pane, and the events each declares (SCH-030): added, named, given a
 * payload type and removed in the component's document, by the canvas's edit session under its lock. A rename takes
 * the steps that emit the event and the handlers of the component's instances in the plugin along, as one undo step.
 */
export function ComponentsSection(props: {
  /** The plugin's documents, and the whole app's for the types the app declares. */
  readonly documents: readonly Document[] | undefined;
  readonly appDocuments: readonly Document[] | undefined;
  /** Opens the action graph editor on the widgets of a component. */
  readonly onOpenActions: (path: string) => void;
}): ReactElement {
  const m = componentEventsMessages(useLingui().i18n);
  const session = useEditSession();
  const canEdit = useCanEdit();
  const local = useContents();
  const [open, setOpen] = useState<string | undefined>(undefined);
  const docs = useMemo(
    () => (props.documents ?? []).map((d) => ({ path: d.path, json: local[d.path] ?? documentJson(d) })),
    [props.documents, local],
  );
  const components = useMemo(() => componentsIn(docs), [docs]);
  const app = props.appDocuments?.find((d) => d.path === "app.json");
  const types = useMemo(
    () => [
      ...declaredTypes(...docs.map((d) => d.json), app === undefined ? undefined : documentJson(app)),
      ...baseTypes,
    ],
    [docs, app],
  );
  const shown = components.find((c) => c.path === open);

  const edit = (path: string, recipe: ReturnType<typeof addEvent>) =>
    session.edit(path, recipe, { group: `component-events:${crypto.randomUUID()}` });
  const rename = (component: ComponentInfo, from: string, to: string) => {
    const step = `component-events:${crypto.randomUUID()}`;
    for (const d of docs.filter((x) => namesEvent(x.json, component.id, from))) {
      session.edit(d.path, renameEvent(component.id, from, to), { group: step, step });
    }
  };

  return (
    <section aria-label={m.heading} className="flex flex-col gap-1">
      <h4 className="ps-0.5 text-xs font-semibold text-muted-foreground">
        {m.heading} <span className="sheet-count">{components.length}</span>
      </h4>
      {components.length === 0 && <p className="prop-note">{m.none}</p>}
      <ul className="flex flex-col">
        {components.map((c) => (
          <li key={c.path} className="flex items-center">
            <button
              type="button"
              className="sheet-item min-w-0 flex-1"
              aria-label={m.edit(c.name)}
              onClick={() => setOpen(c.path)}
            >
              <Icon name="component" size="pill" />
              <span className="min-w-0 flex-1 truncate text-start text-xs">{c.name}</span>
              <TypeTag>{m.count(c.events.length)}</TypeTag>
            </button>
            <Button
              size="sm"
              variant="ghost"
              aria-label={m.actions(c.name)}
              onClick={() => props.onOpenActions(c.path)}
            >
              <Icon name="flow-arrow" />
            </Button>
          </li>
        ))}
      </ul>
      {shown !== undefined && (
        <Dialog
          open
          onOpenChange={(o) => !o && setOpen(undefined)}
          title={m.title(shown.name)}
          description={m.intro}
          labels={{ close: m.close }}
          icon="component"
        >
          <div className="flex flex-col gap-3">
            {shown.events.length === 0 && <p className="page-note">{m.noEvents}</p>}
            <ul className="page-params">
              {shown.events.map((e, i) => (
                <EventCard
                  // biome-ignore lint/suspicious/noArrayIndexKey: events are edited by position; a rename keeps the row
                  key={i}
                  event={e}
                  others={shown.events.filter((_, j) => j !== i).map((o) => o.name)}
                  types={types}
                  canEdit={canEdit}
                  m={m}
                  onRename={(to) => rename(shown, e.name, to)}
                  onPayload={(type) => edit(shown.path, setEventPayload(e.name, type))}
                  onRemove={() => edit(shown.path, removeEvent(e.name))}
                />
              ))}
            </ul>
            <div>
              <Button
                variant="secondary"
                size="sm"
                disabled={!canEdit}
                onClick={() => edit(shown.path, addEvent(freshEventName(shown.events)))}
              >
                <Icon name="plus" />
                {m.add}
              </Button>
            </div>
          </div>
        </Dialog>
      )}
    </section>
  );
}
