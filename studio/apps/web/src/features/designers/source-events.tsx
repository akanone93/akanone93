// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { Field, Select } from "@plux/ui";
import type { ReactElement } from "react";
import { FieldGrid } from "../../components/editor-sheet.tsx";
import { FoldCard } from "../panels/fold.tsx";
import { problemText, useSource } from "./source-context.tsx";
import { NONE } from "./source-fields.tsx";
import { pointerOf, problemsAt } from "./source-model.ts";
import { eventsOf } from "./source-operations-model.ts";
import { isObject } from "./use-document.ts";

/** The value of the entry for a handler that carries its own steps, which the action editor or the JSON editor wrote. */
const INLINE = "+";

function EventField({ event }: { readonly event: string }): ReactElement {
  const { source, problems, handlers, setHandler, graphs, canEdit, m } = useSource();
  const handler = handlers[event];
  const id = isObject(handler) && typeof handler["$graph"] === "string" ? handler["$graph"] : undefined;
  const inline = isObject(handler) && id === undefined;
  const labels = m as unknown as Readonly<Record<string, string>>;
  const label = labels[`event_${event}`] ?? event;
  const where = pointerOf(["triggers", "dataSources", String(source["name"] ?? ""), event]);
  const known = graphs.map((g) => ({ value: g.id, label: g.key }));
  return (
    <Field label={label} error={problemText(problemsAt(problems, where, true), m)}>
      <Select
        label={label}
        options={[
          { value: NONE, label: m.eventNothing },
          ...(inline ? [{ value: INLINE, label: m.eventInline }] : []),
          ...(id === undefined || known.some((g) => g.value === id) ? [] : [{ value: id, label: id }]),
          ...known,
        ]}
        value={id ?? (inline ? INLINE : NONE)}
        disabled={!canEdit}
        onValueChange={(v) => v !== INLINE && setHandler(event, v === NONE ? undefined : v)}
      />
    </Field>
  );
}

/** What runs when the source loads, fails, receives a message or replays a change: action graphs of the plugin (ACT-002). */
export function EventsSection(): ReactElement | null {
  const { source, problems, handlers, graphs, m } = useSource();
  const offered = eventsOf(source);
  const events = [...offered, ...Object.keys(handlers).filter((e) => !offered.includes(e))];
  if (events.length === 0) {
    return null;
  }
  const where = pointerOf(["triggers", "dataSources", String(source["name"] ?? "")]);
  const found = problemsAt(problems, where, true).length;
  const count = Object.keys(handlers).length;
  const note = found > 0 ? m.sectionProblems(found) : count > 0 ? m.sectionSet(count) : undefined;
  const stream = source["kind"] === "websocket" || source["kind"] === "sse";
  return (
    <FoldCard id="events" icon="play" title={m.events} label={m.events} bodyClassName="source-fold" note={note}>
      <p className="text-caption text-muted-foreground">{stream ? m.eventsStreamHelp : m.eventsHelp}</p>
      {graphs.length === 0 && <p className="text-caption text-muted-foreground">{m.eventsNoGraphs}</p>}
      <FieldGrid>
        {events.map((event) => (
          <EventField key={event} event={event} />
        ))}
      </FieldGrid>
    </FoldCard>
  );
}
