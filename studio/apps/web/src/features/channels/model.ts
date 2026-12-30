// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { action, type ChannelClass, limitDefault, widget } from "@plux/schema";
import type { Problem } from "@plux/validator";

/**
 * What the USSD channel makes of a document (CHN-002, CHN-006): the class of a widget or an action, the room of a
 * label, and the two one-click fixes of a blocked element (CHN-005). Every change is a recipe on a document draft, so it
 * goes through the edit pipeline as one undo step.
 */

export const USSD = "ussd";
export const BLOCKED_CODE = "PLX-2400";

type Obj = Record<string, unknown>;
const isObj = (v: unknown): v is Obj => typeof v === "object" && v !== null && !Array.isArray(v);

/** The findings about a text channel (§5.13 of the P17 plan). */
export const isChannelProblem = (p: Pick<Problem, "code">): boolean => /^PLX-240[0-6]$/.test(p.code);

export const widgetClass = (type: string): ChannelClass | undefined => widget(type)?.channels[USSD];
export const actionClass = (name: string): ChannelClass | undefined => action(name)?.channels[USSD];

/** The flow that reaches a blocked element, as the compiler words it ("Reached by a → b."). */
export function flowOf(message: string): string {
  return /Reached by (.+?)\. Hide it on USSD/.exec(message)?.[1] ?? "";
}

/** The characters of the GSM-7 basic set and its extension table, as the compiler counts them (USSD-016). */
const GSM_BASIC =
  "@£$¥èéùìòÇ\nØø\rÅåΔ_ΦΓΛΩΠΨΣΘΞÆæßÉ !\"#¤%&'()*+,-./0123456789:;<=>?¡ABCDEFGHIJKLMNOPQRSTUVWXYZÄÖÑÜ§¿abcdefghijklmnopqrstuvwxyzäöñüà";
const GSM_EXTENSION = "\f^{}\\[~]|€";

/** The room a text takes on a screen: GSM-7 septets (an extension character takes two), or UCS-2 code units. */
export function screenLength(text: string): { readonly length: number; readonly unicode: boolean } {
  let length = 0;
  for (const c of text) {
    if (GSM_EXTENSION.includes(c)) {
      length += 2;
    } else if (GSM_BASIC.includes(c)) {
      length += 1;
    } else {
      return { length: text.length, unicode: true };
    }
  }
  return { length, unicode: false };
}

/** The number and dot before a choice on a screen; the compiler subtracts the same (choicePrefix). */
const CHOICE_PREFIX = 3;

/** How much of a screen a choice label may take, from the limits registry. */
export function labelBudget(text: string): {
  readonly used: number;
  readonly limit: number;
  readonly unicode: boolean;
} {
  const { length, unicode } = screenLength(text);
  const screen = limitDefault(unicode ? "ussd.screenCharsUnicode" : "ussd.screenCharsGsm");
  return { used: length, limit: screen - CHOICE_PREFIX, unicode };
}

/** The segments of an SMS (3GPP TS 23.038): 160 or 70 characters alone, 153 or 67 in a joined message. */
export function smsSegments(text: string): {
  readonly segments: number;
  readonly length: number;
  readonly unicode: boolean;
} {
  const { length, unicode } = screenLength(text);
  const [single, joined] = unicode ? [70, 67] : [160, 153];
  return { segments: length === 0 ? 0 : length <= single ? 1 : Math.ceil(length / joined), length, unicode };
}

/** The value a JSON Pointer names (RFC 6901), or undefined. */
export function at(doc: unknown, pointer: string): unknown {
  let value = doc;
  for (const raw of pointer === "" ? [] : pointer.slice(1).split("/")) {
    const seg = raw.replace(/~1/g, "/").replace(/~0/g, "~");
    if (Array.isArray(value)) {
      value = value[Number(seg)];
    } else if (isObj(value)) {
      value = value[seg];
    } else {
      return undefined;
    }
  }
  return value;
}

/** `holder.channels.ussd`, created where absent. */
export function ussdOf(holder: Obj): Obj {
  const channels = isObj(holder["channels"]) ? (holder["channels"] as Obj) : {};
  const ussd = isObj(channels[USSD]) ? (channels[USSD] as Obj) : {};
  channels[USSD] = ussd;
  holder["channels"] = channels;
  return ussd;
}

/** Sets or clears one channel setting of a node, step, page or plugin; empty containers are removed. */
export function setSetting(holder: Obj, key: string, value: unknown): void {
  const ussd = ussdOf(holder);
  if (value === undefined || value === "" || value === false) {
    delete ussd[key];
  } else {
    ussd[key] = value;
  }
  const channels = holder["channels"] as Obj;
  if (Object.keys(ussd).length === 0) {
    delete channels[USSD];
  }
  if (Object.keys(channels).length === 0) {
    delete holder["channels"];
  }
}

export type Recipe = (draft: unknown) => void;

/** A recipe on the object at `pointer`. */
export function onPointer(pointer: string, change: (holder: Obj) => void): Recipe {
  return (draft) => {
    const holder = at(draft, pointer);
    if (isObj(holder)) {
      change(holder);
    }
  };
}

/** The smallest alternative of a widget: one line of text. */
export const textAlternative = (id: string, text: string): Obj => ({ id, type: "Text", props: { text } });
/** The smallest alternative of an action: a line on the next screen. */
export const toastAlternative = (message: string): Obj => ({ action: "showToast", input: { message } });

export interface ChannelFix {
  readonly kind: "hide" | "alternative";
  readonly recipe: Recipe;
}

/**
 * Whether a blocked element of the loaded project is still blocked in the page as it is now. Only the whole-project check
 * finds them (the channel's flows), so a page's own check must not drop them; hiding the element or giving it an
 * alternative, the two one-click fixes (STU-136), resolves one at once.
 */
export function stillBlocked(problem: Pick<Problem, "code" | "path">, doc: unknown): boolean {
  if (problem.code !== BLOCKED_CODE) {
    return false;
  }
  const element = problem.path.replace(/\/action$/, "");
  if (!isObj(at(doc, element))) {
    return false;
  }
  const parts = element.split("/");
  return parts.every((_, i) => {
    const pointer = parts.slice(0, i + 1).join("/");
    const channels = at(doc, `${pointer}/channels/ussd`);
    if (!isObj(channels)) {
      return true;
    }
    const inside = element.startsWith(`${pointer}/channels/ussd/alternative`);
    return (
      channels["hide"] !== true && channels["exclude"] !== true && (inside || channels["alternative"] === undefined)
    );
  });
}

const STEP = /^(.*\/steps\/\d+)(\/channels\/ussd\/alternative)?\/action$/;

/** Whether a later step of the same graph reads the step's output, which a toast has not. */
function outputRead(doc: unknown, stepPointer: string, step: Obj): boolean {
  const steps = at(doc, stepPointer.slice(0, stepPointer.lastIndexOf("/")));
  const id = step["id"];
  return (
    typeof id === "string" &&
    Array.isArray(steps) &&
    steps.some((s) => s !== step && new RegExp(`\\b${id.replace(/[^\w]/g, "\\$&")}\\.`).test(JSON.stringify(s)))
  );
}

/**
 * The fixes of one blocked element, those that apply only: a page's root cannot be hidden (its page would show
 * nothing), an alternative has none of its own, and a step with branches, or whose output is read, cannot be replaced by
 * a toast.
 */
export function channelFixes(
  problem: Pick<Problem, "code" | "path">,
  doc: unknown,
  words: { readonly id: string; readonly text: string },
): readonly ChannelFix[] {
  if (problem.code !== BLOCKED_CODE) {
    return [];
  }
  const step = STEP.exec(problem.path);
  if (step !== null) {
    const pointer = step[1] ?? "";
    const holder = at(doc, pointer);
    if (!isObj(holder)) {
      return [];
    }
    const hide: ChannelFix = {
      kind: "hide",
      recipe: onPointer(pointer, (s) => {
        setSetting(s, "alternative", undefined);
        setSetting(s, "hide", true);
      }),
    };
    if (step[2] !== undefined || holder["branches"] !== undefined || outputRead(doc, pointer, holder)) {
      return [hide];
    }
    return [
      hide,
      {
        kind: "alternative",
        recipe: onPointer(pointer, (s) => setSetting(s, "alternative", toastAlternative(words.text))),
      },
    ];
  }
  const node = at(doc, problem.path);
  if (!isObj(node) || typeof node["type"] !== "string") {
    return [];
  }
  const out: ChannelFix[] = [];
  if (problem.path !== "/root") {
    out.push({ kind: "hide", recipe: onPointer(problem.path, (n) => setSetting(n, "hide", true)) });
  }
  if (!problem.path.includes("/channels/ussd/alternative")) {
    out.push({
      kind: "alternative",
      recipe: onPointer(problem.path, (n) => setSetting(n, "alternative", textAlternative(words.id, words.text))),
    });
  }
  return out;
}

export interface SmsTemplateRef {
  readonly key: string;
  readonly params: readonly { readonly name: string; readonly type: string; readonly required: boolean }[];
}

/** The templates a plugin document declares. */
export function smsTemplatesOf(plugin: unknown): readonly SmsTemplateRef[] {
  const list = isObj(plugin) ? plugin["smsTemplates"] : undefined;
  return (Array.isArray(list) ? list.filter(isObj) : []).map((t) => ({
    key: String(t["key"] ?? ""),
    params: (Array.isArray(t["params"]) ? t["params"].filter(isObj) : []).map((p) => ({
      name: String(p["name"] ?? ""),
      type: String(p["type"] ?? "string"),
      required: p["required"] === true,
    })),
  }));
}

const named = (list: unknown): readonly Obj[] => (Array.isArray(list) ? list.filter(isObj) : []);
const marked = (list: readonly Obj[]): readonly Obj[] => list.filter((e) => e["sensitive"] === true);

/**
 * The expression paths of values tagged sensitive (SCH-012) in the app, plugin and owner documents: state entries and
 * form fields. An SMS must carry none of them (SEC-092).
 */
export function sensitivePaths(app: unknown, plugin: unknown, owner: unknown): readonly string[] {
  const state = (scope: string, doc: unknown) =>
    isObj(doc) ? marked(named(doc["state"])).map((e) => `${scope}.${String(e["name"])}`) : [];
  const forms = isObj(owner)
    ? named(owner["forms"]).flatMap((f) =>
        marked(named(f["fields"])).map((x) => `page.${String(f["name"])}.values.${String(x["name"])}`),
      )
    : [];
  return [...state("app", app), ...state("plugin", plugin), ...state("page", owner), ...forms];
}

/** Whether an input value's expression reads one of `paths`. */
export function readsAny(value: unknown, paths: readonly string[]): boolean {
  const expr = isObj(value) && typeof value["$expr"] === "string" ? value["$expr"] : "";
  return paths.some((p) => new RegExp(`(^|[^\\w.])${p.replaceAll(".", "\\.")}(?![\\w])`).test(expr));
}
