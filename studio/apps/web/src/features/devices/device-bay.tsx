// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { useLingui } from "@lingui/react";
import { DevCommandStatus, type DevEvent } from "@plux/api";
import { Button, Icon, Tooltip } from "@plux/ui";
import { Tabs as ShadcnTabs, TabsContent, TabsList, TabsTrigger } from "@plux/ui/components/tabs";
import {
  memo,
  type ReactNode,
  type PointerEvent as ReactPointerEvent,
  type RefObject,
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { type Command, useScopedCommands } from "../../lib/commands/index.ts";
import { useHandler } from "../../lib/steady.ts";
import type { DeviceLook } from "../preview/preview-bar.tsx";
import { type DeviceOverflow, type DeviceScreen, deviceOverflowOf } from "../problems/device-problems.ts";
import type { DrawnLook } from "./compare-view.tsx";
import {
  type ConsoleStatus,
  DevLinkPill,
  DevLinkPrompts,
  DevLinkProvider,
  useDevLink,
  useDevLinkEvents,
} from "./dev-link.tsx";
import { DeviceControls } from "./device-controls.tsx";
import { type ConsoleTab, DeviceDrawer } from "./device-drawer.tsx";
import { devicesMessages } from "./devices.messages.ts";
import type { DrawerTab } from "./drawer-model.ts";
import { createLatencyMeter, type LatencyMeter } from "./latency.ts";
import { PairingDialog } from "./pairing-dialog.tsx";
import type { ScreenMock } from "./screen-params.ts";
import { type Capture, lookOf, ScreenshotPanel } from "./screenshot-panel.tsx";
import type { ScreenshotStore } from "./screenshots.ts";
import { SendToDeviceDialog } from "./send-dialog.tsx";
import { useDevClient } from "./use-dev-session.ts";
import "./dev-console.css";

export { type ConsoleStatus, consoleStatus } from "./dev-link.tsx";

/** What the page gives the bay: the canvas selection and the autosave clock. */
export interface DeviceBayProps {
  readonly appId: string;
  /** The Problems tab's content. */
  readonly problems: ReactNode;
  /** How many problems validation found, for the console's bar and its Problems tab. */
  readonly problemCount?: number | undefined;
  /** Opens the console on a tab from elsewhere (the top bar's problem counts); a new `n` opens it again. */
  readonly request?: { readonly tab: DrawerTab; readonly n: number } | undefined;
  /** The document path of the node selected in Studio, if exactly one is (STU-131). */
  readonly selectedPath: string | undefined;
  /** A device tap in inspect mode: select the node at this document path in Studio (STU-131). */
  readonly onInspect: (path: string) => void;
  /** Counts the autosaves the server accepted; each increment starts an edit-to-device measurement (NFR-030). */
  readonly accepted: number;
  readonly store: ScreenshotStore;
  readonly route: string;
  /** The data states chosen in the action bar, sent with a screen opened on a device (STU-130). */
  readonly mocks?: readonly ScreenMock[] | undefined;
  /** The canvas's drawing of a screen, to compare a device screenshot with (PC-38). */
  readonly canvasImage?: ((screen: string) => Promise<Uint8Array | null>) | undefined;
  /** What the canvas draws under now: its frame, bars, text scale and platform (PC-38). */
  readonly canvasLook?: DrawnLook | undefined;
  /** Sets the canvas to a device's conditions, to compare its screenshot with (PC-38). */
  readonly onMatchDevice?: ((device: DeviceLook) => void) | undefined;
  readonly now?: () => number;
  /**
   * Starts the dev session as soon as the editor opens (for a person who may create one): a tap on the device selects
   * in Studio (STU-131) and the autosave time is measured (NFR-030) whether or not the console is open. Under the
   * app's link the link starts it.
   */
  readonly live?: boolean;
  /**
   * Whether the bar shows the link's state and the join prompts; false where the page shows them already (the app
   * canvas's link bar, #282).
   */
  readonly linkShown?: boolean;
  /** A device reported a Row or Column too small for its children at a node (`PLX-4001`, build log row 423). */
  readonly onDeviceOverflow?: ((overflow: DeviceOverflow) => void) | undefined;
  /** The dev session the reports belong to (undefined once it ended) and its devices' names by id (build log row 423). */
  readonly onDeviceLink?:
    | ((link: { readonly session: string | undefined; readonly names: ReadonlyMap<string, string> }) => void)
    | undefined;
}

type Dialog = "pair" | "send" | null;

/** Pairing and send-to-device as palette commands (the plugin canvas action bar runs them (STU-060)). */
function useDeviceCommands(open: (d: Dialog) => void): void {
  const m = devicesMessages(useLingui().i18n);
  const list = useMemo<readonly Command[]>(
    () => [
      {
        id: "device.pair",
        title: m.pairAction,
        group: "navigate",
        permission: "devsession.create",
        run: () => open("pair"),
      },
      {
        id: "device.send",
        title: m.sendAction,
        group: "navigate",
        permission: "devsession.create",
        run: () => open("send"),
      },
    ],
    [m.pairAction, m.sendAction, open],
  );
  useScopedCommands("devices", list);
}

const MIN_HEIGHT = 220;
const STEP = 32;

const clamp = (h: number) => Math.round(Math.max(MIN_HEIGHT, Math.min(window.innerHeight * 0.7, h)));

/** The handle on the open console's top edge: drag it, or focus it and press the arrow keys, to change the height. */
function ConsoleGrip({ height, onHeight }: { readonly height: number; readonly onHeight: (h: number) => void }) {
  const m = devicesMessages(useLingui().i18n);
  const drag = (e: ReactPointerEvent<HTMLDivElement>) => {
    const from = e.clientY;
    const move = (ev: PointerEvent) => onHeight(clamp(height + from - ev.clientY));
    const up = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  };
  return (
    // biome-ignore lint/a11y/useSemanticElements: a focusable splitter (WAI-ARIA window splitter), not a rule
    <div
      role="separator"
      aria-orientation="horizontal"
      aria-label={m.consoleResize}
      aria-valuenow={height}
      aria-valuemin={MIN_HEIGHT}
      tabIndex={0}
      className="dev-console-grip"
      onPointerDown={drag}
      onKeyDown={(e) => {
        if (e.key === "ArrowUp" || e.key === "ArrowDown") {
          e.preventDefault();
          onHeight(clamp(height + (e.key === "ArrowUp" ? STEP : -STEP)));
        }
      }}
    />
  );
}

/** The console's bar: its toggle, whether it streams, the problems, the autosave time and, live, the device tools. */
const ConsoleBar = memo(function ConsoleBar(props: {
  readonly shown: boolean;
  readonly status: ConsoleStatus;
  readonly live: boolean;
  readonly problemCount: number | undefined;
  readonly latency: number | undefined;
  readonly highlight: boolean;
  readonly onToggle: () => void;
  readonly onProblems: () => void;
  readonly onHighlight: () => void;
  readonly onShot: () => void;
  readonly linkShown: boolean;
}) {
  const m = devicesMessages(useLingui().i18n);
  return (
    <div className="dev-console-bar">
      <button type="button" className="dev-console-toggle" aria-expanded={props.shown} onClick={props.onToggle}>
        <Icon name="terminal" size="pill" />
        {m.bayToggle}
        <Icon name={props.shown ? "caret-down" : "caret-up"} size="pill" />
      </button>
      {props.linkShown && <DevLinkPill status={props.status} />}
      <button
        type="button"
        className="dev-console-chip"
        data-alert={(props.problemCount ?? 0) > 0 || undefined}
        onClick={props.onProblems}
      >
        <Icon name="warning-circle" size="pill" />
        {m.tabProblems}
        {props.problemCount !== undefined && (
          <span className="console-tab-count" aria-hidden="true">
            {props.problemCount}
          </span>
        )}
      </button>
      {props.latency !== undefined && (
        <span role="status" className="dev-console-meta">
          <Icon name="lightning" size="pill" />
          {m.latency(Math.round(props.latency))}
        </span>
      )}
      {props.live && (
        <span className="dev-console-tools">
          {/* Icons with their names as labels and tips, so the bar stays one line. */}
          <Tooltip content={m.highlight}>
            <Button
              size="sm"
              variant={props.highlight ? "primary" : "ghost"}
              aria-pressed={props.highlight}
              aria-label={m.highlight}
              onClick={props.onHighlight}
            >
              <Icon name="crosshair" size="pill" />
            </Button>
          </Tooltip>
          <Tooltip content={m.screenshotCapture}>
            <Button size="sm" variant="ghost" aria-label={m.screenshotCapture} onClick={props.onShot}>
              <Icon name="camera" size="pill" />
            </Button>
          </Tooltip>
        </span>
      )}
    </div>
  );
});

/** The open console without a dev session: the Problems tab alone, and why the device tabs are missing. */
function ProblemsOnly({ problems }: { readonly problems: ReactNode }) {
  const m = devicesMessages(useLingui().i18n);
  return (
    <ShadcnTabs value="problems" className="console-tabs console-tabs-single">
      <div className="console-head">
        <TabsList variant="line" className="console-tablist">
          <TabsTrigger value="problems" className="console-tab">
            <Icon name="warning-circle" size="pill" />
            {m.tabProblems}
          </TabsTrigger>
        </TabsList>
        <span className="console-note">{m.consoleProblemsOnly}</span>
      </div>
      <TabsContent value="problems" className="console-body">
        <div className="console-scroll">{problems}</div>
      </TabsContent>
    </ShadcnTabs>
  );
}

/** Tells the canvas stage the console's height while it is open, so the page lifts its zoom above it. */
function useConsoleStage(box: RefObject<HTMLElement | null>, shown: boolean, height: number): void {
  useEffect(() => {
    const stage = box.current?.closest<HTMLElement>(".canvas-stage");
    if (stage === null || stage === undefined) {
      return undefined;
    }
    stage.toggleAttribute("data-console-open", shown);
    stage.style.setProperty("--console-block", String(height));
    return () => stage.removeAttribute("data-console-open");
  }, [box, shown, height]);
}

/**
 * The reason the device gave for not highlighting the selection, once per selection (STU-131). The answer arrives as
 * a command result in the event stream, matched by the id the send returned; a refused send says the request failed.
 */
function useHighlightNote(refused: string) {
  const [note, setNote] = useState<string | undefined>(undefined);
  const mine = useRef(new Set<string>());
  const failures = useRef(new Map<string, string>());
  const settle = useCallback((id: string) => {
    const reason = failures.current.get(id);
    if (reason !== undefined && mine.current.delete(id)) {
      failures.current.delete(id);
      setNote(reason);
    }
  }, []);
  const track = useCallback(
    (sent: Promise<{ commandId: string }>) => {
      setNote(undefined);
      sent.then(
        (r) => {
          mine.current.add(r.commandId);
          settle(r.commandId);
        },
        () => setNote(refused),
      );
    },
    [settle, refused],
  );
  const onResult = useCallback(
    (id: string, reason: string | undefined) => {
      if (reason !== undefined) {
        failures.current.set(id, reason);
        settle(id);
      }
    },
    [settle],
  );
  return { note, track, onResult };
}

/**
 * What the device stream tells the bay: a tap to inspect, a screenshot, when an autosave was applied, and a layout
 * overflow at a node of the session `session` (build log row 423).
 */
function useBayEvents(
  onInspect: (path: string) => void,
  meter: LatencyMeter,
  onCapture: () => void,
  session: string | undefined,
  onOverflow: ((overflow: DeviceOverflow) => void) | undefined,
  onResult: (commandId: string, reason: string | undefined) => void,
) {
  const [capture, setCapture] = useState<Capture | undefined>(undefined);
  const [latency, setLatency] = useState<number | undefined>(undefined);
  // Each device's screen as its latest screenshot gave it: an overflow it reports then names it (build log row 453).
  const screens = useRef(new Map<string, DeviceScreen>());
  const onEvent = useCallback(
    (event: DevEvent) => {
      const body = event.payload;
      const overflow =
        session === undefined ? undefined : deviceOverflowOf(event, session, screens.current.get(event.deviceId));
      if (overflow !== undefined) {
        onOverflow?.(overflow);
      } else if (body.case === "inspect") {
        onInspect(body.value.nodePath);
      } else if (body.case === "screenshot") {
        const look = lookOf(body.value);
        if (look !== undefined) {
          screens.current.set(event.deviceId, { width: look.width, height: look.height, textScale: look.textScale });
        }
        setCapture({
          png: new Uint8Array(body.value.png),
          platformViewsNotCaptured: body.value.platformViewsNotCaptured,
          look,
        });
        onCapture();
      } else if (body.case === "hotApply") {
        setLatency(meter.applied());
      } else if (body.case === "commandResult") {
        onResult(body.value.commandId, failureOf(body.value));
      }
    },
    [onInspect, meter, onCapture, session, onOverflow, onResult],
  );
  useDevLinkEvents(onEvent);
  return { capture, latency };
}

/** Why a device's command failed, as the console shows it; undefined when it succeeded. */
function failureOf(r: Extract<DevEvent["payload"], { case: "commandResult" }>["value"]): string | undefined {
  return r.status === DevCommandStatus.OK ? undefined : r.error?.message || r.error?.reason || r.error?.code || "?";
}

/**
 * Tells `onLink` the session the device reports belong to — none once its stream ended — and the devices' names, as
 * they change (build log row 423).
 */
function useDeviceLink(link: ReturnType<typeof useDevLink>, onLink: DeviceBayProps["onDeviceLink"]): void {
  const session = link?.stream === "ended" ? undefined : link?.sessionId;
  const devices = link?.devices;
  const names = useMemo(() => new Map((devices ?? []).map((d) => [d.id, d.name])), [devices]);
  useEffect(() => onLink?.({ session, names }), [onLink, session, names]);
}

/**
 * The developer console under the canvas (STU-066, STU-131 to STU-134, WGT-031, NFR-030, DEV-020): always there as a
 * slim bar between the docks — its name, the app's link state, the problems and the autosave time — and open, a
 * drawer that resizes from its top edge, with a rail of tabs down its side: the nine of the drawer, the device's
 * controls and its last screenshot. It follows the app's link with its devices; without one around it (a plugin
 * opened alone) it opens its own when the console opens.
 */
export function DeviceBay(props: DeviceBayProps): ReactNode {
  const link = useDevLink();
  const [asked, setAsked] = useState(false);
  const ask = useCallback(() => setAsked(true), []);
  if (link !== undefined && link.appId === props.appId) {
    return <Bay {...props} onAsk={ask} />;
  }
  return (
    <DevLinkProvider appId={props.appId} enabled={props.live === true || asked}>
      <Bay {...props} onAsk={ask} />
    </DevLinkProvider>
  );
}

/** Without a session there is nothing to report. */
const IDLE: ConsoleStatus = { kind: "idle" };

function Bay(props: DeviceBayProps & { readonly onAsk: () => void }): ReactNode {
  const link = useDevLink();
  const [shown, setShown] = useState(false);
  const [tab, setTab] = useState<ConsoleTab>("problems");
  const [height, setHeight] = useState(360);
  const [dialog, setDialog] = useState<Dialog>(null);
  const [highlight, setHighlight] = useState(false);
  const { canvasImage, route, onAsk } = props;
  // The canvas's drawing of the screen the device shows, kept while the screen is the same (PC-38).
  const compareCanvas = useMemo(
    () => (canvasImage === undefined ? undefined : () => canvasImage(route)),
    [canvasImage, route],
  );
  useEffect(() => {
    if (shown || dialog !== null) {
      onAsk();
    }
  }, [shown, dialog, onAsk]);
  const sessionId = link?.sessionId;
  const client = useDevClient();
  const [meter] = useState(() => createLatencyMeter(props.now ?? Date.now));
  const open = useCallback((d: Dialog) => setDialog(d), []);
  useDeviceCommands(open);
  const { accepted, selectedPath, onInspect, request } = props;
  const showShot = useCallback(() => {
    setShown(true);
    setTab("screenshot");
  }, []);
  const m = devicesMessages(useLingui().i18n);
  const { note, track, onResult } = useHighlightNote(m.failed);
  const { capture, latency } = useBayEvents(onInspect, meter, showShot, sessionId, props.onDeviceOverflow, onResult);
  useDeviceLink(link, props.onDeviceLink);
  const status = link?.status ?? IDLE;
  const first = useRef(accepted);
  useEffect(() => {
    if (accepted !== first.current) {
      meter.accepted();
    }
  }, [accepted, meter]);
  useEffect(() => {
    if (request !== undefined) {
      setShown(true);
      setTab(request.tab);
    }
  }, [request]);
  useEffect(() => {
    if (sessionId !== undefined && highlight && selectedPath !== undefined) {
      track(
        client.sendCommand({
          sessionId,
          deviceId: "",
          command: { case: "inspectSelect", value: { nodePath: selectedPath } },
        }),
      );
    }
  }, [client, sessionId, highlight, selectedPath, track]);
  const takeShot = () => {
    if (sessionId !== undefined) {
      void client.sendCommand({ sessionId, deviceId: "", command: { case: "captureScreenshot", value: {} } });
    }
  };
  const toggle = useCallback(() => setShown((on) => !on), []);
  const showProblems = useCallback(() => {
    setShown(true);
    setTab("problems");
  }, []);
  const toggleHighlight = useCallback(() => setHighlight((on) => !on), []);
  const onShot = useHandler(takeShot);
  const box = useRef<HTMLElement>(null);
  useConsoleStage(box, shown, height);
  return (
    <section
      ref={box}
      aria-label={m.bayToggle}
      className="dev-console absolute bottom-3 z-10"
      data-open={shown || undefined}
    >
      {props.linkShown !== false && <DevLinkPrompts />}
      {note !== undefined && (
        <p role="alert" className="text-body">
          {m.highlightFailed(note)}
        </p>
      )}
      <div className="canvas-panel glass dev-console-panel" style={shown ? { blockSize: height } : undefined}>
        {shown && <ConsoleGrip height={height} onHeight={setHeight} />}
        <ConsoleBar
          linkShown={props.linkShown !== false}
          shown={shown}
          status={status}
          live={status.kind === "live"}
          problemCount={props.problemCount}
          latency={latency}
          highlight={highlight}
          onToggle={toggle}
          onProblems={showProblems}
          onHighlight={toggleHighlight}
          onShot={onShot}
        />
        {shown && (
          <div className="dev-console-body">
            {sessionId === undefined ? (
              <ProblemsOnly problems={props.problems} />
            ) : (
              <DeviceDrawer
                sessionId={sessionId}
                problems={props.problems}
                problemCount={props.problemCount}
                tab={tab}
                onTab={setTab}
                device={
                  <div className="console-device">
                    <DeviceControls sessionId={sessionId} deviceId="" initialRoute={props.route} mocks={props.mocks} />
                  </div>
                }
                screenshot={
                  capture === undefined ? undefined : (
                    <ScreenshotPanel
                      capture={capture}
                      store={props.store}
                      defaultTarget={props.route}
                      canvas={compareCanvas}
                      canvasLook={props.canvasLook}
                      onMatch={props.onMatchDevice}
                    />
                  )
                }
              />
            )}
          </div>
        )}
      </div>
      {dialog === "pair" && sessionId !== undefined && (
        <PairingDialog sessionId={sessionId} onClose={() => setDialog(null)} />
      )}
      {dialog === "send" && sessionId !== undefined && (
        <SendToDeviceDialog
          sessionId={sessionId}
          initialRoute={props.route}
          mocks={props.mocks}
          onClose={() => setDialog(null)}
        />
      )}
    </section>
  );
}
