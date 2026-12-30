// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * What keeps a large page from rendering the parts a change does not touch (STU-121): props that hold their identity
 * while they say the same, and overlays that wait until they are opened.
 */

import type { I18n } from "@lingui/core";
import { useLingui } from "@lingui/react";
import { type ComponentType, type FunctionComponent, memo, type ReactNode, useCallback, useMemo, useRef } from "react";
import { shallow } from "zustand/shallow";

/**
 * `next`, or the value held from an earlier render while `same` finds no difference between them: a value worked out
 * again from new inputs keeps its identity when the answer is the same. `same` compares one level deep by default.
 */
export function useKept<T>(next: T, same: (held: T, next: T) => boolean = shallow): T {
  const held = useRef(next);
  if (held.current !== next && !same(held.current, next)) {
    held.current = next;
  }
  return held.current;
}

/** Whether two lists hold the same items in the same order, each compared by `same` (one level deep by default). */
export function sameList<T>(a: readonly T[], b: readonly T[], same: (x: T, y: T) => boolean = shallow): boolean {
  return a.length === b.length && a.every((x, i) => same(x, b[i] as T));
}

/** A list whose items keep their identity while they are the same, and the list while all of them are. */
export function useKeptList<T>(next: readonly T[], same: (held: T, next: T) => boolean = shallow): readonly T[] {
  const held = useRef(next);
  if (held.current !== next) {
    const was = held.current;
    const items = next.map((x, i) => (i < was.length && same(was[i] as T, x) ? (was[i] as T) : x));
    held.current = shallow(was, items) ? was : items;
  }
  return held.current;
}

/**
 * `handler` under one identity for the component's lifetime; a call runs the handler of the latest render. For what a
 * person or an effect sets off only: a function a child calls while it renders must change with its answer
 * (`useCallback`), or the child keeps showing the old one.
 */
export function useHandler<A extends readonly unknown[], R>(handler: (...args: A) => R): (...args: A) => R {
  const latest = useRef(handler);
  latest.current = handler;
  return useCallback((...args: A) => latest.current(...args), []);
}

/** `value`, or while `hold` is true the last one from before: what a passing state must not set off waits for its end. */
export function useHeldWhile<T>(hold: boolean, value: T): T {
  const held = useRef(value);
  if (!hold) {
    held.current = value;
  }
  return held.current;
}

/** An area's messages, made once per locale and catalogue rather than on every render. */
export function useMessages<M>(messages: (i18n: I18n) => M): M {
  // Lingui's context is a new object each time the locale or its catalogue changes, while its `i18n` stays the same.
  const lingui = useLingui();
  return useMemo(() => messages(lingui.i18n), [lingui, messages]);
}

/**
 * An overlay that takes new props only while it is open, and as it opens or closes: closed, it shows nothing, so the
 * page's changes wait until it opens with the latest of them.
 */
export function whileOpen<P extends { readonly open: boolean }>(overlay: FunctionComponent<P>): ComponentType<P> {
  return memo(overlay, (was, next) => (!was.open && !next.open) || shallow(was, next)) as ComponentType<P>;
}

/** A closed dialog in a component that also shows other things: what is inside renders while it is open, as `whileOpen`. */
export const WhileOpen = whileOpen(function WhileOpen(props: { readonly open: boolean; readonly children: ReactNode }) {
  return props.children;
});
