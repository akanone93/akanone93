// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { openersOf, readPlugin } from "./plugin-model.ts";
import { flowOrder, type Point, placeScreens, readSavedPositions } from "./positions.ts";
import { DEVICE, type Heights, type PlacedScreen } from "./scene.ts";

/** The page a dialog or sheet page is shown over, as a placed screen's field. */
function openerOf(openers: ReadonlyMap<string, string>, id: string): { opener?: string } {
  const opener = openers.get(id);
  return opener === undefined ? {} : { opener };
}

/**
 * Screens placed: saved positions, else arranged by flow (STU-050, #241); the canvas worker lays them out. `saved` —
 * the edit session's copy of the positions, or a drop on its way — wins over the documents' own. Screens without a
 * saved place are arranged at `heights` (the first layout's, kept), else the device's.
 */
export function placeModel(
  documents: Parameters<typeof readPlugin>[0],
  saved?: ReadonlyMap<string, Point>,
  device: { readonly width: number; readonly height: number } = DEVICE,
  heights?: Heights,
): PlacedScreen[] {
  const model = readPlugin(documents);
  const ids = model.screens.map((s) => s.id);
  const entry = model.entryPage ?? ids[0];
  const order = flowOrder(ids, entry, model.edges);
  const size = (id: string) => ({ w: device.width, h: Math.max(device.height, heights?.get(id) ?? 0) });
  const at = placeScreens(order, entry, model.edges, size, saved ?? readSavedPositions(documents));
  const byId = new Map(model.screens.map((s) => [s.id, s]));
  const openers = openersOf(model.screens);
  const opened = new Set([...model.edges.values()].flat());
  return order.flatMap((id) => {
    const s = byId.get(id);
    const p = at.get(id);
    return s === undefined || p === undefined
      ? []
      : [
          {
            id,
            title: s.title,
            route: s.route,
            kind: s.kind,
            ...openerOf(openers, id),
            ...(opened.has(id) && id !== model.entryPage && s.kind === "screen" ? { back: true } : {}),
            ...(s.titleKey === undefined ? {} : { titleKey: s.titleKey }),
            at: p,
            root: s.root,
          },
        ];
  });
}
