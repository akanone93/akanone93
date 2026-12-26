// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { useLingui } from "@lingui/react";
import type { Document } from "@plux/api";
import { Button, Dialog, Icon, Select } from "@plux/ui";
import { type ReactElement, useMemo } from "react";
import { sourceMessages } from "../designers/source.messages.ts";
import { TypePicker } from "../designers/source-fields.tsx";
import { useDocumentValue } from "../designers/use-document.ts";
import { useCanEdit, useEditSession } from "../editor/editor-provider.tsx";
import { CommitText } from "../panels/commit-text.tsx";
import { documentJson } from "../plugin-canvas/plugin-model.ts";
import { baseTypes, declaredTypes } from "../state-designer/state-model.ts";
import { hostEventsMessages } from "./host-events.messages.ts";
import {
  addField,
  addHostEvent,
  directions,
  freshHostName,
  type HostEvent,
  hostEventsOf,
  hostNameProblem,
  removeField,
  removeHostEvent,
  renameHostEvent,
  sentIn,
  setDirection,
  setField,
} from "./host-events.ts";

type Messages = ReturnType<typeof hostEventsMessages>;
type Edit = (recipe: ReturnType<typeof addHostEvent>) => void;

/** Why a name cannot be taken, in words. */
const nameError =
  (others: readonly string[], m: Messages) =>
  (name: string): string | undefined => {
    const problem = hostNameProblem(name, others);
    return problem === undefined ? undefined : problem === "form" ? m.nameForm : m.nameTaken(name);
  };

/** The values a host event carries, each with its name and type. */
function Fields(p: {
  readonly event: HostEvent;
  readonly types: readonly string[];
  readonly canEdit: boolean;
  readonly m: Messages;
  readonly edit: Edit;
}): ReactElement {
  const { event, m, canEdit, edit } = p;
  const sm = sourceMessages(useLingui().i18n);
  const names = event.fields.map((f) => f.name);
  return (
    <>
      {event.fields.map((f, i) => (
        <div
          // biome-ignore lint/suspicious/noArrayIndexKey: fields are edited by position; a rename keeps the row
          key={i}
          className="flex flex-col gap-1.5 rounded-lg border border-border p-2"
        >
          <div className="flex items-start gap-2">
            <div className="min-w-0 flex-1">
              <CommitText
                label={m.fieldName}
                value={f.name}
                readOnly={!canEdit}
                mono
                error={nameError(
                  names.filter((_, j) => j !== i),
                  m,
                )}
                onCommit={(name) => edit(setField(event.name, i, { name }))}
              />
            </div>
            <Button
              variant="ghost"
              size="sm"
              aria-label={m.removeField(f.name)}
              disabled={!canEdit}
              onClick={() => edit(removeField(event.name, i))}
            >
              <Icon name="trash" />
            </Button>
          </div>
          <TypePicker
            label={m.fieldType}
            value={f.type}
            names={p.types}
            disabled={!canEdit}
            m={sm}
            onChange={(type) => type !== undefined && edit(setField(event.name, i, { type }))}
          />
        </div>
      ))}
      <div>
        <Button
          variant="ghost"
          size="sm"
          aria-label={m.addFieldTo(event.name)}
          disabled={!canEdit}
          onClick={() => edit(addField(event.name, { name: freshHostName("field", names), type: "string" }))}
        >
          <Icon name="plus" />
          {m.addField}
        </Button>
      </div>
    </>
  );
}

/**
 * The events the app and its host send each other (`app.json` › `hostEvents`, HST-013), on the app canvas: added,
 * named, given a direction and fields, and removed through the app canvas's edit session. An event that a plugin's
 * step sends keeps its name and stays, since this session cannot change the plugin.
 */
export function AppHostEvents(props: {
  /** The app's own documents, which the app canvas's session edits, and the whole project's. */
  readonly documents: readonly Document[] | undefined;
  readonly project: readonly Document[] | undefined;
  readonly onClose: () => void;
}): ReactElement {
  const m = hostEventsMessages(useLingui().i18n);
  const session = useEditSession();
  const canEdit = useCanEdit();
  const { path, value } = useDocumentValue(props.documents, "app.json");
  const events = useMemo(() => hostEventsOf(value), [value]);
  const types = useMemo(() => [...declaredTypes(value), ...baseTypes], [value]);
  const { project } = props;
  const sent = useMemo(
    () => sentIn((project ?? []).filter((d) => d.path !== "app.json").map((d) => documentJson(d))),
    [project],
  );
  const names = events.map((e) => e.name);
  const edit: Edit = (recipe) => {
    if (path !== undefined) {
      session.edit(path, recipe, { group: `host-events:${crypto.randomUUID()}` });
    }
  };
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && props.onClose()}
      title={m.title}
      description={m.intro}
      labels={{ close: m.close }}
      icon="lightning"
      size="lg"
    >
      <div className="flex flex-col gap-3">
        {events.length === 0 && <p className="text-body text-muted-foreground">{m.none}</p>}
        <ul className="flex flex-col gap-2">
          {events.map((e, i) => {
            const used = sent.has(e.name);
            // Whether a plugin sends an event is only known with every plugin of the app.
            const free = canEdit && project !== undefined && !used;
            return (
              <li
                // biome-ignore lint/suspicious/noArrayIndexKey: events are edited by position; a rename keeps the row
                key={i}
              >
                <fieldset className="sheet-card-row">
                  <legend className="px-1 text-sm font-medium">{e.name}</legend>
                  <div className="flex items-start gap-2">
                    <div className="min-w-0 flex-1">
                      <CommitText
                        label={m.name}
                        value={e.name}
                        readOnly={!free}
                        mono
                        error={nameError(
                          names.filter((_, j) => j !== i),
                          m,
                        )}
                        onCommit={(to) => edit(renameHostEvent(e.name, to))}
                      />
                    </div>
                    <Select
                      label={m.direction}
                      value={e.direction}
                      options={directions.map((d) => ({ value: d, label: m.directionOption(d) }))}
                      disabled={!canEdit}
                      onValueChange={(d) => edit(setDirection(e.name, directions.find((x) => x === d) ?? "toHost"))}
                    />
                    <Button
                      variant="ghost"
                      size="sm"
                      aria-label={m.remove(e.name)}
                      disabled={!free}
                      onClick={() => edit(removeHostEvent(e.name))}
                    >
                      <Icon name="trash" />
                    </Button>
                  </div>
                  {used && <p className="text-caption text-muted-foreground">{m.used}</p>}
                  <Fields event={e} types={types} canEdit={canEdit} m={m} edit={edit} />
                </fieldset>
              </li>
            );
          })}
        </ul>
        <div>
          <Button
            variant="secondary"
            size="sm"
            disabled={!canEdit || path === undefined}
            onClick={() => edit(addHostEvent(freshHostName("hostEvent", names)))}
          >
            <Icon name="plus" />
            {m.add}
          </Button>
        </div>
      </div>
    </Dialog>
  );
}
