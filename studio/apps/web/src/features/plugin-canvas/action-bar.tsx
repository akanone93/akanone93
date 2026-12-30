// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { useLingui } from "@lingui/react";
import { Button, Icon, type IconName, Menu, Popover, Tooltip } from "@plux/ui";
import {
  SelectContent,
  SelectGroup,
  SelectItem,
  SelectTrigger,
  SelectValue,
  Select as ShadcnSelect,
} from "@plux/ui/components/select";
import { Separator } from "@plux/ui/components/separator";
import { ToggleGroup, ToggleGroupItem } from "@plux/ui/components/toggle-group";
import { type KeyboardEvent, memo, type ReactNode, useMemo } from "react";
import { commandMessages } from "../../lib/commands/commands.messages.ts";
import { useOptionalCommands } from "../../lib/commands/index.ts";
import { aiMessages } from "../ai/ai.messages.ts";
import { appCanvasMessages } from "../app-canvas/app-canvas.messages.ts";
import { FollowedZoomControls } from "../app-canvas/canvas-chrome.tsx";
import { devicesMessages } from "../devices/devices.messages.ts";
import { historyMessages } from "../history/history.messages.ts";
import { simulatorMessages } from "../simulator/simulator.messages.ts";
import { navigationMessages } from "./navigation.messages.ts";
import { pluginCanvasMessages } from "./plugin-canvas.messages.ts";

export interface ActionBarProps {
  /** The pointer tool (select or hand) and its switch; the bar shows the switch only when given. */
  readonly tool?: "select" | "hand" | "interact";
  readonly onTool?: (tool: "select" | "hand" | "interact") => void;
  /** The Accessibility view (PC-31): focus order, touch targets and contrast marked on the screens. */
  readonly a11y?: boolean | undefined;
  readonly onA11y?: ((on: boolean) => void) | undefined;
  /** The Localisation view (PC-32): missing, untranslated and overflowing texts marked on the screens. */
  readonly l10n?: boolean | undefined;
  readonly onL10n?: ((on: boolean) => void) | undefined;
  /** The Size classes view (PC-33): each screen's size class and the widgets that change with it. */
  readonly sizes?: boolean | undefined;
  readonly onSizes?: ((on: boolean) => void) | undefined;
  /** Every widget's event, binding and component badges, not only the hovered and selected one's (#216). */
  readonly badges?: boolean | undefined;
  readonly onBadges?: ((on: boolean) => void) | undefined;
  /** Arrange by flow (#241): the screens laid out from the entry along the links, as the app canvas's Arrange. */
  readonly onArrange?: (() => void) | undefined;
  readonly percent: number;
  /** The canvas, whose zoom the percentage follows as it changes; `percent` stands until it starts. */
  readonly surface?: (() => { readonly viewport: { readonly zoom: number } } | null) | undefined;
  readonly onZoom: (factor: number) => void;
  readonly onFit: () => void;
  /** The map of the canvas, above the zoom controls (C5). */
  readonly viewMap?: ReactNode;
  readonly screens: readonly { readonly id: string; readonly title: string }[];
  readonly current: string | undefined;
  readonly onCurrent: (id: string) => void;
  readonly onNewScreen: () => void;
  /** Opens the history overlay (STU-069); hidden when absent. */
  readonly onHistory?: (() => void) | undefined;
  /** The preview controls: frame, theme, locale and text scale. */
  readonly preview?: ReactNode;
  readonly canSend?: boolean | undefined;
  readonly canPublish?: boolean | undefined;
  /** Opens the publish flow (A1). */
  readonly onPublish: () => void;
  readonly onScreenAction?: ((action: "rename" | "move" | "delete" | "experiment") => void) | undefined;
  /** Whether the screen menu offers a page experiment on the current screen (STU-103, build log row 329). */
  readonly canExperiment?: boolean | undefined;
  /** Sets the zoom back to 100 %; without it the bar zooms by the factor that gets there. */
  readonly onZoomReset?: (() => void) | undefined;
  /** The start of the bar: the way back, the app and the plugin. */
  readonly identity?: ReactNode;
  /** The end of the bar: selection, save state, problem counts and the theme switch. */
  readonly status?: ReactNode;
}

const focusable = "button:not([disabled]), [role=combobox]:not([disabled])";

/** Arrow keys, Home and End move focus along the controls of the bar (roving focus). */
function rove(event: KeyboardEvent<HTMLElement>): void {
  const keys = ["ArrowLeft", "ArrowRight", "Home", "End"];
  if (!keys.includes(event.key) || (event.target as HTMLElement).closest("[role=listbox]") !== null) {
    return;
  }
  const items = [...event.currentTarget.querySelectorAll<HTMLElement>(focusable)];
  const at = items.indexOf(event.target as HTMLElement);
  if (at < 0) {
    return;
  }
  const rtl = getComputedStyle(event.currentTarget).direction === "rtl";
  const step = (event.key === "ArrowRight") !== rtl ? 1 : -1;
  const next =
    event.key === "Home" ? 0 : event.key === "End" ? items.length - 1 : (at + step + items.length) % items.length;
  event.preventDefault();
  items[next]?.focus();
}

/** A thin rule between the groups of a bar. */
function Divider(): ReactNode {
  return <Separator orientation="vertical" className="mx-1 h-6" />;
}

/** An icon button of the bar, named by its tooltip and its accessible name. */
function BarButton(props: {
  readonly icon: IconName;
  readonly label: string;
  readonly onClick: () => void;
  readonly disabled?: boolean;
  /** The tooltip, when it says more than the label (a shortcut); the label when absent (#220: one tooltip, never two). */
  readonly hint?: string | undefined;
  /** A toggle's state; a plain button without it. */
  readonly pressed?: boolean | undefined;
}) {
  return (
    <Tooltip content={props.hint ?? props.label} side="bottom" disabledTrigger={props.disabled === true}>
      <Button
        size="sm"
        variant="ghost"
        aria-label={props.label}
        aria-pressed={props.pressed}
        data-pressed={props.pressed === true || undefined}
        disabled={props.disabled}
        onClick={props.onClick}
      >
        <Icon name={props.icon} size="capsule" />
      </Button>
    </Tooltip>
  );
}

/**
 * The pointer tools, the canvas's views — Accessibility, Localisation, Size classes and every widget's badges — and
 * Arrange by flow.
 */
function ToolsAndViews(props: BarToolsProps) {
  const { i18n } = useLingui();
  const m = pluginCanvasMessages(i18n);
  const zoomLabels = appCanvasMessages(i18n);
  return (
    <>
      <ToggleGroup
        aria-label={zoomLabels.tools}
        value={[props.tool ?? "select"]}
        onValueChange={(v) => {
          const next = v[0];
          if (next === "select" || next === "hand" || next === "interact") {
            props.onTool?.(next);
          }
        }}
        className="gap-0.5"
      >
        <Tooltip content={`${zoomLabels.toolSelect} (V)`} side="bottom">
          <ToggleGroupItem value="select" aria-label={zoomLabels.toolSelect} size="sm">
            <Icon name="cursor" size="capsule" />
          </ToggleGroupItem>
        </Tooltip>
        <Tooltip content={`${zoomLabels.toolHand} (H)`} side="bottom">
          <ToggleGroupItem value="hand" aria-label={zoomLabels.toolHand} size="sm">
            <Icon name="hand" size="capsule" />
          </ToggleGroupItem>
        </Tooltip>
        <Tooltip content={`${m.toolInteract} (I)`} side="bottom">
          <ToggleGroupItem value="interact" aria-label={m.toolInteract} size="sm">
            <Icon name="play" size="capsule" />
          </ToggleGroupItem>
        </Tooltip>
      </ToggleGroup>
      {props.onA11y !== undefined && (
        <BarButton
          icon="accessibility"
          label={m.a11yView}
          pressed={props.a11y === true}
          onClick={() => props.onA11y?.(props.a11y !== true)}
        />
      )}
      {props.onL10n !== undefined && (
        <BarButton
          icon="translate"
          label={m.l10nView}
          pressed={props.l10n === true}
          onClick={() => props.onL10n?.(props.l10n !== true)}
        />
      )}
      {props.onSizes !== undefined && (
        <BarButton
          icon="monitor"
          label={m.sizesView}
          pressed={props.sizes === true}
          onClick={() => props.onSizes?.(props.sizes !== true)}
        />
      )}
      {props.onBadges !== undefined && (
        <BarButton
          icon="lightning"
          label={m.badgesView}
          pressed={props.badges === true}
          onClick={() => props.onBadges?.(props.badges !== true)}
        />
      )}
      {props.onArrange !== undefined && (
        <BarButton icon="flow-arrow" label={navigationMessages(i18n).arrange} onClick={props.onArrange} />
      )}
      <Divider />
    </>
  );
}

/** A command as the registry has it now, for the buttons that run one: only they render as commands come, go and turn. */
function useBarCommand(id: string) {
  return useOptionalCommands()?.states.find((s) => s.command.id === id);
}

/** A button of the bar that runs a registered command. With `available`, that decides rather than the command's state. */
function BarCommand(props: {
  readonly icon: IconName;
  readonly label: string;
  readonly command: string;
  readonly available?: boolean;
}) {
  const state = useBarCommand(props.command);
  const on = props.available === undefined ? state?.enabled === true : props.available && state !== undefined;
  return <BarButton icon={props.icon} label={props.label} disabled={!on} onClick={() => void state?.command.run()} />;
}

/** Send to device: the paired devices show the plugin as it stands. */
function SendButton({ canSend }: { readonly canSend: boolean }) {
  const { i18n } = useLingui();
  const send = useBarCommand("device.send");
  const label = devicesMessages(i18n).sendAction;
  const off = !canSend || send === undefined;
  return (
    <Tooltip
      content={canSend ? label : commandMessages(i18n).missing("devsession.create")}
      side="bottom"
      disabledTrigger={off}
    >
      <Button size="sm" variant="secondary" aria-label={label} disabled={off} onClick={() => void send?.command.run()}>
        <Icon name="paper-plane-tilt" size="capsule" />
        <span className="bar-label">{pluginCanvasMessages(i18n).send}</span>
      </Button>
    </Tooltip>
  );
}

type BarToolsProps = Omit<
  ActionBarProps,
  "identity" | "status" | "viewMap" | "percent" | "surface" | "onZoom" | "onZoomReset" | "onFit"
>;

/** The tools in the centre of the bar; what stands beside them, and the zoom, change without them. */
const BarTools = memo(function BarTools(props: BarToolsProps) {
  const { i18n } = useLingui();
  const m = pluginCanvasMessages(i18n);
  const history = historyMessages(i18n).open;
  const devices = devicesMessages(i18n);
  const publishReason = props.canPublish ? undefined : commandMessages(i18n).missing("release.publish");
  const items = useMemo(() => props.screens.map((s) => ({ value: s.id, label: s.title })), [props.screens]);
  return (
    <div
      role="toolbar"
      aria-label={m.actionBar}
      onKeyDown={rove}
      className="plugin-topbar-tools canvas-panel canvas-bar glass pointer-events-auto flex min-w-0 items-center gap-0.5 p-1.5"
    >
      {props.tool !== undefined && props.onTool !== undefined && <ToolsAndViews {...props} />}
      <BarButton icon="plus" label={m.newScreen} onClick={props.onNewScreen} />
      {props.screens.length > 0 && (
        <ShadcnSelect
          items={items}
          modal={false}
          value={props.current ?? ""}
          onValueChange={(v) => {
            if (typeof v === "string") {
              props.onCurrent(v);
            }
          }}
        >
          <SelectTrigger aria-label={m.currentScreen} size="sm" className="screen-picker">
            <Icon name="device-mobile" size="pill" />
            <SelectValue />
          </SelectTrigger>
          <SelectContent alignItemWithTrigger={false}>
            <SelectGroup>
              {items.map((o) => (
                <SelectItem key={o.value} value={o.value}>
                  {o.label}
                </SelectItem>
              ))}
            </SelectGroup>
          </SelectContent>
        </ShadcnSelect>
      )}
      {props.onScreenAction !== undefined && props.current !== undefined && (
        <Menu
          trigger={
            <Button size="sm" variant="ghost" aria-label={m.screenMenu}>
              <Icon name="pencil-simple" size="capsule" />
            </Button>
          }
          entries={[
            { kind: "item", id: "rename", label: m.renameScreen, onSelect: () => props.onScreenAction?.("rename") },
            { kind: "item", id: "move", label: m.moveScreen, onSelect: () => props.onScreenAction?.("move") },
            ...(props.canExperiment === true
              ? [
                  {
                    kind: "item" as const,
                    id: "experiment",
                    label: m.experimentOnScreen,
                    onSelect: () => props.onScreenAction?.("experiment"),
                  },
                ]
              : []),
            { kind: "separator", id: "danger" },
            { kind: "item", id: "delete", label: m.deleteScreen, onSelect: () => props.onScreenAction?.("delete") },
          ]}
        />
      )}
      <Divider />
      <BarCommand icon="arrow-counter-clockwise" label={m.undo} command="edit.undo" />
      <BarCommand icon="arrow-clockwise" label={m.redo} command="edit.redo" />
      <Divider />
      <BarCommand icon="sparkle" label={aiMessages(i18n).open} command="ai.open" />
      {props.preview !== undefined && (
        <Popover
          title={m.preview}
          trigger={
            <Button size="sm" variant="ghost" aria-label={m.preview}>
              <Icon name="monitor" size="capsule" />
              <span className="bar-label">{m.preview}</span>
              <Icon name="caret-down" size="pill" />
            </Button>
          }
        >
          <div className="flex flex-col gap-3">{props.preview}</div>
        </Popover>
      )}
      {props.onHistory !== undefined && <BarButton icon="history" label={history} onClick={props.onHistory} />}
      <BarCommand icon="grid-four" label={simulatorMessages(i18n).title} command="ussd.simulate" />
      <BarCommand icon="plug" label={devices.pairAction} command="device.pair" available={props.canSend === true} />
      <Divider />
      <span className="flex items-center gap-1.5">
        <SendButton canSend={props.canSend === true} />
        <Tooltip content={publishReason ?? m.publish} side="bottom" disabledTrigger={!props.canPublish}>
          <Button
            size="sm"
            variant="primary"
            disabled={!props.canPublish}
            aria-label={m.publish}
            onClick={props.onPublish}
          >
            <Icon name="rocket-launch" size="capsule" />
            <span className="bar-label">{m.publish}</span>
          </Button>
        </Tooltip>
      </span>
    </div>
  );
});

/** The zoom controls at the bottom start, following the canvas's zoom. */
const BarZoom = memo(function BarZoom(
  props: Pick<ActionBarProps, "percent" | "surface" | "onZoom" | "onZoomReset" | "onFit">,
) {
  return (
    <FollowedZoomControls
      surface={props.surface}
      zoom={props.percent / 100}
      messages={appCanvasMessages(useLingui().i18n)}
      className="pointer-events-auto"
      onZoomIn={() => props.onZoom(1.25)}
      onZoomOut={() => props.onZoom(1 / 1.25)}
      onReset={() => (props.onZoomReset === undefined ? props.onZoom(100 / props.percent) : props.onZoomReset())}
      onFit={props.onFit}
    />
  );
});

/**
 * The plugin canvas's top bar (STU-060) in three parts on the canvas's glass: at the start who and where (`identity`),
 * in the centre the tools as one toolbar — the screens (new, the current one, its menu), history (undo, redo), the
 * preview switches in a popover, the history overlay and pairing, then Send to device and Publish side by side — and
 * at the end what the editor reports (`status`). The zoom sits apart, at the bottom start, as on the app canvas.
 */
export function ActionBar({
  identity,
  status,
  viewMap,
  percent,
  surface,
  onZoom,
  onZoomReset,
  onFit,
  ...tools
}: ActionBarProps) {
  return (
    <>
      <div className="plugin-topbar pointer-events-none absolute inset-x-3 top-3 z-10 gap-3">
        <div className="plugin-topbar-start pointer-events-auto flex min-w-0">{identity}</div>
        <BarTools {...tools} />
        <div className="plugin-topbar-end pointer-events-auto flex min-w-0 justify-end">{status}</div>
      </div>
      <div className="plugin-zoom pointer-events-none absolute bottom-3 z-10 flex flex-col items-start gap-2">
        {viewMap}
        <BarZoom percent={percent} surface={surface} onZoom={onZoom} onZoomReset={onZoomReset} onFit={onFit} />
      </div>
    </>
  );
}
