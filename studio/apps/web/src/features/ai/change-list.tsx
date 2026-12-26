// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import type { AiChange, AiConflict } from "@plux/api";
import { Icon } from "@plux/ui";
import { Badge } from "@plux/ui/components/badge";
import { Checkbox } from "@plux/ui/components/checkbox";
import { type ReactElement, useId, useMemo } from "react";
import type { AiMessages } from "./ai.messages.ts";
import { type ChangeGroup, nodeOf } from "./model.ts";
import { describe } from "./words.ts";

export interface ChangeListProps {
  readonly groups: readonly ChangeGroup[];
  readonly chosen: ReadonlySet<number>;
  readonly conflicts: readonly AiConflict[];
  /** The type of each node, before and after. */
  readonly types: ReadonlyMap<string, string>;
  /** Whether the choice can change now. */
  readonly disabled: boolean;
  readonly onToggle: (group: number) => void;
  /** Shows a node or a new screen on the canvas; undefined for one that is not there. */
  readonly nodeAction: (id: string) => (() => void) | undefined;
  readonly m: AiMessages;
}

/** One change: what it does, the values before and after, and why it no longer fits when it does not. */
function Change(
  props: Pick<ChangeListProps, "types" | "nodeAction" | "m"> & {
    readonly change: AiChange;
    readonly conflict: string | undefined;
  },
): ReactElement {
  const { change, m } = props;
  const words = describe(change, props.types, m);
  const show = props.nodeAction(nodeOf(change));
  return (
    <div className="ai-change">
      {show === undefined ? (
        <span>{words.title}</span>
      ) : (
        <button type="button" className="ai-change-show" aria-label={m.showChange(words.title)} onClick={show}>
          {words.title}
        </button>
      )}
      {words.detail !== undefined && <span className="ai-change-detail">{words.detail}</span>}
      {props.conflict !== undefined && (
        <span className="ai-change-conflict">
          <Icon name="warning" size="pill" />
          {m.conflict(props.conflict)}
        </span>
      )}
    </div>
  );
}

/**
 * The proposed changes by the groups that are accepted together (AI-005), each to choose or leave out. Those relevant
 * for security come first, not chosen, with the reason why each needs a decision of its own (AI-042).
 */
export function ChangeList(props: ChangeListProps): ReactElement {
  const { m } = props;
  const id = useId();
  const reasons = useMemo(() => new Map(props.conflicts.map((c) => [c.change, c.reason])), [props.conflicts]);
  return (
    <ul className="ai-changes">
      {props.groups.map((g) => (
        <li key={g.id} className="ai-group" data-decide={g.security.length > 0 || undefined}>
          <Checkbox
            checked={props.chosen.has(g.id)}
            disabled={props.disabled}
            aria-labelledby={`${id}-${g.id}`}
            aria-describedby={g.security.length > 0 ? `${id}-${g.id}-why` : undefined}
            onCheckedChange={() => props.onToggle(g.id)}
          />
          <div className="flex min-w-0 flex-1 flex-col gap-1">
            <div id={`${id}-${g.id}`} className="flex flex-col gap-1">
              {g.changes.map((c) => (
                <Change
                  key={c.id}
                  change={c}
                  conflict={reasons.get(c.id)}
                  types={props.types}
                  nodeAction={props.nodeAction}
                  m={m}
                />
              ))}
            </div>
            {g.security.length > 0 && (
              <div id={`${id}-${g.id}-why`} className="flex flex-col items-start gap-1">
                <Badge variant="destructive">
                  <Icon name="shield" />
                  {m.decide}
                </Badge>
                {g.security.map((reason) => (
                  <p key={reason} className="text-xs text-muted-foreground">
                    {reason}
                  </p>
                ))}
              </div>
            )}
          </div>
        </li>
      ))}
    </ul>
  );
}
