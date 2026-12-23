// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Sample values and sample screens for the look test (STU-005): what a
// property of a schema type can be set to, and a screen that shows a widget
// well enough for its properties to be seen.

import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import type { WidgetNode } from "../screen.ts";

export interface Field {
  readonly name: string;
  readonly type: string;
  readonly required?: boolean;
}

export interface Descriptor {
  readonly name: string;
  readonly props: readonly Field[];
  readonly events: readonly { readonly name: string }[];
  readonly slots: readonly { readonly name: string; readonly list?: boolean }[];
  /** The rule for its children; absent on a widget that takes none. */
  readonly children?: unknown;
}

type Props = Readonly<Record<string, unknown>>;

/** A further state: its props, slots left empty, events without actions, drawers around it. */
type Extra = Props & {
  readonly without?: readonly string[];
  readonly idle?: boolean;
  readonly drawers?: boolean;
} & Fit;

/** How a state is sized and filled: in a 600 high box, or with one or many of its list slot's children. */
interface Fit {
  readonly sized?: boolean;
  readonly single?: boolean;
  readonly wide?: boolean;
  /** Laid out on a device whose status bar, home indicator and side cutouts cover its edges. */
  readonly covered?: boolean;
}

const root = join(import.meta.dir, "../../../../../../schema/widgets");
const read = (path: string): unknown => JSON.parse(readFileSync(path, "utf8"));
const named = (folder: string): { name: string; json: unknown }[] =>
  readdirSync(join(root, folder))
    .filter((file) => file.endsWith(".json"))
    .sort()
    .map((file) => ({ name: file.slice(0, -".json".length), json: read(join(root, folder, file)) }));

/** Every widget descriptor of schema/widgets. */
export const descriptors: readonly Descriptor[] = ["layer1", "layer2"].flatMap((layer) =>
  named(layer).map(({ name, json }) => {
    const d = json as Partial<Descriptor>;
    return { name, props: d.props ?? [], events: d.events ?? [], slots: d.slots ?? [], children: d.children };
  }),
);

const enums = new Map(
  named("enums").map(({ name, json }) => [name, (json as { values: { name: string }[] }).values.map((v) => v.name)]),
);
const structs = new Map(named("types").map(({ name, json }) => [name, (json as { fields: Field[] }).fields]));

/** Shorthand fields that overlap others of their struct: a sample sets one way of saying it. */
const overlapping: Readonly<Record<string, readonly string[]>> = {
  EdgeInsets: ["horizontal", "vertical", "left", "top", "right", "bottom", "start", "end"],
  Radius: ["x", "y"],
  BorderRadius: [
    "topLeft",
    "topRight",
    "bottomLeft",
    "bottomRight",
    "topStart",
    "topEnd",
    "bottomStart",
    "bottomEnd",
    "horizontal",
    "vertical",
  ],
  Border: ["top", "right", "bottom", "left"],
  TextSpan: ["children"],
};

/** Three samples of each scalar type; a type with fewer distinct samples repeats one. */
const scalars: Readonly<Record<string, readonly [unknown, unknown, unknown]>> = {
  color: ["#336699FF", "#993366FF", "#336699FF"],
  double: [37, 11, 0.3],
  int: [3, 0, 1],
  duration: [3, 0, 1],
  bool: [true, false, true],
  string: ["Changed text here", "Other", "Changed text here"],
  money: [
    { amount: "12.50", currency: "EUR" },
    { amount: "99.10", currency: "EUR" },
    { amount: "12.50", currency: "EUR" },
  ],
  date: ["2026-12-24", "2027-02-03", "2026-12-24"],
  dateTime: ["2026-12-24T10:00:00Z", "2027-02-03T11:30:00Z", "2026-12-24T10:00:00Z"],
  asset: ["a.png", "b.png", "a.png"],
  FontWeight: ["w900", "w200", "w900"],
  IconData: [
    { set: "material", name: "star" },
    { set: "material", name: "home" },
    { set: "material", name: "star" },
  ],
  Alignment: [
    { x: 1, y: 1 },
    { x: -1, y: -0.4 },
    { x: 1, y: 1 },
  ],
};

function sample(type: string, variant: 0 | 1 | 2, depth = 0): unknown {
  const t = type.replace(/\?$/, "");
  const element = /^list<(.*)>$/.exec(t)?.[1];
  if (element !== undefined) {
    const at = (v: 0 | 1) => sample(element, v, depth + 1);
    return variant === 0 ? [at(0), at(1)] : [at(1), at(0), at(1)];
  }
  if (t.startsWith("map<")) {
    return { a: variant + 1 };
  }
  const values = enums.get(t);
  if (values !== undefined) {
    return values[variant % values.length];
  }
  const scalar = scalars[t];
  if (scalar !== undefined) {
    return scalar[variant];
  }
  const fields = structs.get(t);
  if (fields === undefined || depth > 5) {
    return variant === 0 ? "x" : 1;
  }
  const skipped = overlapping[t] ?? [];
  return Object.fromEntries(
    fields
      .filter((f) => !skipped.includes(f.name))
      .map((f) => [f.name, sample(f.type, f.type === "BorderStyle" ? 1 : variant, depth + 1)]),
  );
}

/** What a property of `type` is set to, one after the other: every value of an enum, three samples of anything else. */
export function samplesOf(type: string): readonly unknown[] {
  return enums.get(type.replace(/\?$/, "")) ?? [sample(type, 0), sample(type, 1), sample(type, 2)];
}

/** A state a widget is seen in: its other properties, whether its events have actions, and what fills its slots. */
export interface Base extends Fit {
  readonly props: Props;
  readonly acts: boolean;
  readonly icons: boolean;
  /** Slots left empty, where filling them hides properties. */
  readonly without?: readonly string[];
  /** The widget sits in a Scaffold with both drawers, so an app bar shows the buttons it implies. */
  readonly drawers?: boolean;
  /** The platform the state is previewed on; Material when absent. */
  readonly platform?: "cupertino";
}

/** A chip's further states: raised with a shadow to tint and cast, and selected without an avatar. */
const chipStates: readonly (Props & { readonly without?: readonly string[]; readonly idle?: boolean })[] = [
  { selected: false, elevation: 4, shadowColor: "#000000FF" },
  { selected: false, idle: true },
  { selected: true, elevation: 4, shadowColor: "#000000FF", selectedShadowColor: "#000000FF" },
  { selected: true, without: ["avatar"] },
];

/** Further states a widget needs to show some of its properties: a value inside its range, a selected radio. */
const extraStates: Readonly<Record<string, readonly Extra[]>> = {
  AppBar: [{ elevation: 4, shadowColor: "#000000FF" }, { toolbarHeight: 10 }, { drawers: true, without: ["leading"] }],
  SafeArea: [{ covered: true }],
  TextField: [
    { value: "Typed", text: "Typed" },
    { value: "Typed", text: "Typed", obscureText: true },
    { value: "Typed", maxLines: 60 },
  ],
  TextFormField: [{ initialValue: "Typed" }, { initialValue: "Typed", obscureText: true }, { maxLines: 60 }],
  CupertinoTextField: [{ text: "Typed" }],
  BottomAppBar: [{ shadowColor: "#000000FF" }],
  Drawer: [{ shadowColor: "#000000FF" }],
  NavigationBar: [{ shadowColor: "#000000FF" }],
  NavigationDrawer: [{ shadowColor: "#000000FF" }],
  NavigationRail: [
    { elevation: 4, shadowColor: "#000000FF" },
    { shadowColor: "#000000FF" },
    { extended: true },
    { sized: true },
  ],
  MaterialBanner: [{ elevation: 4 }, { single: true }, { wide: true }],
  SliverAppBar: [
    { forceElevated: true, shadowColor: "#000000FF" },
    { toolbarHeight: 10 },
    { drawers: true, without: ["leading"] },
    // A bar is never lower than its toolbar and its bottom: a small expanded height shows with a low toolbar alone.
    { toolbarHeight: 10, without: ["bottom"] },
  ],
  CupertinoSlider: [{ value: 5 }],
  CupertinoButton: [
    { color: "#FF007AFF", enabled: false },
    { sizeStyle: "small" },
    { minimumSize: { width: 200, height: 100 } },
  ],
  MenuAnchor: [{ without: ["child"] }],
  PopupMenuButton: [{ without: ["child"] }],
  SegmentedButton: [
    { selected: [] },
    {
      segments: [
        { value: "Changed text here", label: "A" },
        { value: "Other", label: "B" },
      ],
      without: ["selected"],
    },
  ],
  CupertinoSwitch: [{ value: false }, { trackOutlineColor: "#000000FF" }],
  FloatingActionButton: [{ without: ["label"] }, { mini: true, without: ["label"] }],
  IconButton: [{ constraints: { minWidth: 80, minHeight: 80 } }, { isSelected: true }, { enabled: false }],
  Radio: [{ value: "a", groupValue: "a" }],
  RangeSlider: [{ values: { start: 2, end: 5 } }],
  Slider: [{ value: 5 }, { value: 0.2 }],
  Switch: [{ value: false }],
  ActionChip: chipStates,
  Chip: chipStates,
  Badge: [{ without: ["label"] }, { without: ["child"] }],
  Card: [{ shape: { side: { color: "#000000FF", width: 2 } } }],
  ChoiceChip: chipStates,
  FilterChip: chipStates,
  InputChip: chipStates,
  SwitchListTile: [{ value: false }],
  // Laid out in a box larger than its content, and across it in runs: only then has a placement something to place.
  Column: [{ sized: true }, { sized: true, crossAxisAlignment: "start" }],
  Row: [{ crossAxisAlignment: "start" }, { crossAxisAlignment: "baseline", textBaseline: "alphabetic" }],
  Flex: [
    { sized: true, crossAxisAlignment: "start" },
    { sized: true, direction: "vertical", crossAxisAlignment: "start" },
    { crossAxisAlignment: "baseline", textBaseline: "alphabetic" },
  ],
  Wrap: [{ wide: true }, { wide: true, sized: true }],
  FittedBox: [{ sized: true }],
  FractionallySizedBox: [{ sized: true, widthFactor: 0.5, heightFactor: 0.5 }],
};

/** The state an adaptive control is tried in on iOS, where a selected radio has to be asked for. */
const iosStates: Readonly<Record<string, Props>> = { Radio: { value: "a", groupValue: "a" } };

const content = /label|title|text|value|data|name|icon|status|message/i;
const on = /^(value|selected|checked|filled|initiallyExpanded|expanded)$/;

/**
 * Further states one widget is seen in, with every action: a tile that is not selected (its icons take its own colour),
 * a radio tile whose narrow `secondary` leads, and an expansion tile without its own `leading` and `trailing` (so its
 * arrow shows), one of them open in a shape that clips.
 */
const extraBases: Readonly<Record<string, readonly { props: Props; without?: readonly string[] }[]>> = {
  ListTile: [{ props: {} }],
  RadioListTile: [{ props: { controlAffinity: "trailing" } }],
  ExpansionTile: [
    { props: {} },
    { props: { initiallyExpanded: true, shape: { kind: "stadium" } }, without: ["leading", "trailing"] },
  ],
};

/** The states a property is tried in: bare, filled and switched on, and filled without any action. */
export function basesOf(d: Descriptor): readonly Base[] {
  const pick = (test: (p: Field) => boolean): Props =>
    Object.fromEntries(d.props.filter(test).map((p) => [p.name, samplesOf(p.type)[0]]));
  const required = pick((p) => p.required === true);
  const filled = pick(
    (p) => /^list</.test(p.type) || (/^(string|money|IconData|double)\??$/.test(p.type) && content.test(p.name)),
  );
  const switched = pick((p) => p.type === "bool" && on.test(p.name));
  const more = extraBases[d.name]?.map((b) => ({ ...b, props: { ...required, ...b.props }, acts: true, icons: true }));
  const extra = (extraStates[d.name] ?? []).map(
    ({ without, idle, drawers, sized, single, wide, covered, ...props }) => ({
      ...(covered === undefined ? {} : { covered }),
      ...(sized === undefined ? {} : { sized }),
      ...(single === undefined ? {} : { single }),
      ...(wide === undefined ? {} : { wide }),
      // `without` also drops a prop, for a state where the sample values could not be told apart.
      props: Object.fromEntries(
        Object.entries({ ...required, ...filled, ...switched, ...props }).filter(([name]) => !without?.includes(name)),
      ),
      acts: idle !== true,
      icons: true,
      ...(without === undefined ? {} : { without }),
      ...(drawers === undefined ? {} : { drawers }),
    }),
  );
  // An `adaptive` control looks different only on iOS.
  const ios: readonly Base[] = d.props.some((p) => p.name === "adaptive")
    ? [
        {
          props: { ...required, ...filled, ...switched, adaptive: true, ...iosStates[d.name] },
          acts: true,
          icons: true,
          platform: "cupertino",
        },
      ]
    : [];
  return [
    ...(more ?? []),
    { props: required, acts: true, icons: false },
    { props: { ...required, ...filled, ...switched }, acts: true, icons: true },
    { props: { ...required, ...filled }, acts: false, icons: false },
    ...extra,
    ...ios,
  ];
}

const text = (id: string): WidgetNode => ({ id, type: "Text", props: { data: "Label" } });
const icon = (id: string): WidgetNode => ({ id, type: "Icon", props: { icon: { set: "material", name: "star" } } });

/** The parent a widget needs; everything else sits in a column. */
function parentOf(name: string): string {
  if (/^(Expanded|Flexible|Spacer)$/.test(name)) {
    return "Row";
  }
  return /^(Positioned|PositionedDirectional|AnimatedPositioned)$/.test(name) ? "Stack" : "Column";
}

/** The children of a widget that takes them: tabs in a tab bar, slivers in a scroll view, else two texts of different sizes. */
function childrenOf(d: Descriptor): readonly WidgetNode[] {
  if (d.children === undefined && !d.slots.some((s) => s.list === true)) {
    return [];
  }
  if (d.name === "TabBar") {
    return ["a", "b"].map((label) => ({ id: `c-${label}`, type: "Tab", props: { text: label } }));
  }
  if (d.name === "CustomScrollView") {
    return [{ id: "c0", type: "SliverToBoxAdapter", slots: { child: text("c1") } }];
  }
  return [text("c0"), { id: "c1", type: "Text", props: { data: "Much longer label", style: { fontSize: 30 } } }];
}

/** A Scaffold with a drawer at both edges around `slots`. */
function inDrawerScaffold(slots: Record<string, WidgetNode>): WidgetNode {
  const drawer = (id: string): WidgetNode => ({ id, type: "Drawer", slots: { child: text(`${id}-c`) } });
  return { id: "sc", type: "Scaffold", slots: { ...slots, drawer: drawer("d"), endDrawer: drawer("e") } };
}

/** The list slot a widget's children go into, for those that read one. */
const listSlots: Readonly<Record<string, string>> = {
  CupertinoSlidingSegmentedControl: "segments",
  MaterialBanner: "actions",
};

/** A screen that shows the widget in `base`, with `props` over the base's own. */
export function screenOf(d: Descriptor, base: Base, props: Props): WidgetNode {
  const slots = Object.fromEntries(
    d.slots
      .filter((s) => s.list !== true && base.without?.includes(s.name) !== true)
      .map((s) => [
        s.name,
        s.name === "sliver"
          ? { id: "sl", type: "SliverToBoxAdapter", slots: { child: text("s-sliver") } }
          : base.icons && s.name !== "title" && s.name !== "label"
            ? icon(`s-${s.name}`)
            : text(`s-${s.name}`),
      ]),
  );
  // The sliding control reads its list slot, `segments`.
  const listSlot = listSlots[d.name];
  const items = childrenOf(d);
  const many = base.wide === true ? [...items, ...items.map((c) => ({ ...c, id: `${c.id}-2` }))] : items;
  const listed = base.single === true ? items.slice(0, 1) : many;
  const events = base.acts
    ? Object.fromEntries(d.events.map((e) => [e.name, [{ id: "a", action: "showSnackBar", input: {} }]]))
    : {};
  const node: WidgetNode = {
    id: "n",
    type: d.name,
    props: { ...base.props, ...props },
    slots: (listSlot === undefined ? slots : { ...slots, [listSlot]: listed }) as Readonly<Record<string, WidgetNode>>,
    events,
    children: listSlot === undefined ? (d.children === undefined ? items : many) : [],
  };
  if (d.name === "Scaffold") {
    const footer = { persistentFooterButtons: [text("f0"), text("f1")] } as unknown as Record<string, WidgetNode>;
    return { ...node, slots: { ...node.slots, ...footer } };
  }
  const parent: WidgetNode = d.name.startsWith("Sliver")
    ? { id: "p", type: "CustomScrollView", children: [node] }
    : { id: "p", type: parentOf(d.name), children: [node] };
  if (base.sized === true) {
    return { id: "h", type: "SizedBox", props: { height: 600 }, slots: { child: node } };
  }
  return base.drawers === true ? inDrawerScaffold(d.name === "AppBar" ? { appBar: node } : { body: parent }) : parent;
}
