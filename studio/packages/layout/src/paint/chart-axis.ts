// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * The value axis of a line or bar chart and the texts beside it, as `plux_charts` has them (numbers.dart): the layout
 * measures the texts, the painter fits the plot between them. A chart's data is its document's, or its mock's.
 */

type Obj = Readonly<Record<string, unknown>>;
const isObj = (v: unknown): v is Obj => typeof v === "object" && v !== null && !Array.isArray(v);

/** The values of each series of a chart; what is not a finite number reads as 0. */
export function chartSeries(props: Obj): number[][] {
  const list = Array.isArray(props["series"]) ? props["series"] : [];
  return list
    .filter(isObj)
    .map((s) =>
      Array.isArray(s["values"]) ? s["values"].map((v) => (typeof v === "number" && Number.isFinite(v) ? v : 0)) : [],
    );
}

/** The label of each position of a chart; one the canvas has no text for (an expression) is empty. */
export function chartLabels(props: Obj): string[] {
  const list = Array.isArray(props["labels"]) ? props["labels"] : [];
  return list.map((l) => (typeof l === "string" ? l : ""));
}

/** The axis of a chart (`ChartAxis`): its bounds and its tick values, from the lowest to the highest. */
export interface ChartAxis {
  readonly min: number;
  readonly max: number;
  readonly ticks: readonly number[];
}

/** `ChartAxis.fit`: about four steps of 1, 2 or 5 times a power of ten over the values and zero. */
export function chartAxis(series: readonly (readonly number[])[]): ChartAxis {
  const low = series.reduce((m, s) => s.reduce((a, b) => Math.min(a, b), m), 0);
  const high = series.reduce((m, s) => s.reduce((a, b) => Math.max(a, b), m), 0);
  const raw = (high === low ? 1 : high - low) / 4;
  const magnitude = 10 ** Math.floor(Math.log(raw) / Math.LN10);
  const n = raw / magnitude;
  const step = (n <= 1 ? 1 : n <= 2 ? 2 : n <= 5 ? 5 : 10) * magnitude;
  const min = Math.floor(low / step) * step;
  const max = Math.ceil((high === low ? low + 1 : high) / step) * step;
  const count = Math.round((max - min) / step);
  return { min, max, ticks: Array.from({ length: count + 1 }, (_, i) => min + i * step) };
}

/**
 * `formatLocalNumber`: `v` as `locale` writes it, in Latin digits, with up to two fraction digits; plain digits with a
 * point without a locale, or for one that has no number format.
 */
export function chartNumber(v: number, locale: string | undefined): string {
  const plain = Number(v.toFixed(2)) + 0;
  if (locale === undefined) {
    return String(plain);
  }
  try {
    return new Intl.NumberFormat(locale, { maximumFractionDigits: 2, numberingSystem: "latn" }).format(plain);
  } catch {
    return String(plain);
  }
}

/** The part of a chart's layout that has the size of its `i`th number, and of its `i`th label. */
export const tickPart = (i: number): string => `tick${i}`;
export const labelPart = (i: number): string => `label${i}`;
