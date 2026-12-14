// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * Sizes a page scales with the text, at another text scale (build log row 488). The canvas draws a screen with its
 * expressions worked out for its own frame: `160.0 * device.textScale` is 160 at scale 1. The device range check lays
 * the same tree out at other scales too, so a box the content grows with the text kept its size there, and a Column in
 * it was reported cut where the device has room. The check works such a value out again at each scale it lays the
 * screen out at: an arithmetic of numbers and `device.textScale` (`+ - * /`, parentheses, `min`, `max`). Any other
 * expression keeps the value the canvas drew.
 */

import type { WidgetNode } from "@plux/layout";
import type { RangeScaled } from "./protocol.ts";

/** The tokens of an arithmetic expression: numbers, the text scale, operators, parentheses, commas and functions. */
const TOKEN = /\s*(\d+(?:\.\d+)?|device\??\.textScale\b|min\b|max\b|[-+*/(),])/y;

/** The tokens of `expr`, or undefined when it has anything else. */
function tokensOf(expr: string): string[] | undefined {
  const out: string[] = [];
  TOKEN.lastIndex = 0;
  while (TOKEN.lastIndex < expr.length) {
    const at = TOKEN.lastIndex;
    const m = TOKEN.exec(expr);
    if (m === null) {
      return expr.slice(at).trim() === "" ? out : undefined;
    }
    out.push(m[1] ?? "");
  }
  return out;
}

/** A recursive-descent reader of one arithmetic expression's tokens; NaN where they are not one. */
class Arithmetic {
  private at = 0;

  constructor(
    private readonly tokens: readonly string[],
    private readonly textScale: number,
  ) {}

  /** The expression's value: NaN unless every token was read. */
  value(): number {
    const v = this.sum();
    return this.at === this.tokens.length ? v : Number.NaN;
  }

  private take(t: string): boolean {
    if (this.tokens[this.at] !== t) {
      return false;
    }
    this.at += 1;
    return true;
  }

  /** sum := product (("+" | "-") product)* */
  private sum(): number {
    let v = this.product();
    for (;;) {
      if (this.take("+")) {
        v += this.product();
      } else if (this.take("-")) {
        v -= this.product();
      } else {
        return v;
      }
    }
  }

  /** product := unary (("*" | "/") unary)* */
  private product(): number {
    let v = this.unary();
    for (;;) {
      if (this.take("*")) {
        v *= this.unary();
      } else if (this.take("/")) {
        v /= this.unary();
      } else {
        return v;
      }
    }
  }

  private unary(): number {
    if (this.take("-")) {
      return -this.unary();
    }
    return this.take("+") ? this.unary() : this.primary();
  }

  /** A number, the text scale, a parenthesised sum or a call of `min` or `max`. */
  private primary(): number {
    const t = this.tokens[this.at++] ?? "";
    if (/^\d/.test(t)) {
      return Number(t);
    }
    if (t.startsWith("device")) {
      return this.textScale;
    }
    if (t === "(") {
      const v = this.sum();
      return this.take(")") ? v : Number.NaN;
    }
    return t === "min" || t === "max" ? this.call(t) : Number.NaN;
  }

  private call(name: "min" | "max"): number {
    if (!this.take("(")) {
      return Number.NaN;
    }
    const args = [this.sum()];
    while (this.take(",")) {
      args.push(this.sum());
    }
    if (!this.take(")")) {
      return Number.NaN;
    }
    return name === "min" ? Math.min(...args) : Math.max(...args);
  }
}

/**
 * The value of `expr` at `textScale`: a finite number, or undefined when the expression is not an arithmetic of
 * numbers and the text scale.
 */
export function textScaledValue(expr: string, textScale: number): number | undefined {
  const tokens = tokensOf(expr);
  if (tokens === undefined || tokens.length === 0) {
    return undefined;
  }
  const value = new Arithmetic(tokens, textScale).value();
  return Number.isFinite(value) ? value : undefined;
}

type Obj = Record<string, unknown>;
const isObj = (v: unknown): v is Obj => typeof v === "object" && v !== null && !Array.isArray(v);

/** A copy of `container` with `value` at `path` under it; the containers on the way are copied, the rest shared. */
function withValueAt(container: unknown, path: readonly string[], value: number): unknown {
  const [key, ...rest] = path;
  if (key === undefined) {
    return value;
  }
  if (Array.isArray(container)) {
    const copy = [...container];
    const index = Number(key);
    copy[index] = withValueAt(copy[index], rest, value);
    return copy;
  }
  const own = isObj(container) ? container : {};
  return { ...own, [key]: withValueAt(own[key], rest, value) };
}

/** A copy of `node` with each of `values` that works out set at `textScale`. */
function withScaled(node: WidgetNode, values: readonly RangeScaled[] | undefined, textScale: number): Obj {
  let out: unknown = { ...node };
  for (const s of values ?? []) {
    const value = textScaledValue(s.expr, textScale);
    if (value !== undefined) {
      out = withValueAt(out, s.path, value);
    }
  }
  return out as Obj;
}

/** A node's slots with each widget in them, alone or in a list, through `visit`. */
function mapSlots(slots: Readonly<Record<string, unknown>>, visit: (node: WidgetNode) => WidgetNode): Obj {
  const out: Obj = {};
  for (const [k, v] of Object.entries(slots)) {
    out[k] = Array.isArray(v) ? v.map((x) => visit(x as WidgetNode)) : isObj(v) ? visit(v as unknown as WidgetNode) : v;
  }
  return out;
}

/**
 * `root` with each value of `scaled` worked out at `textScale`, on the node of its id; `root` itself when there are
 * none. A value whose expression does not work out keeps what the canvas drew.
 */
export function atTextScale(
  root: WidgetNode | null,
  scaled: readonly RangeScaled[] | undefined,
  textScale: number,
): WidgetNode | null {
  if (root === null || scaled === undefined || scaled.length === 0) {
    return root;
  }
  const byId = new Map<string, RangeScaled[]>();
  for (const s of scaled) {
    byId.set(s.id, [...(byId.get(s.id) ?? []), s]);
  }
  const visit = (node: WidgetNode): WidgetNode => {
    const copy = withScaled(node, byId.get(node.id), textScale);
    if (node.children !== undefined) {
      copy["children"] = node.children.map(visit);
    }
    if (node.slots !== undefined) {
      copy["slots"] = mapSlots(node.slots, visit);
    }
    return copy as unknown as WidgetNode;
  };
  return visit(root);
}
