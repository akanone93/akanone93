// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { create } from "@bufbuild/protobuf";
import { type PreviewSwitches, PreviewSwitchesSchema } from "@plux/api";
import { type Direction, directionOf, pseudoAccent, pseudoLocales, pseudoMirror, supportedLocales } from "@plux/i18n";
import {
  type Cutout,
  type DeviceFrame,
  type FramePlatform,
  frameChrome,
  framePadding,
  type NavIndicator,
  type Orientation,
  orientedSize,
} from "./frames.ts";

/** Canvas-wide preview switches (STU-058); they change how screens look while designing, not the document. */

export type PreviewTheme = "light" | "dark";
export type MockState = "success" | "loading" | "empty" | "error";

export const mockStates: readonly MockState[] = ["success", "loading", "empty", "error"];
export const textScales: readonly number[] = [0.85, 1, 1.15, 1.3, 1.5, 2];

export interface PreviewState {
  readonly deviceFrame: string;
  readonly theme: PreviewTheme;
  readonly brandOverlay: string;
  readonly locale: string;
  readonly textScale: number;
  /** Empty follows the device frame. */
  readonly platform: FramePlatform | "";
  readonly mockStates: Readonly<Record<string, MockState>>;
}

export const defaultPreview: PreviewState = {
  deviceFrame: "android-small",
  theme: "light",
  brandOverlay: "",
  locale: "en",
  textScale: 1,
  platform: "",
  mockStates: {},
};

const asMock = (v: string): MockState => ((mockStates as readonly string[]).includes(v) ? (v as MockState) : "success");

/** Reads the stored switches of one app; unknown values fall back to the defaults. */
export function readPreview(stored: PreviewSwitches | undefined): PreviewState {
  if (stored === undefined) {
    return defaultPreview;
  }
  const scale = stored.textScale;
  return {
    deviceFrame: stored.deviceFrame || defaultPreview.deviceFrame,
    theme: stored.theme === "dark" ? "dark" : "light",
    brandOverlay: stored.brandOverlay,
    locale: stored.locale || defaultPreview.locale,
    textScale: scale >= 0.5 && scale <= 3 ? scale : 1,
    platform: stored.platform === "material" || stored.platform === "cupertino" ? stored.platform : "",
    mockStates: Object.fromEntries(Object.entries(stored.mockStates).map(([k, v]) => [k, asMock(v)])),
  };
}

export function writePreview(state: PreviewState): PreviewSwitches {
  return create(PreviewSwitchesSchema, {
    deviceFrame: state.deviceFrame,
    theme: state.theme,
    brandOverlay: state.brandOverlay,
    locale: state.locale,
    textScale: state.textScale,
    platform: state.platform,
    mockStates: { ...state.mockStates },
  });
}

/**
 * The device the screens are drawn in (STU-057, PC-11): its size in the chosen orientation, the insets its system
 * areas take (`MediaQuery.viewPadding`), and how its chrome looks.
 */
export interface PreviewDevice {
  readonly width: number;
  readonly height: number;
  readonly padding: { readonly top: number; readonly right: number; readonly bottom: number; readonly left: number };
  readonly cutout: Cutout;
  readonly indicator: NavIndicator;
  readonly radius: number;
  readonly landscape: boolean;
  /** Whether the status bar, cutout and indicator are drawn; the insets apply either way. */
  readonly chrome: boolean;
  /** A foldable's fold: down the middle of the portrait display, across the landscape one (PC-33). */
  readonly fold?: "vertical" | "horizontal";
}

/** The device of the canvas before a frame is chosen: the generic phone the canvas has always drawn, without chrome. */
export const genericDevice: PreviewDevice = {
  width: 390,
  height: 844,
  padding: { top: 0, right: 0, bottom: 0, left: 0 },
  cutout: "none",
  indicator: "none",
  radius: 32,
  landscape: false,
  chrome: false,
};

/** The device of `frame` in `orientation`, its chrome shown or not. */
export function previewDevice(frame: DeviceFrame, orientation: Orientation, chrome: boolean): PreviewDevice {
  const { width, height } = orientedSize(frame, orientation);
  const c = frameChrome(frame);
  return {
    width,
    height,
    padding: framePadding(frame, orientation),
    cutout: c.cutout,
    indicator: c.indicator,
    radius: c.radius,
    landscape: orientation === "landscape",
    chrome,
    ...(c.fold === true ? { fold: orientation === "landscape" ? "horizontal" : "vertical" } : {}),
  };
}

/** What the canvas render applies from the switches. */
export interface PreviewRender {
  /** The device the screens are drawn in. */
  readonly device: PreviewDevice;
  readonly direction: Direction;
  readonly textScale: number;
  readonly theme: PreviewTheme;
  readonly platform: FramePlatform;
  readonly locale: string;
  readonly brandOverlay: string;
  /** The mock state selected for each data source (DAT-080). */
  readonly mockStates: Readonly<Record<string, MockState>>;
  /** Transforms a catalogue string for the pseudo-locales (I18N-010); other locales leave it unchanged. */
  readonly localize: (text: string) => string;
}

export function previewRender(
  state: PreviewState,
  framePlatform: FramePlatform,
  device: PreviewDevice = genericDevice,
): PreviewRender {
  const localize =
    state.locale === "en-XA" ? pseudoAccent : state.locale === "ar-XB" ? pseudoMirror : (text: string) => text;
  return {
    device,
    direction: directionOf(state.locale),
    textScale: state.textScale,
    theme: state.theme,
    platform: state.platform === "" ? framePlatform : state.platform,
    locale: state.locale,
    brandOverlay: state.brandOverlay,
    mockStates: state.mockStates,
    localize,
  };
}

/** Mock state of one data source; sources without an entry succeed. */
export function mockStateOf(state: PreviewState, source: string): MockState {
  return state.mockStates[source] ?? "success";
}

/** The combobox choice that clears a source's state: the canvas shows the success mock, the device loads real data. */
export const DEFAULT_MOCK = "default";

/** Sets the mock state of a source; `"default"` removes its entry, so the device is sent no mock for it. */
export function withMock(state: PreviewState, source: string, mock: MockState | typeof DEFAULT_MOCK): PreviewState {
  if (mock === DEFAULT_MOCK) {
    const { [source]: _removed, ...rest } = state.mockStates;
    return { ...state, mockStates: rest };
  }
  return { ...state, mockStates: { ...state.mockStates, [source]: mock } };
}

/** A locale's name in itself with its tag, e.g. "Deutsch (Deutschland) · de-DE"; a pseudo-locale by its own name. */
function localeLabel(tag: string): string {
  const pseudo = pseudoLocales.find((l) => l.tag === tag);
  if (pseudo !== undefined) {
    return pseudo.nativeName;
  }
  try {
    const name = new Intl.DisplayNames([tag], { type: "language" }).of(tag);
    return name === undefined || name === tag ? tag : `${name} · ${tag}`;
  } catch {
    return tag;
  }
}

/**
 * The locales the screens can be previewed in (STU-058): the app's own (I18N-002), else Studio's; the pseudo-locales
 * when they are offered (I18N-010); and the current one, so a stored choice the app no longer has stays shown.
 */
export function localeChoices(
  app: readonly string[],
  pseudo: boolean,
  current: string,
): { readonly value: string; readonly label: string }[] {
  const own = app.length > 0 ? app : supportedLocales.map((l) => l.tag);
  const tags = [...new Set([...own, ...(pseudo ? pseudoLocales.map((l) => l.tag) : [])])];
  return [...tags, ...(tags.includes(current) ? [] : [current])].map((tag) => ({
    value: tag,
    label: localeLabel(tag),
  }));
}
