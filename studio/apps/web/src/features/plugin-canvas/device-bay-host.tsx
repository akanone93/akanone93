// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import type { Problem } from "@plux/validator";
import { type ReactNode, useCallback, useMemo } from "react";
import type { DrawnLook } from "../devices/compare-view.tsx";
import type { DeviceBayProps } from "../devices/device-bay.tsx";
import type { DrawerTab } from "../devices/drawer-model.ts";
import { DeviceBay } from "../devices/index.ts";
import { nodePathOf, resolveNodePath } from "../devices/inspect-path.ts";
import type { ScreenMock } from "../devices/screen-params.ts";
import type { DocState } from "../editor/edit-session.ts";
import { uploadAsset } from "../panels/upload-asset.ts";
import type { DeviceLook } from "../preview/preview-bar.tsx";
import { ProblemsContent } from "../problems/problems-panel.tsx";
import { splitNotes } from "../problems/project-files.ts";
import type { Validation } from "../problems/use-validation.ts";
import type { Node } from "./plugin-model.ts";
import { type FixContext, ProblemFixes } from "./problem-fixes.tsx";
import type { Selection } from "./select/selection.ts";
import type { SelectionStore } from "./select/store.ts";
import type { NodeIndex } from "./select/tree.ts";
import type { useAssetsTab } from "./use-assets-tab.ts";

interface BridgeInput {
  readonly screens: readonly { readonly id: string; readonly root: Node | undefined }[];
  readonly store: SelectionStore;
  readonly index: NodeIndex;
  readonly selection: Selection;
  readonly local: Readonly<Record<string, DocState>>;
  readonly assets: ReturnType<typeof useAssetsTab>;
}

/**
 * What the canvas gives the device bay (STU-131, STU-134, NFR-030): the document path of the selected node, the
 * selection a device tap makes, the screenshot store over the asset upload, and the count of accepted autosaves.
 */
function useDeviceBridge({ screens, store, index, selection, local, assets }: BridgeInput) {
  const only = selection.ids.length === 1 ? selection.ids[0] : undefined;
  const selectedPath = only === undefined ? undefined : nodePathOf(screens, only);
  const accepted = useMemo(() => Object.values(local).reduce((n, d) => n + Number(d.revision), 0), [local]);
  const inspect = useCallback(
    (path: string) => {
      const hit = resolveNodePath(screens, path);
      if (hit !== undefined) {
        store.set({ ids: [hit.node], anchor: hit.node, scope: index.parent.get(hit.node) ?? null });
      }
    },
    [screens, store, index],
  );
  const screenshotStore = useMemo(
    () => ({
      upload: (job: { name: string; file: Blob }) =>
        uploadAsset(
          assets.client,
          { appId: assets.appId, session: assets.session, ...job },
          { current: null },
          () => {},
        ),
    }),
    [assets],
  );
  return { selectedPath, accepted, inspect, screenshotStore, only };
}

/** The device bay of the canvas page, wired to its selection, documents and assets. */
export function DeviceBayHost({
  appId,
  validation,
  screenOf,
  entryPage,
  request,
  live,
  canvasImage,
  canvasLook,
  onMatchDevice,
  mocks,
  fixes,
  selectProblem,
  onDeviceOverflow,
  onDeviceLink,
  ...input
}: BridgeInput &
  Pick<DeviceBayProps, "onDeviceOverflow" | "onDeviceLink"> & {
    /** Starts the dev session when the editor opens (the person may create one). */
    readonly live?: boolean;
    readonly appId: string | undefined;
    /** Opens the console on a tab (the top bar's problem counts open Problems). */
    readonly request?: { readonly tab: DrawerTab; readonly n: number } | undefined;
    readonly validation: Validation;
    readonly screenOf: ReadonlyMap<string, string>;
    readonly entryPage: string | undefined;
    /** The canvas's drawing of a screen, for comparing it with the device's screenshot (PC-38). */
    readonly canvasImage?: (screen: string) => Promise<Uint8Array | null>;
    /** What the canvas draws under now, and the switch to a device's conditions (PC-38). */
    readonly canvasLook?: DrawnLook;
    readonly onMatchDevice?: (device: DeviceLook) => void;
    /** The data states chosen in the action bar, sent with a screen opened on a device (STU-130). */
    readonly mocks?: readonly ScreenMock[];
    /** What the Problems tab's fixes reach: the JSON editor, the app session, the asset upload (P1). */
    readonly fixes?: Omit<FixContext, "assets"> | undefined;
    /** What clicking a finding does: select its widget and bring it into view; undefined keeps it plain text. */
    readonly selectProblem?: ((p: Problem) => (() => void) | undefined) | undefined;
  }): ReactNode {
  const bridge = useDeviceBridge(input);
  const selectedScreen = bridge.only === undefined ? undefined : screenOf.get(bridge.only);
  return (
    <DeviceBay
      appId={appId ?? ""}
      problems={
        <ProblemsContent
          validation={validation}
          select={selectProblem}
          help={
            fixes === undefined
              ? undefined
              : (p) => <ProblemFixes problem={p} ctx={{ ...fixes, assets: input.assets }} onDone={selectProblem?.(p)} />
          }
        />
      }
      // What the top bar counts and the tab lists first, errors and warnings; notes are listed apart (#81, #226).
      problemCount={validation.state === "done" ? splitNotes(validation.problems).issues.length : undefined}
      request={request}
      live={live === true}
      selectedPath={bridge.selectedPath}
      onInspect={bridge.inspect}
      accepted={bridge.accepted}
      store={bridge.screenshotStore}
      route={selectedScreen ?? entryPage ?? ""}
      canvasImage={canvasImage}
      canvasLook={canvasLook}
      onMatchDevice={onMatchDevice}
      mocks={mocks}
      onDeviceOverflow={onDeviceOverflow}
      onDeviceLink={onDeviceLink}
    />
  );
}
