// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package codegen

import (
	"fmt"
	"regexp"
	"slices"
	"strconv"
	"strings"
	"testing"

	"github.com/nightCode42/plux3/tools/internal/registry"
)

// TestRenderDartCoversEveryWidget checks that every widget of phase P3 has
// a generated builder or is listed as hand-written, exactly once, and that
// the hand-written ones are the widgets the generator cannot express.
//
// Verifies: WGT-002.
func TestRenderDartCoversEveryWidget(t *testing.T) {
	t.Parallel()
	r := loadRegistry(t)
	src, err := renderDart(r)
	if err != nil {
		t.Fatal(err)
	}
	out := string(src)
	section := func(start string) string {
		i := strings.Index(out, start)
		if i < 0 {
			t.Fatalf("no %q", start)
		}
		j := strings.Index(out[i:], "};")
		return out[i : i+j]
	}
	entry := regexp.MustCompile(`(?m)^  (\d+): `)
	ids := func(s string) []uint32 {
		var got []uint32
		for _, m := range entry.FindAllStringSubmatch(s, -1) {
			n, _ := strconv.ParseUint(m[1], 10, 32)
			got = append(got, uint32(n))
		}
		return got
	}
	generated := ids(section("const Map<int, NodeBuilder> generatedBuilders"))
	hand := ids(section("const Map<int, String> handWrittenBuilders"))
	var handNames []string
	for _, w := range r.Widgets {
		if w.Phase != "P3" {
			continue
		}
		inGen, inHand := slices.Contains(generated, w.ID), slices.Contains(hand, w.ID)
		if inGen == inHand {
			t.Errorf("%s: generated %v, hand-written %v", w.Type, inGen, inHand)
		}
		if inHand {
			handNames = append(handNames, w.Type)
		}
	}
	want := []string{
		"CupertinoSlidingSegmentedControl", "EmptyState", "ErrorState", "FilledButton", "FloatingActionButton",
		"ForEach", "GridView", "Icon", "If", "Image", "ListView", "Match", "OfflineBanner", "PageView",
		"Responsive", "Scrollbar", "SkeletonLoader", "SliverGrid", "SliverList", "Slot", "Transform",
	}
	if !slices.Equal(handNames, want) {
		t.Errorf("hand-written builders %v, want %v", handNames, want)
	}
	for _, name := range want {
		if !strings.Contains(out, "static const int "+dartMember(lowerFirst(name))+" = ") {
			t.Errorf("WidgetIds lacks %s", name)
		}
	}
	for _, typ := range []string{"EdgeInsets", "WidgetStateColor", "ShapeBorder"} {
		if !strings.Contains(out, "abstract final class "+typ+"Fields") {
			t.Errorf("no field IDs for %s", typ)
		}
	}
	again, err := renderDart(r)
	if err != nil || string(again) != out {
		t.Error("renderDart is not deterministic")
	}
}

// TestCallbackShapes covers the Flutter callback types an event wires.
func TestCallbackShapes(t *testing.T) {
	t.Parallel()
	for _, c := range []struct {
		typ   string
		arity int
		async bool
		ok    bool
	}{
		{"VoidCallback", 0, false, true},
		{"GestureTapCallback", 0, false, true},
		{"ValueChanged<bool?>", 1, false, true},
		{"void Function()", 0, false, true},
		{"void Function(bool)", 1, false, true},
		{"void Function(Object, StackTrace?)", 2, false, true},
		{"void Function(Map<String, int>, int)", 2, false, true},
		{"Future<void> Function()", 0, true, true},
		{"FutureOr<void> Function()", 0, true, true},
		{"bool Function(int)", 0, false, false},
		{"DragUpdateCallback", 0, false, false},
	} {
		arity, async, ok := callbackShape(c.typ)
		if arity != c.arity || async != c.async || ok != c.ok {
			t.Errorf("%s: %d %v %v", c.typ, arity, async, ok)
		}
	}
	got, reason := eventArg(registry.Event{ID: 2}, registry.Parameter{Type: "void Function(Object, StackTrace?)?"})
	if reason != "" || got != "c.handles(2) ? (v, _) => c.fire(2, v) : null" {
		t.Errorf("eventArg: %q %q", got, reason)
	}
	got, _ = eventArg(registry.Event{ID: 3}, registry.Parameter{Type: "Future<void> Function()?"})
	if got != "c.handles(3) ? () async => c.fire(3) : null" {
		t.Errorf("async eventArg: %q", got)
	}
	if _, reason := eventArg(registry.Event{ID: 1}, registry.Parameter{Type: "DragUpdateCallback?"}); reason == "" {
		t.Error("an unknown callback typedef must be written by hand")
	}
}

// TestRenderHelpers covers the literal, default and type helpers.
func TestRenderHelpers(t *testing.T) {
	t.Parallel()
	for in, want := range map[string]string{
		"strokeAlignInside":                   "BorderSide.strokeAlignInside",
		"kDefaultTrackpadScrollToScaleFactor": "kDefaultTrackpadScrollToScaleFactor",
		"double.infinity":                     "double.infinity",
		"const CircleBorder()":                "const CircleBorder()",
		"null":                                "null",
		"Icons":                               "Icons",
	} {
		if got := qualifyDefault(in, "BorderSide"); got != want {
			t.Errorf("qualifyDefault(%q) = %q, want %q", in, got, want)
		}
	}
	if got := qualifyDefault("x", ""); got != "x" {
		t.Errorf("no class: %q", got)
	}
	lit := dartLiteral(map[string]any{"b": []any{1.0, "s", true, nil}, "a": 2.5})
	if lit != "const <String, Object?>{'a': 2.5, 'b': <Object?>[1.0, 's', true, null]}" {
		t.Errorf("dartLiteral: %s", lit)
	}
	if dartLiteral(struct{}{}) != "null" {
		t.Error("an unknown value is null")
	}
	if got := substituteT("Map<T, Widget> Function(T?)"); got != "Map<String, Widget> Function(String?)" {
		t.Errorf("substituteT: %s", got)
	}
	if dartMember("if") != "if_" || dartMember("start") != "start" {
		t.Error("dartMember")
	}
	params := []registry.Parameter{{Name: "a", Named: true}, {Name: "b", Named: false}, {Name: "c", Named: true}}
	locals, call, reason := renderCall("W", params, map[string]argument{
		"a": {expr: "x", omit: true},
		"b": {expr: "y"},
	}, "  ")
	if reason != "" || len(locals) != 1 || !strings.Contains(call, "o0 == null") || !strings.Contains(call, "a: o0") {
		t.Errorf("renderCall: %v %s %s", locals, call, reason)
	}
	many := map[string]argument{}
	var ps []registry.Parameter
	for _, n := range []string{"p", "q", "r", "s"} {
		ps = append(ps, registry.Parameter{Name: n, Named: true})
		many[n] = argument{expr: n, omit: true}
	}
	if _, _, reason := renderCall("W", ps, many, ""); reason == "" {
		t.Error("more than three omitted arguments must be written by hand")
	}
}

// TestDecoderChoice covers the decoders chosen for a Plux type and a
// Flutter parameter type.
func TestDecoderChoice(t *testing.T) {
	t.Parallel()
	g := &renderGen{decoders: map[string]string{"EdgeInsets": "EdgeInsetsGeometry", "BoxDecoration": "BoxDecoration", "Shadow": "Shadow"}, lists: map[string]string{}}
	for _, c := range []struct{ typ, want, fn string }{
		{"double", "double", "asDouble"},
		{"string?", "String", "asString"},
		{"EdgeInsets", "EdgeInsetsGeometry", "decodeEdgeInsets"},
		{"EdgeInsets", "EdgeInsets", "decodeEdgeInsetsResolved"},
		{"BoxDecoration", "Decoration", "decodeBoxDecoration"},
		{"list<Shadow>", "List<Shadow>", "listOfShadow"},
		{"list<string>", "Set<String>", "asStringSet"},
	} {
		fn, reason := g.decoderFor(c.typ, c.want)
		if fn != c.fn || reason != "" {
			t.Errorf("%s as %s: %q %q", c.typ, c.want, fn, reason)
		}
	}
	for _, c := range [][2]string{{"double", "SliverGridDelegate"}, {"list<Shadow>", "int"}, {"Unknown", "X"}, {"EdgeInsets", "int"}} {
		if _, reason := g.decoderFor(c[0], c[1]); reason == "" {
			t.Errorf("%s as %s must be rejected", c[0], c[1])
		}
	}
	if !strings.Contains(g.lists["Shadow"], "List<Shadow>? listOfShadow(") {
		t.Errorf("list decoder: %q", g.lists["Shadow"])
	}
}

// TestConstructorChoice checks the builders of widgets whose adaptive
// prop selects Flutter's adaptive constructor: each call takes only the
// arguments its constructor declares.
//
// Verifies: WGT-011.
func TestConstructorChoice(t *testing.T) {
	t.Parallel()
	src, err := renderDart(loadRegistry(t))
	if err != nil {
		t.Fatal(err)
	}
	out := string(src)
	builder := func(name string) string {
		i := strings.Index(out, "Widget _build"+name+"(")
		if i < 0 {
			t.Fatalf("no builder for %s", name)
		}
		return out[i : i+strings.Index(out[i:], "\n}\n")]
	}
	for _, name := range []string{"Switch", "SwitchListTile", "Slider", "Checkbox", "CheckboxListTile", "Radio", "RadioListTile", "CircularProgressIndicator"} {
		b := builder(name)
		adaptive := regexp.MustCompile(`\? ` + name + `(<String>)?\.adaptive\(`)
		unnamed := regexp.MustCompile(`: ` + name + `(<String>)?\(`)
		if !strings.Contains(b, "asBool) == true") || !adaptive.MatchString(b) || len(unnamed.FindAllString(b, -1)) != 1 {
			t.Errorf("%s does not choose its adaptive constructor:\n%s", name, b)
		}
	}
	sw := builder("Switch")
	if strings.Count(sw, "applyCupertinoTheme:") != 1 || strings.Index(sw, "applyCupertinoTheme:") > strings.Index(sw, ": Switch(") {
		t.Error("applyCupertinoTheme belongs to Switch.adaptive only")
	}
	sl := builder("Slider")
	if strings.Count(sl, "padding:") != 1 || strings.Index(sl, "padding:") < strings.Index(sl, ": Slider(") {
		t.Error("padding belongs to the unnamed Slider constructor only")
	}
}

// A text field that expands must get null maxLines and minLines, which Flutter asserts, so their descriptor defaults
// apply only while the node does not expand; the document's own value passes either way. A field without expands
// keeps its default (row 419: an expanding TextField showed Flutter's red error box on the phone).
//
// Verifies: WGT-002.
func TestRenderDartExpandingFieldsGetNullLines(t *testing.T) {
	t.Parallel()
	r := loadRegistry(t)
	src, err := renderDart(r)
	if err != nil {
		t.Fatal(err)
	}
	out := string(src)
	builder := func(name string) string {
		i := strings.Index(out, "Widget _build"+name+"(")
		if i < 0 {
			t.Fatalf("no builder for %s", name)
		}
		return out[i : i+strings.Index(out[i:], "\n}\n")]
	}
	var expanding []string
	for _, w := range r.Widgets {
		e, ok := findPropByParam(w.Props, "expands")
		if w.Phase != "P3" || w.Layer != 1 || !ok {
			continue
		}
		expanding = append(expanding, w.Type)
		b := builder(w.Type)
		for _, param := range []string{"maxLines", "minLines"} {
			p, ok := findPropByParam(w.Props, param)
			if !ok {
				t.Errorf("%s has expands but no %s", w.Type, param)
				continue
			}
			want := fmt.Sprintf("%s: c.decode(%d, asInt),", param, p.ID)
			if p.Default != nil {
				want = fmt.Sprintf("%s: c.decode(%d, asInt) ?? (c.decode(%d, asBool) == true ? null : %s),", param, p.ID, e.ID, p.Default)
			}
			if !strings.Contains(b, want) {
				t.Errorf("%s: want %q in\n%s", w.Type, want, b)
			}
		}
	}
	slices.Sort(expanding)
	if want := []string{"CupertinoTextField", "TextField", "TextFormField"}; !slices.Equal(expanding, want) {
		t.Errorf("widgets with expands %v, want %v", expanding, want)
	}
	for _, w := range r.Widgets {
		if w.Type != "DropdownMenu" {
			continue
		}
		p, _ := findPropByParam(w.Props, "maxLines")
		if want := fmt.Sprintf("maxLines: c.decode(%d, asInt) ?? %s,", p.ID, p.Default); !strings.Contains(builder(w.Type), want) {
			t.Errorf("DropdownMenu has no expands and keeps its default: want %q", want)
		}
	}
}

// An optional list slot that is empty reaches Flutter as null, as an absent parameter does, while a required list
// keeps its empty list: Flutter draws a Scaffold's footer bar for an empty persistentFooterButtons, which the
// Studio canvas never drew, so the phone showed a coloured bar under the page.
//
// Verifies: WGT-002.
func TestRenderDartPassesEmptyOptionalListsAsNull(t *testing.T) {
	t.Parallel()
	src, err := renderDart(loadRegistry(t))
	if err != nil {
		t.Fatal(err)
	}
	out := string(src)
	for _, want := range []string{"persistentFooterButtons: c.slotListOrNull(", "actions: c.slotListOrNull("} {
		if !strings.Contains(out, want) {
			t.Errorf("missing %q", want)
		}
	}
	if !strings.Contains(out, "children: c.slotList(") {
		t.Error("a required children list must stay a list")
	}
}

// An enum whose decoder is written by hand gets no generated typed decoder, while its name decoder stays: the
// hand-written TextInputAction decoder refuses the actions the platform's keyboards lack, which Flutter asserts as the
// field takes focus (row 461: on Android a continueAction field opened no keyboard). Every builder of a text input
// still decodes its action through it.
//
// Verifies: WGT-002.
func TestRenderDartLeavesHandWrittenEnumDecoders(t *testing.T) {
	t.Parallel()
	src, err := renderDart(loadRegistry(t))
	if err != nil {
		t.Fatal(err)
	}
	out := string(src)
	if strings.Contains(out, "decodeTextInputAction(Decoding d") {
		t.Error("TextInputAction's decoder is written by hand; the generator must not write one")
	}
	if !strings.Contains(out, "String? nameTextInputAction(Decoding d") {
		t.Error("TextInputAction keeps its generated name decoder")
	}
	// A builder may call a constructor more than once (CupertinoTextField does, one call for an unset decoration, row
	// 466), so builders are counted, not calls.
	builders := 0
	for _, b := range strings.Split(out, "\nWidget _build")[1:] {
		if strings.Contains(b, "textInputAction: c.decode(") {
			builders++
		}
	}
	if n := strings.Count(out, "textInputAction: c.decode("); builders != 4 || strings.Count(out, ", decodeTextInputAction),") != n {
		t.Errorf("want the 4 text input builders to decode textInputAction with decodeTextInputAction, got %d builders", builders)
	}
}

// A button's `enabled`, which no Flutter parameter takes, disables it: while it is false no event gets a callback,
// so Flutter draws the button disabled and runs nothing, as it does for a button whose onPressed is null (row 396:
// ln-interests' Done was drawn enabled with nothing picked, and only its action checked). The buttons that take an
// action have it; the generated ones gate every event, and the builders of the floating action button and the filled
// button (whose icon slot chooses FilledButton.icon, row 473) are written by hand.
//
// Verifies: WGT-002.
func TestRenderDartEnabledGatesEvents(t *testing.T) {
	t.Parallel()
	r := loadRegistry(t)
	src, err := renderDart(r)
	if err != nil {
		t.Fatal(err)
	}
	out := string(src)
	var gated []string
	generated := 0
	for _, w := range r.Widgets {
		i := slices.IndexFunc(w.Props, func(p registry.Prop) bool { return p.Name == "enabled" })
		if w.Layer != 1 || i < 0 || len(w.Props[i].Flutter) > 0 {
			continue
		}
		p := w.Props[i]
		gated = append(gated, w.Type)
		if p.Type != "bool" || string(p.Default) != "true" || !p.IsBindable() {
			t.Errorf("%s.enabled: a bindable bool, true by default; got %s %s", w.Type, p.Type, p.Default)
		}
		at := strings.Index(out, "Widget _build"+w.Type+"(")
		if at < 0 {
			if !strings.Contains(out, w.Type+"Props {") {
				t.Errorf("%s has neither a generated builder nor prop IDs for its hand-written one", w.Type)
			}
			continue
		}
		generated++
		body := out[at : at+strings.Index(out[at:], "\n}\n")]
		if want := fmt.Sprintf("final enabled = c.decode(%d, asBool) ?? true;", p.ID); !strings.Contains(body, want) {
			t.Errorf("%s: want %q in\n%s", w.Type, want, body)
		}
		for _, e := range w.Events {
			if want := fmt.Sprintf("enabled && c.handles(%d) ?", e.ID); !strings.Contains(body, want) {
				t.Errorf("%s.%s is not gated by enabled: want %q in\n%s", w.Type, e.Name, want, body)
			}
		}
		if n := strings.Count(body, "c.handles("); n != len(w.Events) {
			t.Errorf("%s: %d events wired, want %d", w.Type, n, len(w.Events))
		}
	}
	slices.Sort(gated)
	want := []string{"CupertinoButton", "ElevatedButton", "FilledButton", "FloatingActionButton", "IconButton", "OutlinedButton", "TextButton"}
	if !slices.Equal(gated, want) {
		t.Errorf("buttons with enabled %v, want %v", gated, want)
	}
	if n := strings.Count(out, "final enabled = "); n != generated || generated == 0 {
		t.Errorf("%d builders declare enabled, want the %d generated gated ones", n, generated)
	}
}

// TestEnabledGateRefusesWhatCannotGate checks that an `enabled` prop the generator cannot use as a gate leaves the
// builder to be written by hand, with the reason.
//
// Verifies: WGT-002.
func TestEnabledGateRefusesWhatCannotGate(t *testing.T) {
	t.Parallel()
	g := newRenderGen(loadRegistry(t))
	var button *registry.Widget
	for _, w := range g.r.Widgets {
		if w.Type == "TextButton" {
			button = w
		}
	}
	if button == nil {
		t.Fatal("no TextButton")
	}
	for name, edit := range map[string]func(w *registry.Widget){
		"not a bool": func(w *registry.Widget) {
			for i := range w.Props {
				if w.Props[i].Name == "enabled" {
					w.Props[i].Type = "string"
				}
			}
		},
		"no event": func(w *registry.Widget) { w.Events = nil },
	} {
		w := *button
		w.Props, w.Events = slices.Clone(button.Props), slices.Clone(button.Events)
		edit(&w)
		if code, reason := g.builder(&w); code != "" || !strings.Contains(reason, "enabled") {
			t.Errorf("%s: want a reason naming enabled, got %q %q", name, code, reason)
		}
	}
}

// A prop the document leaves unset keeps Flutter's default where Flutter's parameter is nullable but defaults to a
// value: passing null replaces the default (row 466: a CupertinoTextField got `decoration: null` and
// `placeholderStyle: null`, and lost its rounded border and its grey placeholder). A public default follows the
// decode; a private one leaves the argument out while it is null.
//
// Verifies: WGT-002.
func TestRenderDartKeepsFlutterDefaultsOfNullableParameters(t *testing.T) {
	t.Parallel()
	r := loadRegistry(t)
	src, err := renderDart(r)
	if err != nil {
		t.Fatal(err)
	}
	out := string(src)
	g := newRenderGen(r)
	checked := 0
	for _, w := range r.Widgets {
		i := strings.Index(out, "Widget _build"+w.Type+"(")
		if w.Phase != "P3" || w.Flutter == nil || i < 0 {
			continue
		}
		body := out[i : i+strings.Index(out[i:], "\n}\n")]
		c := g.api.Classes[w.Flutter.Key()]
		params := map[string]registry.Parameter{}
		for _, p := range c.Constructors[w.Flutter.Constructors[0]] {
			params[p.Name] = p
		}
		for _, p := range w.Props {
			if len(p.Flutter) != 1 || p.Default != nil {
				continue
			}
			fp, ok := params[p.Flutter[0]]
			if !ok || !strings.HasSuffix(fp.Type, "?") || fp.Default == "" || fp.Default == "null" {
				continue
			}
			checked++
			bare := regexp.MustCompile(`\b` + fp.Name + `: c\.decode\(` + strconv.Itoa(int(p.ID)) + `, \w+\),`)
			if bare.MatchString(body) {
				t.Errorf("%s.%s passes null when unset, which replaces Flutter's default %s", w.Type, fp.Name, fp.Default)
			}
		}
	}
	if checked == 0 {
		t.Fatal("no nullable parameter with a default was checked")
	}
	for _, want := range []string{
		"placeholderStyle: c.decode(5, decodeTextStyle) ?? const TextStyle(fontWeight: FontWeight.w400, color: CupertinoColors.placeholderText),",
		"decoration: c.decode(2, decodeInputDecoration) ?? const InputDecoration(),",
		"final o0 = c.decode(2, decodeBoxDecoration);",
	} {
		if !strings.Contains(out, want) {
			t.Errorf("missing %q", want)
		}
	}
}
