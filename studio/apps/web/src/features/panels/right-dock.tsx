// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import type { I18n } from "@lingui/core";
import { useLingui } from "@lingui/react";
import { enums, type PropDescriptor, valueTypes, widget } from "@plux/schema";
import { Button, Icon, type IconName, Input, Menu, Select, Textarea, Tooltip, TypeTag, tooltipDelayMs } from "@plux/ui";
import { InputGroup, InputGroupAddon, InputGroupInput } from "@plux/ui/components/input-group";
import { Switch } from "@plux/ui/components/switch";
import { TooltipProvider } from "@plux/ui/components/tooltip";
import type { Problem } from "@plux/validator";
import {
  type ChangeEvent,
  Fragment,
  lazy,
  memo,
  type ReactNode,
  Suspense,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { actionGraphMessages } from "../action-graph/action-graph.messages.ts";
import { aiMessages } from "../ai/ai.messages.ts";
import { NodeChannelPanel } from "../channels/channel-panel.tsx";
import { PluginChannels } from "../channels/plugin-channels.tsx";
import { designerMessages } from "../designers/designers.messages.ts";
import { findDocument } from "../designers/use-document.ts";
import { useCanEdit, useContents, useEditor, useEditSession } from "../editor/editor-provider.tsx";
import type { JsonValue } from "../editor/json-patch.ts";
import { jsonEditorMessages } from "../json-editor/json-editor.messages.ts";
import { InstanceOverrides } from "../library/canvas/instance-overrides.tsx";
import { ExtractKeyDialog, localisationMessages, useL10nSessions } from "../localisation/index.ts";
import { assetUrl, listAssetRecipe, playedKinds } from "../plugin-canvas/dynamic-assets.ts";
import { linkMessages } from "../plugin-canvas/links.messages.ts";
import { routeOptions } from "../plugin-canvas/links.ts";
import { LIST_TYPES } from "../plugin-canvas/list-preview.ts";
import { setOverrideRecipe } from "../plugin-canvas/locale-overrides.ts";
import { cubicPointsOf, setAnimationRecipe } from "../plugin-canvas/motion.ts";
import { documentJson, type Node, readPlugin } from "../plugin-canvas/plugin-model.ts";
import type { ScreenCost } from "../plugin-canvas/screen-costs.ts";
import { uuidv7 } from "../plugin-canvas/screens.ts";
import { type EditFn, type EditPageFn, findNode } from "../plugin-canvas/select/edits.ts";
import { type NodeIndex, widgetCount } from "../plugin-canvas/select/tree.ts";
import { stateTypes } from "../plugin-canvas/state-values.ts";
import { setStyleRecipe } from "../plugin-canvas/theme-round-trip.ts";
import type { PxlLanguage } from "../problems/use-validation.ts";
import { rustEditorMessages } from "../rust-editor/rust-editor.messages.ts";
import type { TestsClient } from "../rust-editor/test-runner.ts";
import { stateMessages } from "../state-designer/index.ts";
import { ActionsTab } from "./actions-tab.tsx";
import { typeIcon } from "./catalogue.ts";
import { conditionMessages } from "./condition-panel.messages.ts";
import { ConditionPanel } from "./condition-panel.tsx";
import { DockTabs, type Pane, useStoredFlag } from "./dock-tabs.tsx";
import { FoldCard, FoldInline, FoldList } from "./fold.tsx";
import { FormFieldPanel } from "./form-field-panel.tsx";
import { bindFieldRecipe, formsOf, INPUT_TYPES } from "./forms-model.ts";
import { IconField } from "./icon-field.tsx";
import { ImageSourceField } from "./image-field.tsx";
import { InstanceCard, InstancePreviewContext } from "./instance-card.tsx";
import { clearOverridesRecipe, flipRecipe, pinRecipe, setPropsRecipe, sizingRecipe } from "./layout-model.ts";
import { ConstraintsEditor, LayoutPanel, layoutContextShows } from "./layout-panel.tsx";
import { addStateRecipe, ListPanel } from "./list-panel.tsx";
import { LocaleTools } from "./locale-tools.tsx";
import { MapEditor, mapTypes } from "./map-editor.tsx";
import { MediaFilePicker } from "./media-field.tsx";
import { motionMessages } from "./motion-panel.messages.ts";
import { CurveSelect, MotionPanel } from "./motion-panel.tsx";
import { pageSettingsMessages } from "./page-settings.messages.ts";
import { PageSettingsTab } from "./page-settings.tsx";
import { panelMessages, panelsMessages } from "./panels.messages.ts";
import { groupIcons, groupOrder, type PropGroup, propGroupOf } from "./prop-groups.ts";
import { AlignmentPicker, PropRow, propLabel, SegmentedChoice, segmentable, valueSummary } from "./prop-row.tsx";
import {
  type Breakpoint,
  bindingOf,
  breakpoints,
  editorKind,
  hasLines,
  type InsetSide,
  insetOf,
  insetSides,
  isAccessibility,
  nodesById,
  type Obj,
  pickerHex,
  pointerOf,
  problemsAt,
  projectSources,
  setPropRecipe,
  setSemanticsRecipe,
  sharedProps,
  sharedValue,
  unitOf,
  withInset,
} from "./properties-model.ts";
import type { PxlEditorSource } from "./pxl-editor.tsx";
import { type PxlScopeCache, pxlSource } from "./pxl-source.ts";
import { ShapeEditor, StateValueEditor, stateInnerOf, TokenNumber } from "./state-editors.tsx";
import { lockedIds } from "./studio-meta.ts";
import { styleMessages } from "./style.messages.ts";
import { ColorField, DecorationEditor, TextStyleEditor } from "./style-editors.tsx";
import { CodeTab, JsonTab, LocalisationTab, PerformanceTab } from "./tab-panels.tsx";
import { tabMessages } from "./tabs.messages.ts";
import { ThemeCard } from "./theme-card.tsx";
import { complete, emptyValue, fieldsOf, newEntry } from "./value-defaults.ts";
import "./inspector.css";

/** Milliseconds a PXL field waits after the last keystroke before the validator worker checks it (F9). */
export const PXL_DEBOUNCE_MS = 300;

/** The CodeMirror editor is its own chunk: it loads when the first PXL field opens, not with the shell (STU-122). */
const PxlEditor = lazy(() => import("./pxl-editor.tsx"));

const enumNames: ReadonlySet<string> = new Set(enums.map((e) => e.name));
const constantsOf = (type: string) => valueTypes.find((v) => v.name === type)?.constants ?? [];

type Messages = ReturnType<typeof panelMessages>;
type Check = (expr: string) => Promise<readonly string[]>;

export interface Sources {
  readonly tokens: readonly string[];
  /** The theme's `cubicBezier` tokens with their control points, which a `Curve` prop may bind. */
  readonly curves?: Readonly<Record<string, readonly [number, number, number, number]>>;
  readonly keys: readonly { readonly id: string; readonly key: string }[];
  readonly check: Check | undefined;
  /** The language service for the field's expression; undefined without the validator module. */
  readonly pxl?: PxlEditorSource | undefined;
  /** What the canvas draws for an expression of this field (PC-23): a mock or a default; undefined if unknown. */
  readonly drawn?: ((expr: string) => string | undefined) | undefined;
  /** Moves a text to a translation key (I18N-007): offered beside each translatable text; absent where none can be made. */
  readonly extract?:
    | { readonly label: string; readonly start: (text: string, write: (reference: unknown) => void) => void }
    | undefined;
}

export interface EditorProps {
  readonly type: string;
  readonly name: string;
  readonly value: unknown;
  readonly mixed: boolean;
  readonly unit: string;
  /** The descriptor's constraints on the value, where it has some. */
  readonly limits?: PropDescriptor["constraints"];
  /** The property takes a written value only (`bindable: false`): no expression or translation key is offered. */
  readonly literal?: boolean;
  /** The value is an entry of a list, which leaves its fields' names no room beside their editors. */
  readonly inList?: boolean;
  readonly readOnly: boolean;
  readonly sources: Sources;
  readonly m: Messages;
  readonly onChange: (value: unknown) => void;
  /** Ends a burst of changes (blur): the next change starts a new undo step. */
  readonly onEnd: () => void;
}

const isObj = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null && !Array.isArray(v);

/** The button beside a translatable text that moves it to a translation key; nothing beside a value that is no text. */
function ExtractButton(p: {
  readonly sources: Sources;
  readonly value: unknown;
  readonly write: (reference: unknown) => void;
}) {
  const { extract } = p.sources;
  const { value } = p;
  return extract === undefined || typeof value !== "string" || value === "" ? null : (
    <Tooltip content={extract.label}>
      <button
        type="button"
        className="prop-mode"
        aria-label={extract.label}
        onClick={() => extract.start(value, p.write)}
      >
        <Icon name="globe" size="pill" />
      </button>
    </Tooltip>
  );
}

/** A field's language service with the app's translation keys, which `t("…")` offers by name (I18N-007). */
const withKeys = (
  source: PxlEditorSource | undefined,
  keys: readonly { readonly id: string; readonly key: string }[],
): PxlEditorSource | undefined => (source === undefined ? undefined : { ...source, keys });
const numberOrUndefined = (s: string): number | undefined =>
  s.trim() === "" || Number.isNaN(Number(s)) ? undefined : Number(s);

function PxlField(p: EditorProps & { expr: string }) {
  const [errors, setErrors] = useState<readonly string[]>([]);
  const [busy, setBusy] = useState(false);
  const [type, setType] = useState("");
  const check = p.sources.check;
  useEffect(() => {
    if (check === undefined || p.expr === "") {
      setErrors([]);
      return undefined;
    }
    let live = true;
    setBusy(true);
    const timer = setTimeout(() => {
      check(p.expr)
        .then((e) => live && setErrors(e))
        .catch(() => live && setErrors([]))
        .finally(() => live && setBusy(false));
    }, PXL_DEBOUNCE_MS);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [check, p.expr]);
  const label = `${p.name}: ${p.m.pxl}`;
  const change = (text: string) => p.onChange(text === "" ? undefined : { $expr: text });
  const plain = (
    <Input
      value={p.expr}
      readOnly={p.readOnly}
      aria-label={label}
      onChange={(e) => change(e.target.value)}
      onBlur={p.onEnd}
    />
  );
  const description = busy ? p.m.pxlChecking : type === "" || p.expr === "" ? undefined : p.m.pxlResultType(type);
  const drawn = p.expr === "" ? undefined : p.sources.drawn?.(p.expr);
  return (
    <div className="prop-pxl">
      {p.sources.pxl === undefined ? (
        plain
      ) : (
        <Suspense fallback={plain}>
          <PxlEditor
            value={p.expr}
            label={label}
            readOnly={p.readOnly}
            source={p.sources.pxl}
            onChange={change}
            onBlur={p.onEnd}
            onType={setType}
          />
        </Suspense>
      )}
      {errors[0] !== undefined ? (
        <p className="prop-pxl-error" role="alert">
          {errors[0]}
        </p>
      ) : (
        description !== undefined && <p className="prop-pxl-note">{description}</p>
      )}
      {drawn !== undefined && (
        <p className="prop-pxl-drawn">
          <Icon name="eye" size="pill" />
          <span>{p.m.pxlDrawn}</span>
          <code>{drawn}</code>
        </p>
      )}
    </div>
  );
}

type TextMode = "literal" | "t" | "expr";

const modeIcons: Record<TextMode, IconName> = { literal: "text-t", t: "translate", expr: "code" };

/** The button at the end of a text field that turns it into a literal, a translation key or a PXL expression. */
function ModeMenu(p: {
  readonly label: string;
  readonly shown: TextMode;
  readonly modes: readonly { readonly value: TextMode; readonly label: string }[];
  readonly disabled: boolean;
  readonly onMode: (mode: TextMode) => void;
}) {
  const current = p.modes.find((x) => x.value === p.shown)?.label ?? "";
  return (
    <Menu
      trigger={
        <button
          type="button"
          className="prop-mode"
          data-mode={p.shown}
          aria-label={current === "" ? p.label : `${p.label}: ${current}`}
          disabled={p.disabled}
        >
          <Icon name={modeIcons[p.shown]} size="pill" />
        </button>
      }
      entries={p.modes.map((x) => ({
        kind: "item" as const,
        id: x.value,
        label: x.label,
        onSelect: () => p.onMode(x.value),
      }))}
    />
  );
}

/** The words a text may be, where its pattern lists them (`^(svg|png)$`). */
function wordsOf(limits: PropDescriptor["constraints"]): readonly string[] | undefined {
  return /^\^\(([\w|]+)\)\$$/.exec(limits?.pattern ?? "")?.[1]?.split("|");
}

/** A written text: one line, or a field that grows with its lines, where Enter breaks the line, for a text of several. */
function LiteralText(p: EditorProps) {
  const field = {
    value: typeof p.value === "string" ? p.value : "",
    placeholder: p.mixed ? p.m.mixed : undefined,
    "aria-label": p.name,
    readOnly: p.readOnly,
    onChange: (e: ChangeEvent<HTMLInputElement | HTMLTextAreaElement>) =>
      p.onChange(e.target.value === "" ? undefined : e.target.value),
    onBlur: p.onEnd,
  };
  return hasLines(p.type, p.name) ? <Textarea rows={1} {...field} /> : <Input {...field} />;
}

/**
 * A binding-aware text editor in one row: the literal (or the translation key) with a button at its end that switches
 * between a literal, a translation key and a PXL expression; an expression opens its editor under the row.
 */
function TextEditor(p: EditorProps) {
  const b = bindingOf(p.value);
  const mode: TextMode = b?.kind === "t" ? "t" : b?.kind === "expr" ? "expr" : "literal";
  const [forced, setForced] = useState<TextMode | null>(null);
  const shown = forced ?? mode;
  const words = wordsOf(p.limits);
  const modes: { value: TextMode; label: string }[] = [
    { value: "literal", label: p.m.literal },
    ...(p.sources.keys.length > 0 ? [{ value: "t" as const, label: p.m.useKey }] : []),
    { value: "expr", label: p.m.pxl },
  ];
  return (
    <div className="prop-text" data-mode={shown}>
      <div className="prop-inline">
        {shown === "literal" && words !== undefined && <ChoiceEditor {...p} label={p.name} names={words} />}
        {shown === "literal" && words === undefined && <LiteralText {...p} />}
        {shown === "t" && (
          <Select
            label={`${p.name}: ${p.m.useKey}`}
            options={p.sources.keys.map((k) => ({ value: k.id, label: k.key }))}
            value={b?.kind === "t" ? b.text : ""}
            disabled={p.readOnly}
            onValueChange={(v) => p.onChange({ $t: v })}
          />
        )}
        {shown === "expr" && <PxlField {...p} expr={b?.kind === "expr" ? b.text : ""} />}
        {p.literal !== true && (
          <ModeMenu
            label={p.m.modeOf(p.name, modes.find((x) => x.value === shown)?.label ?? "")}
            shown={shown}
            modes={modes}
            disabled={p.readOnly}
            onMode={(next) => setForced(next === mode ? null : next)}
          />
        )}
      </div>
    </div>
  );
}

function ColorEditor(p: EditorProps) {
  const b = bindingOf(p.value);
  const hex = pickerHex(p.value);
  return (
    <div className="flex items-center gap-2">
      <input
        type="color"
        aria-label={p.name}
        value={hex}
        disabled={p.readOnly}
        onChange={(e) => p.onChange(e.target.value)}
        onBlur={p.onEnd}
      />
      {p.sources.tokens.length > 0 && (
        <Select
          label={`${p.name}: ${p.m.useToken}`}
          options={p.sources.tokens.map((t) => ({ value: t, label: t }))}
          value={b?.kind === "token" ? b.text : ""}
          disabled={p.readOnly}
          onValueChange={(v) => p.onChange({ $token: v })}
        />
      )}
      {p.mixed && <span className="text-caption text-tertiary">{p.m.mixed}</span>}
    </div>
  );
}

/**
 * Whether a dimension token may be bound to a number: a length, so never a count or a duration, nor a number with a
 * largest value (a ratio, an opacity); a smallest value only where the token reaches it (the compiler refuses these).
 */
const dimensionFits = (px: number, integer: boolean, limits: PropDescriptor["constraints"]): boolean =>
  !integer && limits?.max === undefined && px >= (limits?.min ?? px);

/** A number, bound to the theme's dimension tokens first (PC-21): a bound token shows as a chip. */
function NumberEditor(p: EditorProps & { integer: boolean }) {
  return (
    <TokenNumber
      name={p.name}
      value={p.value}
      readOnly={p.readOnly}
      onChange={p.onChange}
      onEnd={p.onEnd}
      allows={(px) => dimensionFits(px, p.integer, p.limits)}
    >
      <div className="prop-number">
        <Input
          type="number"
          step={p.integer ? 1 : "any"}
          aria-label={p.name}
          value={typeof p.value === "number" ? p.value : ""}
          placeholder={p.mixed ? p.m.mixed : undefined}
          readOnly={p.readOnly}
          onChange={(e) => {
            const n = numberOrUndefined(e.target.value);
            // A duration has no negative value (the compiler refuses one).
            p.onChange(n !== undefined && p.type.startsWith("duration") ? Math.max(0, n) : n);
          }}
          onBlur={p.onEnd}
        />
        {p.unit !== "" && <span className="prop-unit">{p.unit}</span>}
      </div>
    </TokenNumber>
  );
}

function BoolEditor(p: EditorProps) {
  return (
    <span className="prop-switch">
      <Switch
        size="sm"
        aria-label={p.name}
        checked={p.value === true}
        disabled={p.readOnly}
        onCheckedChange={(on) => {
          p.onChange(on);
          p.onEnd();
        }}
      />
      {p.mixed && <span className="text-caption text-tertiary">{p.m.mixed}</span>}
    </span>
  );
}

function InsetsEditor(p: EditorProps) {
  const o = isObj(p.value) ? p.value : {};
  const labels = { left: p.m.left, top: p.m.top, right: p.m.right, bottom: p.m.bottom };
  // `{ all: 16 }` shows 16 on every side; editing one side keeps the others (PC-33).
  const change = (side: InsetSide, text: string) => p.onChange(withInset(o, side, numberOrUndefined(text)));
  return (
    <div className="prop-insets">
      {insetSides.map((side) => (
        <Tooltip key={side} content={labels[side]}>
          <span className="prop-inset">
            <span className="prop-inset-side" aria-hidden="true">
              {labels[side].charAt(0)}
            </span>
            <Input
              type="number"
              aria-label={`${p.name} ${labels[side]}`}
              value={insetOf(o, side) ?? ""}
              placeholder={p.mixed ? p.m.mixed : "0"}
              readOnly={p.readOnly}
              onChange={(e) => change(side, e.target.value)}
              onBlur={p.onEnd}
            />
          </span>
        </Tooltip>
      ))}
    </div>
  );
}

/** Alignment constants and enum values are both a pick from named options: a segmented control when they are few. */
function ChoiceEditor(p: EditorProps & { names: readonly string[]; label: string }) {
  if (segmentable(p.names) && !p.mixed) {
    return (
      <SegmentedChoice
        label={p.label}
        names={p.names}
        value={typeof p.value === "string" ? p.value : undefined}
        readOnly={p.readOnly}
        onChange={(v) => {
          p.onChange(v);
          p.onEnd();
        }}
      />
    );
  }
  return (
    <Select
      label={p.label}
      options={p.names.map((n) => ({ value: n, label: n }))}
      value={typeof p.value === "string" ? p.value : ""}
      placeholder={p.mixed ? p.m.mixed : p.m.unset}
      disabled={p.readOnly}
      onValueChange={(v) => {
        p.onChange(v);
        p.onEnd();
      }}
    />
  );
}

/** A `map<…>` value: a name and a value per entry, each value edited as its type. */
function NamedValues(p: EditorProps) {
  const inner = mapTypes(p.type).value;
  return (
    <MapEditor
      value={p.value}
      empty={emptyValue(inner)}
      readOnly={p.readOnly}
      m={p.m}
      onChange={p.onChange}
      onEnd={p.onEnd}
    >
      {(key, value, set) => (
        <ValueEditor
          {...p}
          type={inner}
          limits={undefined}
          name={`${p.name}.${key}`}
          value={value}
          mixed={false}
          onChange={set}
        />
      )}
    </MapEditor>
  );
}

function ListEditor(p: EditorProps) {
  const item = p.type.replace(/\?$/, "").slice("list<".length, -1);
  const items = Array.isArray(p.value) ? p.value : [];
  const set = p.onChange;
  return (
    <div className="flex flex-col gap-2">
      {items.map((v, i) => (
        // biome-ignore lint/suspicious/noArrayIndexKey: list items have no identity of their own
        <div key={i} className="flex items-start gap-2">
          <ValueEditor
            {...p}
            inList
            type={item}
            limits={undefined}
            name={`${p.name} ${i + 1}`}
            value={v}
            mixed={false}
            onChange={(nv) => set(items.map((x, j) => (j === i ? nv : x)))}
          />
          <Button
            variant="ghost"
            size="sm"
            disabled={p.readOnly}
            aria-label={p.m.removeItem(i + 1)}
            onClick={() => {
              set(items.filter((_, j) => j !== i));
              p.onEnd();
            }}
          >
            <Icon name="x" />
          </Button>
        </div>
      ))}
      <Button
        variant="ghost"
        size="sm"
        className="prop-add"
        disabled={p.readOnly}
        onClick={() => {
          set([...items, newEntry(item)]);
          p.onEnd();
        }}
      >
        <Icon name="plus" size="pill" />
        {p.m.addItem}
      </Button>
    </div>
  );
}

/** A `WidgetState…` value: one state at a time, each edited as the type it holds (PC-21). */
function StateEditor(p: EditorProps & { inner: string }) {
  return (
    <StateValueEditor
      name={p.name}
      inner={p.inner}
      value={p.value}
      readOnly={p.readOnly}
      onChange={p.onChange}
      onEnd={p.onEnd}
    >
      {(state, value, set) => (
        <ValueEditor {...p} type={p.inner} name={`${p.name}.${state}`} value={value} mixed={false} onChange={set} />
      )}
    </StateValueEditor>
  );
}

/** A value type with an editor of its own (states, shapes, decorations, text styles); others edit their fields. */
function StyleObjectEditor(p: EditorProps & { bare: string }) {
  const own = { name: p.name, value: p.value, readOnly: p.readOnly, onChange: p.onChange, onEnd: p.onEnd };
  const inner = stateInnerOf(p.bare);
  if (inner !== undefined) {
    return <StateEditor {...p} inner={inner} />;
  }
  if (p.bare === "ShapeBorder") {
    return <ShapeEditor {...own} />;
  }
  if (p.bare === "BoxConstraints") {
    return <ConstraintsEditor {...own} />;
  }
  if (p.bare === "BoxDecoration") {
    return <DecorationEditor {...own} />;
  }
  if (p.bare === "IconData") {
    return <IconField {...own} />;
  }
  if (p.bare === "ImageSource") {
    return <ImageSourceField {...own} />;
  }
  return p.bare === "TextStyle" ? <TextStyleEditor {...own} /> : <ObjectEditor {...p} />;
}

/** A colour property: the swatch field with the theme's roles and tokens (STU-062, THM-001). */
function StyleColor(p: EditorProps) {
  const b = bindingOf(p.value);
  return b?.kind === "expr" ? (
    <ColorEditor {...p} />
  ) : (
    <ColorField
      name={p.name}
      value={p.value}
      mixed={p.mixed}
      readOnly={p.readOnly}
      onChange={p.onChange}
      onEnd={p.onEnd}
    />
  );
}

const isMoney = (type: string): boolean => type.replace(/\?$/, "") === "money";

/** A field of an object: an amount of money in it can be bound whole, as a property of that type can. */
function FieldEditor(p: EditorProps) {
  return isMoney(p.type) ? <BoundValueEditor {...p} /> : <ValueEditor {...p} />;
}

/**
 * The fields of a value written as an object. An amount of money is one value to the compiler (SCH-010), so its own
 * fields hold written values only.
 */
function ObjectEditor(p: EditorProps) {
  const bare = p.type.replace(/\?$/, "");
  const fields = fieldsOf(bare);
  const o = isObj(p.value) ? p.value : {};
  const change = (field: string, nv: unknown) => {
    const next = { ...o };
    if (nv === undefined) {
      delete next[field];
    } else {
      next[field] = nv;
    }
    p.onChange(Object.keys(next).length === 0 ? undefined : complete(bare, next));
  };
  // Plain fields first, on the grid; then each composite field folded with a summary, the first open (MR-3).
  const ordered = [...fields.filter((f) => !wideType(f.type)), ...fields.filter((f) => wideType(f.type))];
  const firstWide = ordered.find((f) => wideType(f.type))?.name;
  return (
    <div className="prop-grid prop-grid-nested">
      {ordered.map((f) => (
        <PropRow
          key={f.name}
          name={f.name}
          set={o[f.name] !== undefined}
          wide={wideType(f.type)}
          stacked={p.inList === true}
          extra={
            f.translatable === true ? (
              <ExtractButton sources={p.sources} value={o[f.name]} write={(reference) => change(f.name, reference)} />
            ) : undefined
          }
          summary={valueSummary(o[f.name], p.m.unset)}
          defaultOpen={f.name === firstWide}
          resetLabel={p.m.clearProp(f.name)}
          onReset={p.readOnly ? undefined : () => change(f.name, undefined)}
        >
          <FieldEditor
            {...p}
            literal={p.literal === true || isMoney(bare)}
            type={f.type}
            limits={"constraints" in f ? (f.constraints as PropDescriptor["constraints"]) : undefined}
            name={`${p.name}.${f.name}`}
            value={o[f.name]}
            mixed={false}
            unit=""
            onChange={(nv) => change(f.name, nv)}
          />
        </PropRow>
      ))}
    </div>
  );
}

/** A Curve prop: one of Flutter's named curves, or a cubic Bézier's four control points. */
/**
 * A `Curve` prop: a named curve or a cubic Bézier's points (build log row 48), or one of the theme's `cubicBezier`
 * tokens — bound, a chip that unbinds to the token's points; unbound, a menu of the tokens beside the curve.
 */
function CurvePropEditor(p: EditorProps) {
  const m = motionMessages(useLingui().i18n);
  const sm = styleMessages(useLingui().i18n);
  const curves = p.sources.curves ?? {};
  const token = isObj(p.value) && typeof p.value["$token"] === "string" ? p.value["$token"] : undefined;
  const set = (v: unknown) => {
    p.onChange(v);
    p.onEnd();
  };
  if (token !== undefined) {
    const points = curves[token];
    return (
      <div className="token-number">
        <Tooltip content={token}>
          <span className="token-chip">
            <Icon name="link" size="pill" />
            <span className="truncate">{token}</span>
          </span>
        </Tooltip>
        {!p.readOnly && (
          <button
            type="button"
            className="token-unbind"
            aria-label={sm.unbindToken(token)}
            onClick={() => set(points === undefined ? "fastOutSlowIn" : [...points])}
          >
            <Icon name="x" size="pill" />
          </button>
        )}
      </div>
    );
  }
  const value = cubicPointsOf(p.value) ?? (typeof p.value === "string" ? p.value : undefined);
  const paths = Object.keys(curves).sort();
  return (
    <div className="motion-pair">
      <CurveSelect
        m={m}
        label={p.name}
        value={value}
        ro={p.readOnly}
        set={(v) => set(typeof v === "string" ? v : [...v])}
      />
      {paths.length > 0 && !p.readOnly && (
        <Menu
          trigger={
            <button type="button" className="token-pick" aria-label={sm.bindToken(p.name)}>
              <Icon name="link" size="pill" />
            </button>
          }
          entries={paths.map((path) => ({
            kind: "item" as const,
            id: path,
            label: `${path} · ${curves[path]?.join(", ") ?? ""}`,
            onSelect: () => set({ $token: path }),
          }))}
        />
      )}
    </div>
  );
}

/** The object types an app keeps in its state and hands to a widget whole, such as the ends of a range slider. */
const WHOLE_VALUES: ReadonlySet<string> = new Set(["LatLng", "RangeLabels", "RangeValues", "money"]);

/** Whether a property of `type` can be given by one PXL expression beside its own editor. */
const takesExpression = (type: string): boolean =>
  ["number", "int", "bool", "enum", "list"].includes(editorKind(type, enumNames)) ||
  WHOLE_VALUES.has(type.replace(/\?$/, ""));

/**
 * A property's editor with the choice every text already has: a fixed value or a PXL expression (STU-062). Text and
 * colour editors handle expressions themselves.
 */
export function BoundValueEditor(p: EditorProps) {
  const b = bindingOf(p.value);
  const [forced, setForced] = useState<TextMode | null>(null);
  const literalOnly = p.literal === true && b === null;
  if (literalOnly || !takesExpression(p.type) || (b !== null && b.kind !== "expr")) {
    return <ValueEditor {...p} />;
  }
  const mode: TextMode = b === null ? "literal" : "expr";
  const shown = forced ?? mode;
  const modes: { value: TextMode; label: string }[] = [
    { value: "literal", label: p.m.literal },
    { value: "expr", label: p.m.pxl },
  ];
  return (
    <div className="prop-text" data-mode={shown}>
      <div className="prop-inline">
        {shown === "expr" ? (
          <PxlField {...p} expr={b?.text ?? ""} />
        ) : (
          <ValueEditor {...p} value={b === null ? p.value : undefined} />
        )}
        <ModeMenu
          label={p.m.modeOf(p.name, modes.find((x) => x.value === shown)?.label ?? "")}
          shown={shown}
          modes={modes}
          disabled={p.readOnly}
          onMode={(next) => setForced(next === mode ? null : next)}
        />
      </div>
    </div>
  );
}

/** Recursive value editor: one control per type; nested objects and lists edit their fields and items. */
export function ValueEditor(p: EditorProps) {
  const kind = editorKind(p.type, enumNames);
  const bare = p.type.replace(/\?$/, "");
  switch (kind) {
    case "number":
    case "int":
      return <NumberEditor {...p} integer={kind === "int"} />;
    case "bool":
      return <BoolEditor {...p} />;
    case "color":
      return <StyleColor {...p} />;
    case "insets":
      return <InsetsEditor {...p} />;
    case "alignment": {
      const names = constantsOf("Alignment").map((c) => c.name);
      const label = `${p.name}: ${p.m.alignment}`;
      return (
        <AlignmentPicker
          label={label}
          names={names}
          value={typeof p.value === "string" ? p.value : undefined}
          readOnly={p.readOnly}
          onChange={(v) => {
            p.onChange(v);
            p.onEnd();
          }}
          more={<ChoiceEditor {...p} label={label} names={names} />}
        />
      );
    }
    case "enum":
      // A Curve prop may also be a cubic Bézier by its control points, or a curve token (build log row 48).
      if (bare === "Curve" && (bindingOf(p.value) === null || bindingOf(p.value)?.kind === "token")) {
        return <CurvePropEditor {...p} />;
      }
      return (
        <ChoiceEditor
          {...p}
          label={p.name}
          names={(enums.find((e) => e.name === bare)?.values ?? []).map((v) => v.name)}
        />
      );
    case "list":
      return <ListEditor {...p} />;
    case "map":
      return <NamedValues {...p} />;
    case "object":
      return <StyleObjectEditor {...p} bare={bare} />;
    default:
      return <TextEditor {...p} />;
  }
}

interface DockProps {
  readonly screens: readonly { readonly id: string; readonly root: unknown; readonly title?: string }[];
  readonly index: NodeIndex;
  readonly screenOf: ReadonlyMap<string, string>;
  readonly edit: EditFn;
  /** Edits the page's document, for a widget's edit that changes the page's forms too. */
  readonly editPage: EditPageFn;
  /** Page document path by screen ID, to validate PXL fields in the worker. */
  readonly pathOf: ReadonlyMap<string, string>;
  readonly problems: readonly Problem[];
  readonly documents:
    | readonly { readonly path: string; readonly kind: string; readonly content: Uint8Array }[]
    | undefined;
  /** Every document of the app, to offer other plugins' screens as link targets (F6). */
  readonly appDocuments?: readonly { readonly kind: string; readonly content: Uint8Array }[] | undefined;
  /**
   * The app's documents as the canvas's sessions hold them, unsaved edits included: the theme's tokens and the
   * translation keys the pickers offer are app-level documents, not the plugin's (I18N-007). Without them the pickers
   * read `documents`.
   */
  readonly sourceDocuments?:
    | readonly { readonly kind: string; readonly content: Uint8Array; readonly parsed?: unknown }[]
    | undefined;
  /** Validates the page with an edit applied; undefined while the worker is unavailable. */
  readonly validatePage?: ((file: string, data: string) => Promise<readonly Problem[]>) | undefined;
  /** The PXL language service of the loaded project (PXL-007); the inline PXL fields use it. */
  readonly language?: PxlLanguage | undefined;
  /** How many widgets of other screens share a widget's hero tag (PC-29). */
  readonly heroCount?: ((id: string) => number) | undefined;
  /** A condition's design-time value for a widget (PC-25); undefined when only a device knows it. */
  readonly decide?: ((id: string, expr: string) => boolean | undefined) | undefined;
  /** What the canvas draws for a widget's bound expression (PC-23), from page mocks, state defaults and data mocks. */
  readonly drawnValue?: ((id: string, expr: string) => string | undefined) | undefined;
  /**
   * Opens the experiment wizard to vary one property of one widget (STU-103, build log row 329): the widget, the
   * property and its type. Without it no property offers an experiment.
   */
  readonly onPropExperiment?: ((nodeId: string, prop: string, type: string) => void) | undefined;
  /** Opens the full-screen JSON editor (STU-064); the button shows only when given. */
  readonly onOpenJson?: (() => void) | undefined;
  /** Opens the localisation table (STU-063) and the state designer (STU-063); each button shows only when given. */
  readonly onOpenLocalisation?: (() => void) | undefined;
  /** The frame's window size class: the Properties tab edits its layer, so what is edited is what is drawn (PC-33). */
  readonly sizeClass?: Breakpoint | undefined;
  /** What each screen costs, by screen id (PC-34); the Performance tab lists them. */
  readonly screenCosts?: ReadonlyMap<string, ScreenCost> | undefined;
  readonly onOpenState?: (() => void) | undefined;
  /** The app's schema version, for the documents that key extraction creates (I18N-007). */
  readonly schemaVersion?: JsonValue | undefined;
  /** Opens one of the designers (data sources, DB schema, theme) as a full-screen overlay (STU-063). */
  readonly onOpenOverlay?: ((id: "data" | "db" | "theme") => void) | undefined;
  /** Opens the full-screen action graph editor (STU-065); the button shows only when given. */
  readonly onOpenGraph?: (() => void) | undefined;
  /** The plugin's named flows, listed under Logic in the Editors pane, and what opens one in the graph editor. */
  readonly flows?: React.ReactNode;
  /** The plugin's declared types, listed under Data in the Editors pane. */
  readonly types?: React.ReactNode;
  /** The AI assistant's pane (AI-005); without it the rail has none. */
  readonly assistant?: React.ReactNode;
  readonly onOpenFlow?: ((path: string) => void) | undefined;
  readonly onOpenRust?: (() => void) | undefined;
  /** Opens the Rust editor on the named function (Code tab, FN-033). */
  readonly onOpenFunction?: ((name: string) => void) | undefined;
  /** Runs a function's stored tests from the Code tab (FN-034). */
  readonly tests?: TestsClient | undefined;
  /** A request to show a pane (the canvas's toolbar opens Actions, PC-19): a new `n` shows it again. */
  readonly tabRequest?: { readonly tab: string; readonly n: number } | undefined;
}

/** The registry marks string props whose text the user sees (`translatable`, I18N-007). */
const isTranslatable = (prop: PropDescriptor): boolean => prop.translatable === true;

/** The selection's nodes from the edited documents (the session's), falling back to the server's screens. */
function useLiveNodes(p: DockProps): Map<string, Obj> {
  const docs = useContents();
  return useMemo(
    () =>
      nodesById(
        p.screens.map((s) => {
          const file = p.pathOf.get(s.id);
          const content = file === undefined ? undefined : docs[file];
          return isObj(content) && "root" in content ? (content as Obj).root : s.root;
        }),
      ),
    [p.screens, p.pathOf, docs],
  );
}

/** A debounced-field check: the page with the expression applied, validated in the worker; errors at the prop. */
function pageCheck(
  validate: DockProps["validatePage"],
  file: string | undefined,
  content: unknown,
  id: string,
  bp: Breakpoint,
  name: string,
): Check | undefined {
  if (validate === undefined || file === undefined || content === undefined) {
    return undefined;
  }
  return async (expr) => {
    const page = structuredClone(content) as { root?: unknown };
    setPropRecipe(id, bp, name, { $expr: expr })(page.root);
    const ptr = pointerOf(page, id);
    const where = bp === "compact" ? "props" : `responsive/${bp}`;
    const found = await validate(file, JSON.stringify(page));
    return problemsAt(found, file, ptr === null ? null : `${ptr}/${where}/${name}`)
      .filter((x) => x.severity === "error")
      .map((x) => x.message);
  };
}

/** The sections the inspector sorts a widget's properties into, by the property's name. */
/** The properties in their sections, in the inspector's order; empty sections are left out. */
function propGroups(props: readonly PropDescriptor[]): { id: PropGroup; props: PropDescriptor[] }[] {
  return groupOrder
    .map((id) => ({ id, props: props.filter((p) => propGroupOf(p.name) === id) }))
    .filter((g) => g.props.length > 0);
}

/** Whether the selection may be edited: the editor can edit and no selected widget is locked in Layers (STU-061). */
function useSelectionEditable(p: DockProps, ids: readonly string[]): { canEdit: boolean; lockedNote: string | null } {
  const canEdit = useCanEdit();
  const locked = useMemo(() => lockedIds(p.screens.map((s) => s.root as Node | undefined)), [p.screens]);
  const note = panelsMessages(useLingui().i18n).lockedNote;
  const isLocked = ids.some((id) => locked.has(id));
  return { canEdit: canEdit && !isLocked, lockedNote: isLocked ? note : null };
}

/** The note a tab shows over a locked selection. */
function LockedNote({ text }: { readonly text: string | null }) {
  return text === null ? null : (
    <p className="locked-note">
      <Icon name="lock" size="pill" />
      {text}
    </p>
  );
}

/**
 * Moving a widget's texts to translation keys (I18N-007): what the editors offer beside a text, the dialog, and the
 * options of an edit — the step of the key and its message while a reference takes the text's place, else its group.
 */
function useExtraction(
  p: DockProps,
  id: string,
  allowed: boolean,
): {
  readonly extract: Sources["extract"];
  readonly dialog: ReactNode;
  readonly stepOr: (group: string) => { readonly step: string } | { readonly group: string };
} {
  const l10n = useL10nSessions();
  const label = localisationMessages(useLingui().i18n).extract;
  const step = useRef<string | undefined>(undefined);
  const [moving, setMoving] = useState<{ readonly text: string; readonly write: (reference: unknown) => void }>();
  return {
    extract: l10n === null || !allowed ? undefined : { label, start: (text, write) => setMoving({ text, write }) },
    stepOr: (group) => (step.current === undefined ? { group } : { step: step.current }),
    dialog: l10n !== null && moving !== undefined && (
      <ExtractKeyDialog
        open
        onClose={() => setMoving(undefined)}
        sessions={l10n}
        text={moving.text}
        prefix={p.index.type.get(id) ?? ""}
        schemaVersion={p.schemaVersion ?? 1}
        newId={uuidv7}
        replaceProp={(reference, of) => {
          step.current = of;
          moving.write(reference);
          step.current = undefined;
        }}
      />
    ),
  };
}

/** One property of the selection in the inspector: its row, its editor, its reset and its "extract to a key". */
function PropertyField(p: {
  readonly prop: PropDescriptor;
  readonly sv: ReturnType<typeof sharedValue>;
  readonly set: boolean;
  readonly bp: Breakpoint;
  readonly canEdit: boolean;
  readonly m: Messages;
  readonly sources: Sources;
  readonly onApply: (value: unknown) => void;
  readonly onEnd: () => void;
  /** Opens the experiment wizard on this property; offered only for a plain value of a type an experiment can vary. */
  readonly onExperiment?: (() => void) | undefined;
  /** The picker of the app's files beside the editor of a media widget's `url`. */
  readonly files?: ReactNode;
  /** A composite property opens at first: the first of its section (MR-3). */
  readonly openAtFirst?: boolean;
}) {
  const { prop, sv, m } = p;
  const value = sv.mixed ? undefined : sv.value;
  const overridden = !sv.mixed && sv.overridden;
  const experiment =
    p.onExperiment !== undefined && experimentPropType(prop.type) && plainValue(value) ? (
      <Tooltip content={m.experimentOnProp(prop.name)}>
        <button type="button" className="prop-mode" aria-label={m.experimentOnProp(prop.name)} onClick={p.onExperiment}>
          <Icon name="flask" size="pill" />
        </button>
      </Tooltip>
    ) : null;
  return (
    <PropRow
      name={prop.name}
      set={p.set}
      override={overridden ? overrideMark[p.bp] : undefined}
      wide={wideType(prop.type)}
      summary={sv.mixed ? m.mixed : valueSummary(value, m.unset)}
      defaultOpen={p.openAtFirst === true}
      resetLabel={overridden ? m.resetOf(prop.name) : m.clearProp(prop.name)}
      onReset={
        p.canEdit
          ? () => {
              p.onApply(undefined);
              p.onEnd();
            }
          : undefined
      }
      extra={
        <>
          {isTranslatable(prop) && <ExtractButton sources={p.sources} value={value} write={p.onApply} />}
          {p.files}
          {experiment}
        </>
      }
    >
      <BoundValueEditor
        limits={prop.constraints}
        literal={prop.bindable === false}
        type={prop.type}
        name={prop.name}
        value={value}
        mixed={sv.mixed}
        unit={unitOf(prop)}
        readOnly={!p.canEdit}
        sources={p.sources}
        m={m}
        onChange={p.onApply}
        onEnd={p.onEnd}
      />
    </PropRow>
  );
}

/** The property types an experiment can vary (`experiment.<key>.<prop>`, ABT-001): text, numbers and switches. */
const EXPERIMENT_TYPES: ReadonlySet<string> = new Set(["string", "string?", "int", "double", "bool"]);

/** Whether an experiment can vary a property of this type. */
export const experimentPropType = (type: string): boolean => EXPERIMENT_TYPES.has(type);

/** Whether `value` is a plain value — not unset, bound, keyed or composite — that a variant can replace. */
const plainValue = (value: unknown): boolean =>
  typeof value === "number" || typeof value === "boolean" || (typeof value === "string" && value !== "");

/** The mark of a size class whose override a property shows. */
const overrideMark: Record<Breakpoint, string | undefined> = { compact: undefined, medium: "M", expanded: "E" };

/** A property whose editor takes the inspector's width under its name: decorations, text styles, objects, lists. */
function wideType(type: string): boolean {
  const kind = editorKind(type, enumNames);
  const bare = type.replace(/\?$/, "");
  return kind === "list" || kind === "map" || (kind === "object" && bare !== "IconData" && bare !== "ImageSource");
}

/** The size class an edit applies to, as a segmented control (WCAG radio group; arrows move, in reading order). */
function SizeClasses(props: {
  readonly bp: Breakpoint;
  readonly labels: Record<Breakpoint, string>;
  readonly label: string;
  readonly onChange: (bp: Breakpoint) => void;
}) {
  const icons: Record<Breakpoint, IconName> = { compact: "device-mobile", medium: "columns", expanded: "monitor" };
  return (
    // biome-ignore lint/a11y/useSemanticElements: a labelled radio group of size classes, not a form's fieldset
    <div
      role="radiogroup"
      aria-label={props.label}
      className="size-classes"
      onKeyDown={(e) => {
        const step = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key];
        if (step === undefined) {
          return;
        }
        e.preventDefault();
        const horizontal = e.key === "ArrowLeft" || e.key === "ArrowRight";
        const rtl = horizontal && getComputedStyle(e.currentTarget).direction === "rtl";
        const at = (breakpoints.indexOf(props.bp) + (rtl ? -step : step) + breakpoints.length) % breakpoints.length;
        props.onChange(breakpoints[at] ?? props.bp);
        e.currentTarget.querySelectorAll<HTMLElement>("[role=radio]")[at]?.focus();
      }}
    >
      {breakpoints.map((b) => (
        <Tooltip key={b} content={`${props.label}: ${props.labels[b]}`}>
          {/* biome-ignore lint/a11y/useSemanticElements: a segmented control's option, styled as a pill */}
          <button
            type="button"
            role="radio"
            aria-checked={props.bp === b}
            aria-label={props.labels[b]}
            tabIndex={props.bp === b ? 0 : -1}
            className="size-class"
            onClick={() => props.onChange(b)}
          >
            <Icon name={icons[b]} size="pill" />
            <span className="size-class-name">{props.labels[b]}</span>
          </button>
        </Tooltip>
      ))}
    </div>
  );
}

/** The recipe that sets node `id`'s `visible` (a boolean or an expression) or, with undefined, removes it (PC-25). */
function setVisibleRecipe(id: string, value: unknown): (root: unknown) => void {
  return (root) => {
    const node = findNode(root, id)?.node as Obj | undefined;
    if (node === undefined) {
      return;
    }
    if (value === undefined) {
      delete node["visible"];
    } else {
      node["visible"] = value;
    }
  };
}

/** The layout editors of the one selected widget (PC-22), editing its page through the dock's edit function. */
function SelectionLayout(props: {
  readonly dock: DockProps;
  readonly id: string;
  readonly node: Obj;
  readonly bp: Breakpoint;
  readonly canEdit: boolean;
  readonly layoutNames: readonly string[];
  readonly onBp: (bp: Breakpoint) => void;
}) {
  const { dock, id, bp } = props;
  const doc = dock.screenOf.get(id);
  const root = dock.screens.find((s) => s.id === doc)?.root;
  if (doc === undefined || root === undefined) {
    return null;
  }
  const step = `layout:${id}:${Date.now()}`;
  const structure = (recipe: (root: unknown) => void) => dock.edit(doc, recipe, { group: step });
  return (
    <LayoutPanel
      node={props.node}
      root={root}
      id={id}
      bp={bp}
      canEdit={props.canEdit}
      layoutNames={props.layoutNames}
      onBp={props.onBp}
      applyProps={(values) => {
        const group = `layout-props:${id}:${bp}:${Object.keys(values).join(",")}`;
        for (const [name, value] of Object.entries(values)) {
          dock.edit(doc, setPropRecipe(id, bp, name, value), { group });
        }
      }}
      structure={structure}
      onClearOverrides={(c) => structure(clearOverridesRecipe(id, c))}
      recipes={{
        flip: (box) => flipRecipe(id, box),
        sizing: (axis, sizing, size) => sizingRecipe(id, axis, sizing, uuidv7(), size),
        pin: (pin, value) => pinRecipe(id, pin, value, uuidv7()),
        flex: (wrapper, flex) => setPropsRecipe(wrapper, { flex: flex === 1 ? undefined : flex }),
      }}
    />
  );
}

/** The panels of one selected widget beside its properties (PC-22–PC-26), by the section each is (MR-3). */
type PanelId = "list" | "theme" | "form-field" | "conditions" | "motion" | "channel";

/** The order of the inspector's sections (MR-3): what the widget shows first, how it sits and looks, then the rest. */
const SECTION_ORDER: readonly (PropGroup | PanelId)[] = [
  "content",
  "list",
  "layout",
  "appearance",
  "theme",
  "input",
  "behaviour",
  "form-field",
  "conditions",
  "motion",
  "channel",
  "other",
];

/**
 * The panels of one selected widget (PC-22–PC-26), each a folding card of its own: its list, theme values, form field,
 * conditions and motion. A widget that is no list or no input has no such panel.
 */
function selectionPanels(p: DockProps, props: Single | undefined): Partial<Record<PanelId, ReactNode>> {
  if (props === undefined) {
    return {};
  }
  const { id: first, node, canEdit } = props;
  const screen = p.screenOf.get(first);
  const edit = (recipe: (root: unknown) => void, group: string) => {
    if (screen !== undefined) {
      p.edit(screen, recipe, { group });
    }
  };
  return {
    ...(LIST_TYPES.has(props.type)
      ? {
          list: (
            <ListPanel
              id={first}
              node={node}
              canEdit={canEdit}
              drawn={(expr) => p.drawnValue?.(first, expr)}
              newId={uuidv7}
              addState={(state, view) => edit(addStateRecipe(first, state, view), `list-state:${first}:${state}`)}
            />
          ),
        }
      : {}),
    conditions: (
      <ConditionPanel
        id={first}
        node={node}
        canEdit={canEdit}
        decide={(expr) => p.decide?.(first, expr)}
        setVisible={(value) => edit(setVisibleRecipe(first, value), `visible:${first}:${Date.now()}`)}
      />
    ),
    motion: (
      <MotionPanel
        id={first}
        node={node}
        canEdit={canEdit}
        heroCount={p.heroCount?.(first) ?? 0}
        set={(key, value) => edit(setAnimationRecipe(first, key, value), `motion:${first}:${key}:${Date.now()}`)}
      />
    ),
    channel: (
      <NodeChannelPanel
        node={node}
        canEdit={canEdit}
        edit={(change, field) =>
          edit((root) => {
            const found = findNode(root, first)?.node as Record<string, unknown> | undefined;
            if (found !== undefined) {
              change(found);
            }
          }, `channel:${first}:${field}:${Date.now()}`)
        }
      />
    ),
    theme: (
      <ThemeCard
        node={node}
        canEdit={canEdit}
        bind={(v, token) => edit(setStyleRecipe(first, v.path, { $token: token }), `token:${first}:${Date.now()}`)}
      />
    ),
    ...(INPUT_TYPES[props.type] !== undefined
      ? {
          "form-field": (
            <FormFieldPanel
              node={node}
              pageId={screen ?? ""}
              forms={formsOf(props.page)}
              canEdit={canEdit}
              bind={(form, field) => {
                if (screen !== undefined) {
                  p.editPage(screen, bindFieldRecipe(first, form, field), {
                    group: `bind-field:${first}:${Date.now()}`,
                  });
                }
              }}
            />
          ),
        }
      : {}),
  };
}

/** One property row of a section: its descriptor, the selection's shared value, whether it is set. */
interface PropRowData {
  readonly prop: PropDescriptor;
  readonly sv: ReturnType<typeof sharedValue>;
  readonly set: boolean;
}

const isGroup = (id: PropGroup | PanelId): id is PropGroup => (groupOrder as readonly string[]).includes(id);

/**
 * The inspector's sections in their order (MR-3), each a folding card: the first present opens, every other stays
 * closed until opened (and stays as the person leaves it); a search or "set only" opens them all. The Layout card holds
 * the widget's layout editors above its layout properties.
 */
function PropertySections(props: {
  readonly sections: readonly { readonly id: PropGroup; readonly rows: readonly PropRowData[] }[];
  readonly panels: Partial<Record<PanelId, ReactNode>>;
  readonly layout: ReactNode | undefined;
  readonly labels: Record<PropGroup, string>;
  readonly searching: boolean;
  readonly field: (row: PropRowData, openAtFirst: boolean) => ReactNode;
}) {
  const rowsOf = (id: PropGroup) => props.sections.find((s) => s.id === id)?.rows;
  const present = SECTION_ORDER.filter((id) =>
    isGroup(id)
      ? rowsOf(id) !== undefined || (id === "layout" && props.layout !== undefined)
      : props.panels[id] !== undefined,
  );
  return (
    <FoldList scope="inspector" first={present[0]} all={props.searching}>
      {present.map((id) => {
        if (!isGroup(id)) {
          return <Fragment key={id}>{props.panels[id]}</Fragment>;
        }
        const rows = rowsOf(id) ?? [];
        const set = rows.filter((r) => r.set).length;
        const firstWide = rows.find((r) => wideType(r.prop.type))?.prop.name;
        return (
          <FoldCard
            key={id}
            id={id}
            icon={groupIcons[id]}
            title={props.labels[id]}
            {...(rows.length === 0 ? {} : { note: set > 0 ? `${set}/${rows.length}` : rows.length })}
          >
            {id === "layout" && props.layout}
            {rows.length > 0 && (
              <div className="prop-grid">{rows.map((r) => props.field(r, r.prop.name === firstWide))}</div>
            )}
          </FoldCard>
        );
      })}
    </FoldList>
  );
}

/** Whether a property's name, as written or as shown, holds the filter's text. */
const names = (name: string, q: string): boolean =>
  name.toLowerCase().includes(q) || propLabel(name).toLowerCase().includes(q);

/** Whether a field of a value type, at any depth, is named by the filter: "label" finds `decoration.labelText`. */
function fieldMatches(type: string, q: string, seen: ReadonlySet<string> = new Set()): boolean {
  const bare = type.replace(/\?$/, "");
  const item = /^list<(.*)>$/.exec(bare)?.[1] ?? bare;
  if (seen.has(item)) {
    return false;
  }
  const within = new Set([...seen, item]);
  return fieldsOf(item).some((f) => names(f.name, q) || fieldMatches(f.type, q, within));
}

/**
 * The conditions and motion panels the filter leaves of a widget's own (STU-062): the ones with a field it names, as
 * shown or as the document writes it; with "set only", when the widget has a condition or an animation at all.
 */
function foundPanels(
  i18n: I18n,
  panels: Partial<Record<PanelId, ReactNode>>,
  node: Obj | undefined,
  q: string,
  setOnly: boolean,
): Partial<Record<PanelId, ReactNode>> {
  const m = motionMessages(i18n);
  const c = conditionMessages(i18n);
  const words = {
    conditions: ["visible", c.visibleWhen, c.title],
    motion: ["reduceMotion", m.title, m.enter, m.exit, m.animate, m.duration, m.delay, m.curveLabel, m.hero, m.reduce],
  };
  const set = { conditions: node?.["visible"] !== undefined, motion: node?.["animation"] !== undefined };
  return Object.fromEntries(
    (["conditions", "motion"] as const).flatMap((id) =>
      panels[id] !== undefined && (!setOnly || set[id]) && words[id].some((w) => names(w, q))
        ? [[id, panels[id]] as const]
        : [],
    ),
  );
}

/** The inspector's sections for a selection: each property in one, narrowed by the filter and "set only". */
export function inspectorSections(
  props: readonly PropDescriptor[],
  selected: readonly Obj[],
  bp: Breakpoint,
  q: string,
  setOnly: boolean,
): { readonly id: PropGroup; readonly rows: readonly PropRowData[] }[] {
  const rows = shownRows(props, selected, bp, q, setOnly);
  return propGroups(rows.map((r) => r.prop)).map((g) => ({
    id: g.id,
    rows: g.props.flatMap((pr) => rows.find((r) => r.prop === pr) ?? []),
  }));
}

/** The rows the filter and "set only" leave, with the selection's shared value of each. */
function shownRows(
  props: readonly PropDescriptor[],
  selected: readonly Obj[],
  bp: Breakpoint,
  q: string,
  setOnly: boolean,
): PropRowData[] {
  return props.flatMap((prop) => {
    const sv = sharedValue(selected, prop.name, bp);
    const set = !sv.mixed && sv.value !== undefined;
    const shown = (q === "" || names(prop.name, q) || fieldMatches(prop.type, q)) && (!setOnly || set || sv.mixed);
    return shown ? [{ prop, sv, set }] : [];
  });
}

/** The one selected widget the panels and layout editors are for (MR-3). */
interface Single {
  readonly id: string;
  readonly node: Obj;
  readonly type: string;
  readonly canEdit: boolean;
  readonly page: unknown;
}

const singleOf = (
  id: string,
  node: Obj | undefined,
  type: string | undefined,
  canEdit: boolean,
  page: unknown,
): Single | undefined => (node === undefined ? undefined : { id, node, type: type ?? "", canEdit, page });

/** The widget's layout editors, at the top of the Layout card (MR-3), when it lays out children or sits in a layout. */
function layoutEditors(
  p: DockProps,
  single: Single | undefined,
  bp: Breakpoint,
  layoutNames: readonly string[],
  onBp: (bp: Breakpoint) => void,
): ReactNode | undefined {
  const root = single === undefined ? undefined : p.screens.find((s) => s.id === p.screenOf.get(single.id))?.root;
  if (single === undefined || root === undefined || !layoutContextShows(root, single.id)) {
    return undefined;
  }
  return (
    <FoldInline>
      <SelectionLayout
        dock={p}
        id={single.id}
        node={single.node}
        bp={bp}
        canEdit={single.canEdit}
        layoutNames={layoutNames}
        onBp={onBp}
      />
    </FoldInline>
  );
}

function PropertiesTab(p: DockProps & { ids: readonly string[]; m: Messages }) {
  const { m, ids } = p;
  const { i18n } = useLingui();
  const { canEdit, lockedNote } = useSelectionEditable(p, ids);
  const [bp, setBp] = useState<Breakpoint>(p.sizeClass ?? "compact");
  // A frame of another size class shows that class's layer: the inspector follows it, and can still pick another.
  useEffect(() => setBp(p.sizeClass ?? "compact"), [p.sizeClass]);
  const burst = useRef(0);
  const scopes = useRef<PxlScopeCache>(new Map());
  const nodes = useLiveNodes(p);
  const selected = ids.flatMap((id) => {
    const n = nodes.get(id);
    return n === undefined ? [] : [n];
  });
  const types = ids.map((id) => p.index.type.get(id) ?? "");
  const props = sharedProps(types);
  const contents = useContents();
  const { tokens, curves, keys } = useMemo(
    () => projectSources(p.sourceDocuments ?? p.documents ?? []),
    [p.sourceDocuments, p.documents],
  );
  const first = ids[0] ?? "";
  const screen = p.screenOf.get(first);
  const file = screen === undefined ? undefined : p.pathOf.get(screen);
  const extraction = useExtraction(p, first, canEdit && ids.length === 1);
  const [filter, setFilter] = useState("");
  const [setOnly, setSetOnly] = useStoredFlag("plux.inspector.setOnly", false);

  const apply = (name: string, value: unknown) => {
    for (const id of ids) {
      const doc = p.screenOf.get(id);
      if (doc !== undefined) {
        const group = `prop:${ids.join(",")}:${bp}:${name}:${burst.current}`;
        p.edit(doc, setPropRecipe(id, bp, name, value), extraction.stepOr(group));
      }
    }
  };
  const session = useEditSession();
  /** A media widget plays a file its plugin lists (AST-005): the listing and the url are one undo step. */
  const pickFile = (name: string, key: string) => {
    const step = uuidv7();
    const manifest = findDocument(p.documents, "plugin.json")?.path;
    if (manifest !== undefined && canEdit) {
      session.edit(manifest, listAssetRecipe(key), { step });
    }
    for (const id of ids) {
      const doc = p.screenOf.get(id);
      if (doc !== undefined) {
        p.edit(doc, setPropRecipe(id, bp, name, assetUrl(key)), { step });
      }
    }
  };
  const filesFor = (name: string, value: unknown): ReactNode => {
    const kinds = playedKinds(types, name);
    return kinds.length === 0 ? undefined : (
      <MediaFilePicker
        name={name}
        value={value}
        kinds={kinds}
        documents={p.appDocuments ?? []}
        readOnly={!canEdit}
        onPick={(key) => pickFile(name, key)}
      />
    );
  };
  const makeCheck = (name: string): Check | undefined =>
    pageCheck(p.validatePage, file, file === undefined ? undefined : contents[file], first, bp, name);

  const labels: Record<Breakpoint, string> = { compact: m.compact, medium: m.medium, expanded: m.expanded };
  const groupLabels: Record<PropGroup, string> = {
    layout: m.groupLayout,
    appearance: m.groupAppearance,
    content: m.groupContent,
    input: m.groupInput,
    behaviour: m.groupBehaviour,
    other: m.groupOther,
  };
  const q = filter.trim().toLowerCase();
  const sections = inspectorSections(props, selected, bp, q, setOnly);
  const one =
    ids.length === 1
      ? singleOf(first, selected[0], types[0], canEdit, file === undefined ? undefined : contents[file])
      : undefined;
  // One widget, unfiltered: its own panels and layout editors join the sections (MR-3).
  const single = q === "" && !setOnly ? one : undefined;
  const panels =
    q === "" ? selectionPanels(p, single) : foundPanels(i18n, selectionPanels(p, one), one?.node, q, setOnly);
  return (
    <div className="prop-pane">
      <div className="prop-toolbar">
        <InputGroup className="prop-filter">
          <InputGroupAddon>
            <Icon name="magnifying-glass" />
          </InputGroupAddon>
          <InputGroupInput
            aria-label={m.filterProps}
            placeholder={m.filterProps}
            value={filter}
            onChange={(e) => setFilter(e.target.value)}
          />
        </InputGroup>
        <div className="prop-toolbar-row">
          <SizeClasses bp={bp} labels={labels} label={m.breakpoint} onChange={setBp} />
          <button type="button" className="prop-set-only" aria-pressed={setOnly} onClick={() => setSetOnly(!setOnly)}>
            <span className="prop-dot" aria-hidden="true" />
            {m.setOnly}
          </button>
        </div>
      </div>
      <LockedNote text={lockedNote} />
      {!canEdit && lockedNote === null && <p className="prop-note">{m.readOnly}</p>}
      {ids.length > 1 && <p className="prop-note">{m.multi(ids.length)}</p>}
      {single !== undefined && (
        <>
          <InstanceCard id={first} />
          <InstanceOverrides node={single.node} doc={screen} edit={p.edit} canEdit={canEdit} />
        </>
      )}
      {sections.length === 0 && Object.keys(panels).length === 0 && <p className="prop-note">{m.noPropMatch}</p>}
      <PropertySections
        sections={sections}
        panels={panels}
        layout={layoutEditors(
          p,
          single,
          bp,
          props.filter((pr) => propGroupOf(pr.name) === "layout").map((pr) => pr.name),
          setBp,
        )}
        labels={groupLabels}
        searching={q !== "" || setOnly}
        field={({ prop, sv, set }, openAtFirst) => (
          <PropertyField
            key={q !== "" && !names(prop.name, q) ? `${prop.name}:found` : prop.name}
            prop={prop}
            sv={sv}
            set={set}
            bp={bp}
            canEdit={canEdit}
            openAtFirst={openAtFirst || (q !== "" && !names(prop.name, q))}
            m={m}
            sources={{
              extract: extraction.extract,
              tokens,
              curves,
              keys,
              check: makeCheck(prop.name),
              drawn: p.drawnValue === undefined ? undefined : (expr: string) => p.drawnValue?.(first, expr),
              pxl: withKeys(
                pxlSource(
                  p.language,
                  file,
                  file === undefined ? undefined : contents[file],
                  first,
                  bp,
                  prop.name,
                  scopes.current,
                ),
                keys,
              ),
            }}
            onApply={(v) => apply(prop.name, v)}
            files={filesFor(prop.name, sv.mixed ? undefined : sv.value)}
            onEnd={() => {
              burst.current += 1;
            }}
            onExperiment={
              canEdit && ids.length === 1 && p.onPropExperiment !== undefined
                ? () => p.onPropExperiment?.(first, prop.name, prop.type)
                : undefined
            }
          />
        )}
      />
      {extraction.dialog}
    </div>
  );
}

/** The Localisation tab: the selection's texts, and the previewed locale's messages, samples and overrides (PC-32). */
function SelectionLocalisation(p: DockProps & { ids: readonly string[] }) {
  const { canEdit } = useSelectionEditable(p, p.ids);
  const nodes = useLiveNodes(p);
  const id = p.ids[0];
  const node = id === undefined ? undefined : nodes.get(id);
  const doc = id === undefined ? undefined : p.screenOf.get(id);
  return (
    <div className="flex flex-col gap-3">
      <LocalisationTab ids={p.ids} nodes={nodes} onOpen={p.onOpenLocalisation} />
      {id !== undefined && node !== undefined && doc !== undefined && p.ids.length === 1 && (
        <LocaleTools
          id={id}
          node={node}
          canEdit={canEdit}
          setOverride={(locale, prop, value) =>
            p.edit(doc, setOverrideRecipe(id, locale, prop, value), { group: `l10n:${id}:${locale}:${prop}` })
          }
        />
      )}
    </div>
  );
}

function AccessibilityTab(p: DockProps & { ids: readonly string[]; m: Messages }) {
  const { m, ids } = p;
  const { canEdit, lockedNote } = useSelectionEditable(p, ids);
  const burst = useRef(0);
  const nodes = useLiveNodes(p);
  const id = ids[0];
  const node = id === undefined ? undefined : nodes.get(id);
  const type = id === undefined ? undefined : p.index.type.get(id);
  const descriptor = type === undefined ? undefined : widget(type);
  const extraction = useExtraction(p, id ?? "", canEdit);
  const { keys } = useMemo(
    () => projectSources(p.sourceDocuments ?? p.documents ?? []),
    [p.sourceDocuments, p.documents],
  );
  const semantics = node?.semantics;
  const sem = isObj(semantics) ? semantics : {};
  const doc = id === undefined ? undefined : p.screenOf.get(id);
  const file = doc === undefined ? undefined : p.pathOf.get(doc);
  const pointer = useEditor((st) => {
    const s = file === undefined ? undefined : st.docs[file];
    return s === undefined || id === undefined ? null : pointerOf(s.content, id);
  });
  if (id === undefined || ids.length !== 1 || doc === undefined || descriptor === undefined) {
    return <p className="text-body text-muted-foreground">{m.nothing}</p>;
  }
  const set = (field: string, value: unknown) =>
    p.edit(doc, setSemanticsRecipe(id, field, value), extraction.stepOr(`sem:${id}:${field}:${burst.current}`));
  const found = file === undefined ? [] : problemsAt(p.problems, file, pointer).filter(isAccessibility);
  const flags: [string, string][] = [
    ["header", m.semHeader],
    ["button", m.semButton],
    ["liveRegion", m.semLive],
    ["group", m.semGroup],
    ["decorative", m.semDecorative],
    ["excludeSemantics", m.semExclude],
  ];
  return (
    <div className="prop-pane">
      <LockedNote text={lockedNote} />
      {!canEdit && lockedNote === null && <p className="prop-note">{m.readOnly}</p>}
      <div className="a11y-role">
        <span className="a11y-role-name">{descriptor.accessibility.role}</span>
        <span className="text-xs text-muted-foreground">
          {m.role} · {descriptor.accessibility.interactive ? m.interactive : m.notInteractive}
        </span>
      </div>
      {descriptor.accessibility.minTarget === true && <p className="prop-note">{m.minTarget}</p>}
      <div className="prop-grid">
        {(["label", "hint"] as const).map((f) => {
          const name = f === "label" ? m.semLabel : m.semHint;
          const sources: Sources = { tokens: [], keys, check: undefined, extract: extraction.extract };
          return (
            <PropRow
              key={f}
              name={f}
              label={name}
              set={sem[f] !== undefined}
              resetLabel=""
              extra={<ExtractButton sources={sources} value={sem[f]} write={(reference) => set(f, reference)} />}
            >
              <TextEditor
                type="string?"
                name={name}
                value={sem[f]}
                mixed={false}
                unit=""
                readOnly={!canEdit}
                sources={sources}
                m={m}
                onChange={(v) => set(f, v)}
                onEnd={() => {
                  burst.current += 1;
                }}
              />
            </PropRow>
          );
        })}
        {flags.map(([f, label]) => (
          <PropRow key={f} name={f} label={label} set={sem[f] === true} resetLabel="">
            <span className="prop-switch">
              <Switch
                size="sm"
                aria-label={label}
                checked={sem[f] === true}
                disabled={!canEdit}
                onCheckedChange={(on) => {
                  set(f, on ? true : undefined);
                  burst.current += 1;
                }}
              />
            </span>
          </PropRow>
        ))}
        <SemanticsNumbers sem={sem} m={m} canEdit={canEdit} set={set} />
      </div>
      {extraction.dialog}
      <h3 className="pane-head">{m.a11yProblems}</h3>
      {found.length === 0 ? (
        <p className="prop-note">{m.a11yNone}</p>
      ) : (
        <ul className="flex flex-col gap-1.5">
          {found.map((x) => (
            <li key={`${x.code}${x.path}`} className="a11y-problem">
              <TypeTag>{x.code}</TypeTag>
              <span>{x.message}</span>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

/** A node's focus order and, for a heading, its level (PC-31, A11Y-006). */
function SemanticsNumbers(p: {
  readonly sem: Obj;
  readonly m: Messages;
  readonly canEdit: boolean;
  readonly set: (field: string, value: unknown) => void;
}) {
  const { sem, m } = p;
  const order = typeof sem["focusOrder"] === "number" ? sem["focusOrder"] : undefined;
  const level = typeof sem["headingLevel"] === "number" ? String(sem["headingLevel"]) : "";
  return (
    <>
      <PropRow name="focusOrder" label={m.semFocusOrder} set={order !== undefined} resetLabel="">
        <Input
          type="number"
          min={0}
          aria-label={m.semFocusOrder}
          placeholder={m.semFocusAuto}
          value={order ?? ""}
          readOnly={!p.canEdit}
          onChange={(e) => p.set("focusOrder", e.target.value === "" ? undefined : Math.max(0, Number(e.target.value)))}
        />
      </PropRow>
      {sem["header"] === true && (
        <PropRow name="headingLevel" label={m.semHeadingLevel} set={level !== ""} resetLabel="">
          <Select
            label={m.semHeadingLevel}
            value={level}
            disabled={!p.canEdit}
            options={["1", "2", "3", "4", "5", "6"].map((v) => ({ value: v, label: `H${v}` }))}
            onValueChange={(v) => p.set("headingLevel", Number(v))}
          />
        </PropRow>
      )}
    </>
  );
}

/** The Actions tab (F6) for the selected widget: its events, the app's screens, and the edit pipeline. */
function ActionsPanel(p: DockProps & { ids: readonly string[] }) {
  const canEdit = useCanEdit();
  const m = linkMessages(useLingui().i18n);
  const nodes = useLiveNodes(p);
  const id = p.ids.length === 1 ? p.ids[0] : undefined;
  const node = id === undefined ? undefined : nodes.get(id);
  const routes = useMemo(() => {
    // The canvas's screens carry the titles as they show: a translated one reads as its text, not as the page's first.
    const titles = new Map(p.screens.map((s) => [s.id, s.title]));
    const own = readPlugin(p.documents ?? []).screens.map((s) => ({ ...s, title: titles.get(s.id) ?? s.title }));
    return routeOptions(own, readPlugin(p.appDocuments ?? []).screens);
  }, [p.documents, p.appDocuments, p.screens]);
  const doc = id === undefined ? undefined : p.screenOf.get(id);
  const contents = useContents();
  const instances = useContext(InstancePreviewContext);
  const file = doc === undefined ? undefined : p.pathOf.get(doc);
  const pageJson = file === undefined ? undefined : contents[file];
  const states = useMemo(() => {
    const plugin = p.documents?.find((d) => d.kind === "plugin");
    const app = (p.sourceDocuments ?? p.appDocuments)?.find((d) => d.kind === "app");
    return stateTypes({
      app: app === undefined ? undefined : documentJson(app),
      plugin: plugin === undefined ? undefined : (contents[plugin.path] ?? documentJson(plugin)),
      page: pageJson,
    });
  }, [p.documents, p.sourceDocuments, p.appDocuments, contents, pageJson]);
  if (id === undefined || node === undefined || doc === undefined) {
    return <p className="text-body text-muted-foreground">{m.nothing}</p>;
  }
  return (
    <ActionsTab
      key={id}
      nodeId={id}
      node={node}
      routes={routes}
      canEdit={canEdit}
      apply={(recipe) => p.edit(doc, recipe)}
      forms={formsOf(pageJson).map((f) => f.name)}
      states={states}
      instanceEvents={instances?.eventsOf(node) ?? []}
    />
  );
}

function DocsTab({ ids, index, m }: { ids: readonly string[]; index: NodeIndex; m: Messages }) {
  const type = ids[0] === undefined ? undefined : index.type.get(ids[0]);
  const d = type === undefined ? undefined : widget(type);
  if (d === undefined) {
    return <p className="text-body text-muted-foreground">{m.nothing}</p>;
  }
  const section = (
    title: string,
    rows: readonly { name: string; type?: string; description?: string; required?: boolean; deprecated?: unknown }[],
  ) =>
    rows.length === 0 ? null : (
      <section className="flex flex-col gap-1">
        <h3 className="pane-head">{title}</h3>
        <ul className="doc-list">
          {rows.map((r) => (
            <li key={r.name} className="doc-item">
              <div className="doc-line">
                <code className="doc-name">{r.name}</code>
                {"type" in r && typeof r.type === "string" && <span className="doc-type">{r.type}</span>}
                {r.required === true && <span className="doc-flag">{m.docsRequired}</span>}
                {r.deprecated !== undefined && <span className="doc-flag">{m.docsDeprecated}</span>}
              </div>
              {r.description !== undefined && <p className="doc-what">{r.description}</p>}
            </li>
          ))}
        </ul>
      </section>
    );
  return (
    <div className="flex flex-col gap-3">
      <div className="doc-intro">
        <h2 className="doc-title">{d.type}</h2>
        <p className="text-sm">{d.description}</p>
      </div>
      {section(m.docsProps, d.props)}
      {section(m.docsEvents, d.events)}
      {section(m.docsSlots, d.slots)}
    </div>
  );
}

/** The right dock of the plugin canvas (S2.6): Properties, Accessibility and Docs of the selection. */
/**
 * The inspector while nothing is selected: the plugin at a glance — how many screens, widgets, state entries and data
 * sources it has and what validation found — over its screens with the entry marked, and how to start editing.
 */
function PluginOverview(props: DockProps & { readonly m: ReturnType<typeof panelMessages> }) {
  const { m } = props;
  const model = useMemo(() => readPlugin(props.documents ?? []), [props.documents]);
  const plugin = useMemo(() => {
    const doc = (props.documents ?? []).find((d) => d.kind === "plugin");
    try {
      return doc === undefined
        ? undefined
        : (JSON.parse(new TextDecoder().decode(doc.content)) as Record<string, unknown>);
    } catch {
      return undefined;
    }
  }, [props.documents]);
  const count = (v: unknown) => (Array.isArray(v) ? v.length : 0);
  const errors = props.problems.filter((x) => x.severity === "error").length;
  const warnings = props.problems.filter((x) => x.severity === "warning").length;
  const figures: readonly {
    key: Parameters<typeof m.overviewFigure>[0];
    value: number;
    icon: IconName;
    tone?: string;
  }[] = [
    { key: "screens", value: props.screens.length, icon: "device-mobile" },
    // The widgets inside the screens, as the left dock counts them: a screen's root is the screen, not a widget.
    { key: "widgets", value: widgetCount(props.index, props.screens.length), icon: "cube" },
    { key: "state", value: count(plugin?.["state"]), icon: "variable" },
    { key: "data", value: count(plugin?.["dataSources"]), icon: "database" },
    { key: "errors", value: errors, icon: "x-circle", ...(errors > 0 ? { tone: "error" } : {}) },
    { key: "warnings", value: warnings, icon: "warning", ...(warnings > 0 ? { tone: "warning" } : {}) },
  ];
  return (
    <section aria-label={m.overview} className="flex flex-col gap-4">
      <p className="inspector-empty">{m.nothing}</p>
      <dl className="overview-figures">
        {figures.map((f) => (
          <div key={f.key} className="overview-figure" data-tone={f.tone}>
            <dt>
              <Icon name={f.icon} size="pill" />
              {m.overviewFigure(f.key)}
            </dt>
            <dd>{f.value}</dd>
          </div>
        ))}
      </dl>
      {props.screens.length > 0 && (
        <div className="flex flex-col gap-1.5">
          <h3 className="inspector-label">{m.overviewScreens}</h3>
          <ul className="flex flex-col gap-1">
            {props.screens.map((x) => (
              <li key={x.id} className="overview-screen">
                <Icon name="device-mobile" size="pill" />
                <span className="min-w-0 flex-1 truncate">{x.title}</span>
                {x.id === model.entryPage && <span className="overview-entry">{m.entry}</span>}
              </li>
            ))}
          </ul>
        </div>
      )}
      <PluginChannels documents={props.documents ?? []} appDocuments={props.appDocuments ?? []} />
    </section>
  );
}

/** How many nodes the screen of the selection holds; with nothing selected, the largest screen's count. */
function usePageNodeCount(
  nodes: ReadonlyMap<string, unknown>,
  ids: readonly string[],
  screenOf: ReadonlyMap<string, string>,
): number {
  return useMemo(() => {
    const perScreen = new Map<string | undefined, number>();
    for (const id of nodes.keys()) {
      const screen = screenOf.get(id);
      perScreen.set(screen, (perScreen.get(screen) ?? 0) + 1);
    }
    const own = ids[0] === undefined ? undefined : perScreen.get(screenOf.get(ids[0]));
    return own ?? Math.max(0, ...perScreen.values());
  }, [nodes, ids, screenOf]);
}

/** The inspector folded to a strip: the button that opens it, the selection's mark and how many are selected. */
/** The full-screen editors the inspector opens, with their labels and marks; a missing opener disables one. */
function editorTools(props: DockProps, i18n: I18n) {
  const jsonLabel = jsonEditorMessages(i18n).open;
  const dm = designerMessages(i18n);
  const designerLabels = { data: dm.dataOpen, db: dm.dbOpen, theme: dm.themeOpen };
  const openOverlay = (id: "data" | "db" | "theme") =>
    props.onOpenOverlay === undefined ? undefined : () => props.onOpenOverlay?.(id);
  const graphLabel = actionGraphMessages(i18n).open;
  const tools: readonly {
    id: Parameters<ReturnType<typeof panelMessages>["editorShort"]>[0];
    label: string;
    icon: IconName;
    open: (() => void) | undefined;
  }[] = [
    { id: "json", label: jsonLabel, icon: "braces", open: props.onOpenJson },
    { id: "l10n", label: localisationMessages(i18n).open, icon: "translate", open: props.onOpenLocalisation },
    { id: "state", label: stateMessages(i18n).open, icon: "variable", open: props.onOpenState },
    { id: "data", label: designerLabels.data, icon: "database", open: openOverlay("data") },
    { id: "db", label: designerLabels.db, icon: "table", open: openOverlay("db") },
    { id: "theme", label: designerLabels.theme, icon: "palette", open: openOverlay("theme") },
    { id: "graph", label: graphLabel, icon: "flow-arrow", open: props.onOpenGraph },
    { id: "rust", label: rustEditorMessages(i18n).open, icon: "lightning", open: props.onOpenRust },
  ];
  return tools;
}

type Tool = ReturnType<typeof editorTools>[number];

/** The full-screen editors, grouped: data (JSON, state, data sources, database), logic, content and look. */
const editorGroups: readonly { readonly id: "data" | "logic" | "content"; readonly tools: readonly Tool["id"][] }[] = [
  { id: "content", tools: ["json", "l10n", "theme"] },
  { id: "data", tools: ["state", "data", "db"] },
  { id: "logic", tools: ["graph", "rust"] },
];

/**
 * The Editors pane: every full-screen editor as a row with its mark, name and what it edits, in three groups; the
 * plugin's named flows follow the logic editors, and its declared types the data editors.
 */
function EditorsPane({
  tools,
  flows,
  types,
  m,
}: {
  readonly tools: readonly Tool[];
  readonly flows: React.ReactNode;
  readonly types: React.ReactNode;
  readonly m: Messages;
}) {
  const heads = { data: m.editorGroupData, logic: m.editorGroupLogic, content: m.editorGroupContent };
  return (
    <div className="editors-pane">
      <p className="prop-note">{m.editorsIntro}</p>
      {editorGroups.map((g) => {
        const items = g.tools.flatMap((id) => tools.find((t) => t.id === id && t.open !== undefined) ?? []);
        return items.length === 0 ? null : (
          <section key={g.id} aria-label={heads[g.id]} className="editors-group">
            <h3 className="editors-head">{heads[g.id]}</h3>
            {items.map((t) => (
              <button key={t.id} type="button" className="editor-launch" aria-label={t.label} onClick={t.open}>
                <span className="editor-launch-mark" aria-hidden="true">
                  <Icon name={t.icon} />
                </span>
                <span className="editor-launch-text">
                  <span className="editor-launch-name">{m.editorShort(t.id)}</span>
                  <span className="editor-launch-what">{t.label}</span>
                </span>
                <Icon name="arrow-up-right" size="pill" className="editor-launch-go" />
              </button>
            ))}
            {g.id === "logic" && flows}
            {g.id === "data" && types}
          </section>
        );
      })}
    </div>
  );
}

/** The inspector's header: what is selected (its mark, type or count, id) and the screen it is on. */
function InspectorHead(props: {
  readonly ids: readonly string[];
  readonly index: NodeIndex;
  readonly type: string | undefined;
  readonly screenTitle: string | undefined;
  readonly m: Messages;
}) {
  const { ids, m } = props;
  const first = ids[0];
  // A component instance is named after its component (PC-37).
  const instance = useContext(InstancePreviewContext)?.markOf(first ?? "")?.name;
  const title =
    first === undefined ? m.overview : ids.length > 1 ? m.multiTitle(ids.length) : (props.type ?? instance ?? first);
  const sub =
    first === undefined
      ? undefined
      : ids.length === 1
        ? first
        : [...new Set(ids.map((i) => props.index.type.get(i) ?? i))].join(", ");
  return (
    <div className="inspector-id">
      <div className="flex min-w-0 flex-1 flex-col">
        <span className="dock-head-kicker">{first === undefined ? m.dock : (props.screenTitle ?? m.dock)}</span>
        <strong className="dock-head-title">{title}</strong>
        {sub !== undefined && (
          <span className={ids.length === 1 ? "inspector-sub truncate font-mono" : "inspector-sub truncate"}>
            {sub}
          </span>
        )}
      </div>
      {ids.length > 1 && <span className="inspector-count">{ids.length}</span>}
    </div>
  );
}

/** With nothing selected, the Page pane shows the first screen's page. */
function firstRoot(screens: DockProps["screens"]): readonly string[] {
  const root = screens[0]?.root;
  return isObj(root) && typeof root["id"] === "string" ? [root["id"]] : [];
}

/**
 * The inspector (STU-062): a dock along the canvas's end whose rail lists its panes — Properties first and open, then
 * Editors (the full-screen editors, STU-063), AI (the assistant), Actions, JSON, Code, Localisation, Accessibility, Performance and Docs —
 * beside a header naming the selection, as the left dock does on its side. The open pane takes the dock's whole height.
 */
export const RightDock = memo(function RightDock(props: DockProps) {
  const { i18n } = useLingui();
  const m = panelMessages(i18n);
  const ids = useEditor((st) => st.selection.ids);
  const tm = tabMessages(i18n);
  const nodes = useLiveNodes(props);
  const pageNodes = usePageNodeCount(nodes, ids, props.screenOf);
  const body = (panel: (ids: readonly string[]) => React.ReactNode) =>
    ids.length === 0 ? <PluginOverview {...props} m={m} /> : panel(ids);
  const tools = editorTools(props, i18n);
  const panes: readonly Pane[] = [
    {
      value: "properties",
      label: m.tabProperties,
      icon: "sliders",
      panel: body((i) => <PropertiesTab {...props} ids={i} m={m} />),
    },
    {
      value: "page",
      label: pageSettingsMessages(i18n).tab,
      icon: "file",
      panel: (
        <PageSettingsTab
          ids={ids.length > 0 ? ids : firstRoot(props.screens)}
          screenOf={props.screenOf}
          pathOf={props.pathOf}
          documents={props.documents}
          appDocuments={props.appDocuments}
          onOpenState={props.onOpenState}
          onOpenData={props.onOpenOverlay === undefined ? undefined : () => props.onOpenOverlay?.("data")}
          onOpenGraph={props.onOpenGraph}
          onOpenFlow={props.onOpenFlow}
        />
      ),
    },
    {
      value: "editors",
      label: m.editorsTab,
      icon: "stack",
      meta: String(tools.filter((t) => t.open !== undefined).length),
      panel: <EditorsPane tools={tools} flows={props.flows} types={props.types} m={m} />,
    },
    ...(props.assistant === undefined
      ? []
      : [{ value: "assistant", label: aiMessages(i18n).tab, icon: "sparkle" as const, panel: props.assistant }]),
    {
      value: "actions",
      label: linkMessages(i18n).tab,
      icon: "hand-pointing",
      panel: <ActionsPanel {...props} ids={ids} />,
    },
    {
      value: "json",
      label: tm.tabJson,
      icon: "braces",
      // With nothing selected the tab still opens the JSON editor of the screen, rather than the overview (#73).
      panel: <JsonTab ids={ids} nodes={nodes} onOpen={props.onOpenJson} />,
    },
    {
      value: "code",
      label: tm.tabCode,
      icon: "code",
      panel: (
        <CodeTab
          ids={ids}
          nodes={nodes}
          documents={props.documents}
          onOpenFunction={props.onOpenFunction}
          tests={props.tests}
        />
      ),
    },
    {
      value: "localisation",
      label: tm.tabLocalisation,
      icon: "translate",
      panel: body((i) => <SelectionLocalisation {...props} ids={i} />),
    },
    {
      value: "accessibility",
      label: m.tabAccessibility,
      icon: "accessibility",
      panel: body((i) => <AccessibilityTab {...props} ids={i} m={m} />),
    },
    {
      value: "performance",
      label: tm.tabPerformance,
      icon: "gauge",
      panel: (
        <PerformanceTab
          ids={ids}
          nodes={nodes}
          pageNodes={pageNodes}
          screens={props.screens.flatMap((s) => {
            const cost = props.screenCosts?.get(s.id);
            return cost === undefined ? [] : [{ id: s.id, title: s.title ?? s.id, cost }];
          })}
        />
      ),
    },
    {
      value: "docs",
      label: m.tabDocs,
      icon: "book",
      panel: body((i) => <DocsTab ids={i} index={props.index} m={m} />),
    },
  ];
  const [folded, setFolded] = useStoredFlag("plux.dock.end.folded", false);
  const [tab, setTab] = useState("properties");
  const request = props.tabRequest;
  // Each request (a quick action such as "Page settings") switches the tab once; choosing another tab afterwards wins.
  const applied = useRef(0);
  useEffect(() => {
    if (request !== undefined && request.n !== applied.current) {
      applied.current = request.n;
      setTab(request.tab);
      setFolded(false);
    }
  }, [request, setFolded]);
  const first = ids[0];
  const type = first === undefined ? undefined : props.index.type.get(first);
  const descriptor = type === undefined ? undefined : widget(type);
  const screenTitle = (() => {
    const screen = first === undefined ? undefined : props.screenOf.get(first);
    return props.screens.find((x) => x.id === screen)?.title;
  })();
  const glyph: IconName =
    first === undefined ? "sliders" : descriptor === undefined ? "cube" : typeIcon(descriptor.type);
  return (
    <aside
      aria-label={m.dock}
      className="plugin-dock plugin-dock-end plugin-inspector canvas-panel canvas-side glass"
      data-folded={folded ? "" : undefined}
    >
      <TooltipProvider delay={tooltipDelayMs}>
        <DockTabs
          side="end"
          panes={panes}
          defaultValue="properties"
          value={tab}
          onValueChange={setTab}
          mark={glyph}
          folded={folded}
          onFold={setFolded}
          foldLabel={m.foldInspector}
          unfoldLabel={m.openInspector}
          head={<InspectorHead ids={ids} index={props.index} type={type} screenTitle={screenTitle} m={m} />}
        />
      </TooltipProvider>
    </aside>
  );
});
