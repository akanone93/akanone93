// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { Icon, type IconName, Tooltip } from "@plux/ui";
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@plux/ui/components/collapsible";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@plux/ui/components/tabs";
import { memo, type ReactElement, type ReactNode, useCallback, useState } from "react";
import { useHandler } from "../../lib/steady.ts";
import { useFold } from "./fold.tsx";

/** A per-viewer switch kept in this browser (a folded dock, a closed section); it falls back when storage is blocked. */
export function useStoredFlag(key: string, initial: boolean): [boolean, (next: boolean) => void] {
  const [value, setValue] = useState(() => {
    try {
      const raw = globalThis.localStorage?.getItem(key);
      return raw === null || raw === undefined ? initial : raw === "1";
    } catch {
      return initial;
    }
  });
  // Stable across renders: an effect that lists it as a dependency must not run on every render (the inspector's tab
  // request was applied again on each render, so after "Page settings" no other tab could be chosen).
  const set = useCallback(
    (next: boolean) => {
      setValue(next);
      try {
        globalThis.localStorage?.setItem(key, next ? "1" : "0");
      } catch {
        // Storage blocked: the switch holds for this page only.
      }
    },
    [key],
  );
  return [value, set];
}

/** One pane of a dock: its tab on the rail (icon, short name) and what it shows. */
export interface Pane {
  readonly value: string;
  readonly label: string;
  readonly icon: IconName;
  /** A short figure on the pane's tab, such as how many screens or problems it lists. */
  readonly meta?: string;
  /** Controls that stay at the top of the pane while its body scrolls (search, filters). */
  readonly toolbar?: ReactNode;
  readonly panel: ReactNode;
}

/** A pane's tab on the rail: it changes with its name and figure, not with what its pane shows. */
const RailTab = memo(function RailTab(
  p: Pick<Pane, "value" | "label" | "icon"> & { readonly meta: string | undefined; readonly onPick: () => void },
): ReactElement {
  return (
    <TabsTrigger value={p.value} className="dock-rail-tab" onClick={p.onPick}>
      <Icon name={p.icon} />
      <span className="dock-rail-label">{p.label}</span>
      {p.meta !== undefined && p.meta !== "0" && (
        <span className="dock-rail-meta" aria-hidden="true">
          {p.meta}
        </span>
      )}
    </TabsTrigger>
  );
});

/** The button in a dock's header that folds it to its rail. */
const FoldButton = memo(function FoldButton(p: {
  readonly side: "start" | "end";
  readonly label: string;
  readonly onFold: () => void;
}): ReactElement {
  return (
    <Tooltip content={p.label}>
      <button type="button" className="dock-fold" aria-label={p.label} onClick={p.onFold}>
        <Icon name={p.side === "start" ? "panel-start-close" : "panel-end-close"} />
      </button>
    </Tooltip>
  );
});

/**
 * A dock as a design tool lays it out: a bold rail on the primary colour along the dock's start (the editor's mark on
 * top, a labelled tab per pane, the open one raised in white), and beside it the dock's header (which editor, what it
 * edits) over the open pane. Arrow keys move along the rail.
 */
export function DockTabs({
  panes,
  value,
  defaultValue,
  onValueChange,
  mark,
  head,
  folded = false,
  onFold,
  foldLabel,
  unfoldLabel,
  side = "start",
}: {
  readonly panes: readonly Pane[];
  readonly value?: string;
  readonly defaultValue: string;
  readonly onValueChange?: (value: string) => void;
  /** The editor's mark at the top of the rail. */
  readonly mark: IconName;
  /** The dock's header: the editor's name and what it edits. */
  readonly head: ReactNode;
  /** Folded, the dock is its rail alone; a tab on the rail opens it again. */
  readonly folded?: boolean;
  readonly onFold?: (folded: boolean) => void;
  /** The name of the header's fold button. */
  readonly foldLabel?: string;
  /** The name of the button outside the folded dock that opens it again. */
  readonly unfoldLabel?: string;
  /** The dock's side: its rail runs along the canvas's outer edge, the start (left dock) or the end (right dock). */
  readonly side?: "start" | "end";
}): ReactElement {
  const change = useHandler((v: unknown) => {
    onValueChange?.(String(v));
    onFold?.(false);
  });
  const unfold = useHandler(() => folded && onFold?.(false));
  const fold = useHandler(() => onFold?.(true));
  return (
    <Tabs
      {...(value === undefined ? { defaultValue } : { value })}
      onValueChange={change}
      orientation="vertical"
      className="dock-tabs"
      data-side={side}
    >
      <div className="dock-rail-column">
        <span className="dock-mark" aria-hidden="true">
          <Icon name={mark} />
        </span>
        <TabsList variant="line" className="dock-rail">
          {panes.map((p) => (
            <RailTab key={p.value} value={p.value} label={p.label} icon={p.icon} meta={p.meta} onPick={unfold} />
          ))}
        </TabsList>
      </div>
      {folded && onFold !== undefined && unfoldLabel !== undefined && (
        <DockExpand side={side} label={unfoldLabel} onExpand={() => onFold(false)} />
      )}
      <div className="dock-main" hidden={folded}>
        <header className="dock-head">
          <div className="min-w-0 flex-1">{head}</div>
          {onFold !== undefined && foldLabel !== undefined && (
            <FoldButton side={side} label={foldLabel} onFold={fold} />
          )}
        </header>
        {panes.map((p) => (
          <TabsContent key={p.value} value={p.value} className="dock-pane">
            {p.toolbar !== undefined && <div className="dock-pane-toolbar">{p.toolbar}</div>}
            <div className="dock-pane-body">{p.panel}</div>
          </TabsContent>
        ))}
      </div>
    </Tabs>
  );
}

/**
 * The button outside a folded dock, beside its rail, that opens the dock again: the dock's own fold button stays in its
 * header, so folding is done from inside and unfolding from outside, on both sides and both canvases.
 */
export function DockExpand({
  side,
  label,
  onExpand,
}: {
  readonly side: "start" | "end";
  readonly label: string;
  readonly onExpand: () => void;
}): ReactElement {
  return (
    <Tooltip content={label}>
      <button type="button" className="dock-expand" data-side={side} aria-label={label} onClick={onExpand}>
        <Icon name={side === "start" ? "panel-start-open" : "panel-end-open"} />
      </button>
    </Tooltip>
  );
}

/**
 * A section of a pane that folds away: its icon, name, count and an optional action on the header line. In a list of
 * sections (`FoldList`), only the first opens at first (MR-3); `id` keeps the person's choice for it.
 */
export function DockSection({
  id,
  label,
  icon,
  count,
  defaultOpen = true,
  action,
  children,
}: {
  readonly id: string;
  readonly label: string;
  readonly icon: IconName;
  readonly count?: number;
  /** Open at first when the section stands alone, outside a list. */
  readonly defaultOpen?: boolean;
  readonly action?: ReactNode;
  readonly children: ReactNode;
}): ReactElement {
  const [open, setOpen] = useFold(id, defaultOpen);
  return (
    <Collapsible open={open} onOpenChange={setOpen} className="dock-section">
      <div className="dock-section-head">
        <CollapsibleTrigger className="dock-section-trigger">
          <Icon name="caret-down" size="pill" className="dock-section-caret" />
          <Icon name={icon} size="pill" />
          <span className="min-w-0 flex-1 truncate text-start">{label}</span>
          {count !== undefined && <span className="dock-section-count">{count}</span>}
        </CollapsibleTrigger>
        {action}
      </div>
      <CollapsibleContent className="dock-section-body">{children}</CollapsibleContent>
    </Collapsible>
  );
}
