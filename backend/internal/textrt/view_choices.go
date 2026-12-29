// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"cmp"
	"context"
	"encoding/json"
	"slices"
	"strconv"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl"
	"github.com/nightCode42/plux3/backend/internal/pxl/phone"
	"github.com/nightCode42/plux3/backend/internal/textrt/screen"
)

// tabStep begins the keys of the options that go from tab to tab. They are
// left out when a tab bar names the tabs.
const tabStep = "tab:"

// pinStep is an option that needs the PIN before its handler runs.
type pinStep struct {
	reason string
}

// optionOf shows a button, a tile or an area that can be tapped.
func (w *walker) optionOf(x *shown) {
	event := x.firstOf("onPressed", "onTap", "onSelected", "onLongPress", "onDoubleTap")
	if (x.has("enabled") && x.val("enabled") == false) || (x.has("isEnabled") && x.val("isEnabled") == false) {
		event = ""
	}
	area := x.widget.Type == "GestureDetector" || x.widget.Type == "InkWell"
	texts, rest := w.inner(x, "title", "label", "child")
	details, more := w.inner(x, "subtitle", "additionalInfo", "trailing")
	_, before := w.inner(x, "leading")
	rest = slices.Concat(before, rest, more)
	label := x.ownLabel()
	if area && (event == "" || len(rest) > 0) {
		// What is inside is more than a label, so it stays as it is.
		w.everything(x)
		if event == "" {
			return
		}
		label, rest = cmp.Or(label, x.spoken()), nil
	} else {
		label = cmp.Or(label, row(strings.Join(texts, " "), details...), x.str("tooltip"), w.iconLabel(x), x.spoken())
	}
	switch {
	case event != "":
		if x.widget.Type == "BackButton" {
			label = cmp.Or(label, w.s.text(textBack))
		}
		if x.widget.Type == "CloseButton" {
			label = cmp.Or(label, w.s.text(textClose))
		}
		var payload pxl.Value
		if event == "onSelected" {
			payload = x.val("selected") != true
		}
		w.addOption(x, x.tap("", label, event, payload))
	case strings.HasSuffix(x.widget.Type, "ListTile") || strings.HasSuffix(x.widget.Type, "Chip"):
		w.addText(x, screen.BlockItem, label)
	}
	w.out = append(w.out, rest...)
}

// addOption adds an option that has a label; one without cannot be offered.
func (w *walker) addOption(x *shown, o *option) {
	if o.label == "" {
		w.s.reportOnce(x.id, plxerr.New(plxerr.PropValueInvalid, "node %s: the option has no label for the channel", x.node.id))
		return
	}
	w.add(x, &element{option: o})
}

func (w *walker) addText(x *shown, kind screen.BlockKind, texts ...string) {
	if b := blocks(kind, texts...); len(b) > 0 {
		w.add(x, &element{text: b})
	}
}

// row is a label with what belongs to it: "label: value, value".
func row(label string, values ...string) string {
	values = slices.DeleteFunc(slices.Clone(values), func(v string) bool { return v == "" })
	if label == "" || len(values) == 0 {
		return label + strings.Join(values, ", ")
	}
	return label + ": " + strings.Join(values, ", ")
}

// iconLabel is the accessibility label of the icon a button shows instead of
// a text.
func (w *walker) iconLabel(x *shown) string {
	for _, name := range []string{"icon", "child"} {
		for _, i := range x.slotNodes(name) {
			n := x.nodes[i]
			d := widgetsByID()[n.widget]
			if d == nil || d.Type != "Icon" {
				continue
			}
			icon := &shown{place: x.inside(), walker: w, node: n, widget: d, id: x.id + "/" + n.id}
			if label := cmp.Or(icon.str("semanticLabel"), icon.spoken()); label != "" {
				return label
			}
		}
	}
	return ""
}

// pinStep shows a button that a device guards with biometrics. The channel
// has none, so the institution checks the PIN before the handler runs,
// unless it did so already in this session (USSD-020).
func (w *walker) pinStep(x *shown) {
	if len(x.on("onSuccess")) == 0 {
		return
	}
	o := x.tap("", cmp.Or(x.ownLabel(), x.str("label"), x.spoken()), "onSuccess", nil)
	if !w.s.authenticated {
		o.pin = &pinStep{reason: x.str("reason")}
	}
	w.addOption(x, o)
}

// menuShape says which prop holds the entries of a menu, which event an
// entry fires and which prop names the current one. byValue menus send the
// entry's value, the others its index.
type menuShape struct {
	entries, event, current string
	byValue                 bool
}

func menuOf(widget string) (menuShape, bool) {
	switch widget {
	case "BottomNavigationBar", "CupertinoTabBar":
		return menuShape{entries: "items", event: "onTap", current: "currentIndex"}, true
	case "NavigationBar", "NavigationDrawer", "NavigationRail":
		return menuShape{entries: "destinations", event: "onDestinationSelected", current: "selectedIndex"}, true
	case "TabBar":
		return menuShape{entries: "tabs", event: "onTap", current: "selectedIndex"}, true
	case "CupertinoContextMenu":
		return menuShape{entries: "actions", event: "onAction"}, true
	case "MenuAnchor", "PopupMenuButton":
		return menuShape{entries: "items", event: "onSelected", byValue: true}, true
	default:
		return menuShape{}, false
	}
}

// menu offers the destinations of a menu.
func (w *walker) menu(x *shown) {
	if x.widget.Type == "SettingsList" {
		w.settings(x)
		return
	}
	w.everything(x)
	m, ok := menuOf(x.widget.Type)
	if !ok || len(x.on(m.event)) == 0 || x.val("enabled") == false {
		return
	}
	from := strconv.Itoa(x.num(m.current))
	for i, entry := range x.objects(m.entries) {
		key, payload := strconv.Itoa(i), pxl.Value(int64(i))
		if m.byValue {
			key = field(entry, "value")
			payload = key
		}
		if entry["enabled"] == false {
			continue
		}
		o := x.tap(key, field(entry, "label"), m.event, payload)
		if m.current != "" {
			o.selected = x.held(from) == key
			fire := o.do
			o.do = func(ctx context.Context) {
				x.hold(from, key)
				fire(ctx)
			}
		}
		w.addOption(x, o)
		w.tabs = w.tabs || x.widget.Type == "TabBar"
	}
}

// settings shows the rows of a settings list under their headings.
func (w *walker) settings(x *shown) {
	next := 0
	rows := func(n int) {
		for ; n > 0 && next < len(x.node.children); n, next = n-1, next+1 {
			w.visit(x.inside(), x.node.children[next])
		}
	}
	for _, section := range x.objects("sections") {
		w.addText(x, screen.BlockHeading, field(section, "title"))
		n, _ := section["count"].(int64)
		rows(int(n))
	}
	rows(len(x.node.children))
}

// steps shows the current page of a widget with several, and the way on.
func (w *walker) steps(x *shown) {
	n := len(x.node.children)
	if n == 0 {
		return
	}
	props := map[string]string{"TabBarView": "index", "Stepper": "currentStep", "OnboardingPager": "currentPage", "WizardForm": "currentStep"}
	from := strconv.Itoa(x.num(props[x.widget.Type]))
	at, err := strconv.Atoi(x.held(from))
	if err != nil {
		return
	}
	at = min(max(at, 0), n-1)
	last := at == n-1
	// turn shows another page as the widget itself does, then says so.
	turn := func(to int, event string, payload pxl.Value) func(context.Context) {
		return func(ctx context.Context) {
			x.hold(from, strconv.Itoa(to))
			x.fire(ctx, event, payload, false)
		}
	}
	index := func(i int) pxl.Value { return int64(i) }
	var options []*option
	switch x.widget.Type {
	case "TabBarView":
		if !last {
			options = append(options, &option{key: tabStep + "next", label: w.s.deviceText("plux.wizard.next"), do: turn(at+1, "onIndexChanged", index(at+1))})
		}
		if at > 0 {
			options = append(options, &option{key: tabStep + "back", label: w.s.deviceText("plux.wizard.back"), do: turn(at-1, "onIndexChanged", index(at-1))})
		}
	case "Stepper":
		options = w.stepper(x, at)
	case "OnboardingPager":
		if last {
			options = append(options, x.tap("done", cmp.Or(x.str("doneLabel"), w.s.deviceText("plux.pager.done")), "onDone", nil))
		} else {
			options = append(options, &option{key: "next", label: x.str("nextLabel"), do: turn(at+1, "onPageChanged", index(at+1))})
		}
	case "WizardForm":
		title := ""
		if titles, _ := x.val("titles").(pxl.List); at < len(titles) {
			title, _ = titles[at].(string)
		}
		w.addText(x, screen.BlockHeading, strings.TrimSpace(strconv.Itoa(at+1)+"/"+strconv.Itoa(n)+" "+title))
		forward := &option{key: "next", label: x.str("nextLabel"), do: turn(at+1, "onNext", index(at+1))}
		if last {
			forward = x.tap("submit", x.str("submitLabel"), "onSubmit", nil)
		}
		forward.do = x.whenValid(at, forward.do)
		options = append(options, forward)
		if at > 0 {
			w.back = turn(at-1, "onBack", index(at-1))
			options = append(options, &option{key: "back", label: x.str("backLabel"), do: w.back})
		}
	}
	w.visit(x.inside(), x.node.children[at])
	for _, o := range options {
		w.addOption(x, o)
	}
}

// stepper shows where the person is and gives the options of a stepper: its
// own controls, or the other steps when it has none.
func (w *walker) stepper(x *shown, at int) []*option {
	steps := x.objects("steps")
	if at < len(steps) {
		w.addText(x, screen.BlockHeading, row(strconv.Itoa(at+1)+"/"+strconv.Itoa(len(steps))+" "+field(steps[at], "title"), field(steps[at], "subtitle")))
	}
	var out []*option
	if x.enum("controls") != "none" {
		if len(x.on("onStepContinue")) > 0 {
			out = append(out, x.tap("next", w.s.deviceText("plux.wizard.next"), "onStepContinue", nil))
		}
		if len(x.on("onStepCancel")) > 0 {
			o := x.tap("back", w.s.deviceText("plux.wizard.back"), "onStepCancel", nil)
			out = append(out, o)
			if at > 0 {
				w.back = o.do
			}
		}
	}
	if len(out) > 0 || len(x.on("onStepTapped")) == 0 {
		return out
	}
	for i, step := range steps {
		if i != at && enumName("StepState", step["state"]) != "disabled" {
			out = append(out, x.tap("step:"+strconv.Itoa(i), field(step, "title"), "onStepTapped", int64(i)))
		}
	}
	return out
}

// whenValid lets a wizard go on only when the fields of its step are valid;
// until then their errors show, and the first of them is asked again.
func (x *shown) whenValid(at int, do func(context.Context)) func(context.Context) {
	return func(ctx context.Context) {
		names, _ := x.val("stepFields").(pxl.List)
		alias := x.env.added("form")
		if alias == nil || alias.alias == nil || at >= len(names) {
			do(ctx)
			return
		}
		st, f := alias.alias.scope, alias.alias.scope.form(alias.alias.form)
		mine, _ := names[at].(string)
		touched := st.formPart(f, formTouched)
		var fields []string
		for _, name := range strings.Split(mine, ",") {
			if name = strings.TrimSpace(name); f.field(name) != nil {
				touched[name] = true
				fields = append(fields, name)
			}
		}
		st.setForm(f, pxl.Map{formTouched: touched})
		errs := st.formPart(f, formErrors)
		if !slices.ContainsFunc(fields, func(name string) bool { return errs[name] != nil }) {
			do(ctx)
		}
	}
}

// choiceOf asks a question.
func (w *walker) choiceOf(x *shown) {
	switch x.widget.Type {
	case "Checkbox", "CheckboxListTile", "Switch", "SwitchListTile", "CupertinoSwitch":
		w.yesNo(x, "value", "onChanged")
	case "FilterChip":
		w.yesNo(x, "selected", "onSelected")
	case "ConsentCheckbox":
		w.yesNo(x, "value", "onChanged")
		if len(x.on("onLinkTap")) > 0 {
			w.addOption(x, x.tap("link", cmp.Or(x.str("linkLabel"), x.str("label")), "onLinkTap", nil))
		}
	case "Radio", "RadioListTile":
		w.fragment(x, "groupValue", "onChanged", x.str("value"), x.str("value"))
	case "ChoiceChip":
		w.fragment(x, "selected", "onSelected", x.node.id, true)
	default:
		w.select1(x)
	}
}

// choiceLabel is what a yes or no question or a radio button asks.
func (w *walker) choiceLabel(x *shown) string {
	texts, _ := w.inner(x, "title", "label")
	details, _ := w.inner(x, "subtitle")
	return cmp.Or(x.ownLabel(), row(strings.Join(texts, " "), details...), x.str("label"),
		x.str("semanticLabel"), x.str("checkboxSemanticLabel"), x.str("tooltip"), x.spoken())
}

// locked says that a choice cannot be changed: a device shows it, greyed out.
func (x *shown) locked(event string) bool {
	return len(x.on(event)) == 0 || (x.has("enabled") && x.val("enabled") == false)
}

func (w *walker) yesNo(x *shown, prop, event string) {
	from := strconv.FormatBool(x.val(prop) == true)
	now, label := x.held(from), w.choiceLabel(x)
	answers := []*option{{key: "true", label: w.s.text(textYes)}, {key: "false", label: w.s.text(textNo)}}
	if x.locked(event) {
		w.addText(x, screen.BlockItem, row(label, answers[map[bool]int{true: 0, false: 1}[now == "true"]].label))
		return
	}
	for _, o := range answers {
		o.selected = o.key == now
		o.do = func(ctx context.Context) {
			if o.key == now {
				return // A device fires nothing for what is so already.
			}
			x.hold(from, o.key)
			x.fire(ctx, event, o.key == "true", x.node.masked)
			if x.widget.Type == "ConsentCheckbox" && o.key == "true" {
				x.fire(ctx, "onAccepted", x.str("documentVersion"), false)
			}
		}
	}
	w.add(x, &element{choice: &choice{label: label, options: answers, target: x.target(prop, event)}})
}

// fragment is one radio button or chip of a question. Those that share a
// binding and follow each other are joined later.
func (w *walker) fragment(x *shown, prop, event, key string, payload pxl.Value) {
	p, _ := x.widget.Prop(prop)
	bound, local := "", false
	if v := x.node.prop(p.ID); v != nil && v.program != nil {
		for _, r := range v.program.reads {
			bound += strings.Join(r, ".") + ";"
			local = local || (r[0] != "page" && r[0] != "plugin" && r[0] != "app")
		}
	}
	if bound == "" || local {
		// The binding means another value in another row or component.
		bound += x.scope
	}
	from := ""
	if x.widget.Type == "ChoiceChip" {
		if x.val(prop) == true {
			from = key
		}
	} else {
		from, _ = x.val(prop).(string)
	}
	label := w.choiceLabel(x)
	if x.locked(event) {
		if from == key {
			w.addText(x, screen.BlockItem, label)
		}
		return
	}
	o := &option{key: key, selected: from == key, do: func(ctx context.Context) {
		if from != key {
			x.fire(ctx, event, payload, x.node.masked)
		}
	}}
	t := x.target(prop, event)
	w.add(x, &element{choice: &choice{group: x.widget.Type + bound, label: label, options: []*option{o}, target: t, optional: t.optional()}})
}

// entry is a value of a list to choose from.
type entry struct{ key, label string }

// select1 asks for one entry of a list, or for several where the widget
// allows it.
func (w *walker) select1(x *shown) {
	entries, prop, event, several := w.entries(x)
	from := keySet(x.chosen(prop))
	current := keysOf(x.held(from))
	texts, rest := w.inner(x, "label")
	label := cmp.Or(x.ownLabel(), strings.Join(texts, " "), x.str("title"), x.str("hintText"), x.spoken())
	if x.locked(event) {
		var chosen []string
		for _, e := range entries {
			if slices.Contains(current, e.key) {
				chosen = append(chosen, e.label)
			}
		}
		w.addText(x, screen.BlockItem, row(label, chosen...))
		return
	}
	c := &choice{label: label, multiple: several, target: x.target(prop, event)}
	c.optional = len(current) == 0 && !several && c.target.optional()
	for _, e := range entries {
		c.options = append(c.options, &option{key: e.key, label: e.label, selected: slices.Contains(current, e.key), do: func(ctx context.Context) {
			next := []string{e.key}
			if several {
				next = toggled(current, e.key)
			}
			if len(next) == 0 && x.widget.Type == "SegmentedButton" && x.val("emptySelectionAllowed") != true {
				return // The last segment stays, as on a device.
			}
			x.hold(from, keySet(next))
			x.fire(ctx, event, x.selection(e, next), x.node.masked)
		}})
	}
	if len(c.options) > 0 {
		w.add(x, &element{choice: c})
	}
	w.out = append(w.out, rest...)
}

// chosen are the keys of the entries a widget's prop says are chosen.
func (x *shown) chosen(prop string) []string {
	if x.widget.Type == "FilterBar" {
		var out []string
		for _, m := range x.objects(prop) {
			if m["selected"] == true {
				out = append(out, field(m, "id"))
			}
		}
		return out
	}
	switch v := x.val(prop).(type) {
	case string:
		return []string{v}
	case int64:
		return []string{strconv.FormatInt(v, 10)}
	default:
		return x.strings(prop)
	}
}

// strings are the texts of a prop that is a list.
func (x *shown) strings(prop string) []string {
	var out []string
	all, _ := x.val(prop).(pxl.List)
	for _, v := range all {
		if text, ok := v.(string); ok {
			out = append(out, text)
		}
	}
	return out
}

// entriesOf are the entries of a prop that is a list of objects, whose field
// key names them. One without a key is named by its index.
func (x *shown) entriesOf(prop, key string) []entry {
	var out []entry
	for i, m := range x.objects(prop) {
		if m["enabled"] != false {
			id := cmp.Or(field(m, key), strconv.Itoa(i))
			out = append(out, entry{key: id, label: cmp.Or(field(m, "label"), field(m, "tooltip"), id)})
		}
	}
	return out
}

// selection is what a widget sends for a chosen entry.
func (x *shown) selection(e entry, all []string) pxl.Value {
	switch x.widget.Type {
	case "SegmentedButton":
		out := pxl.List{}
		for _, key := range all {
			out = append(out, key)
		}
		return out
	case "CupertinoPicker":
		i, _ := strconv.ParseInt(e.key, 10, 64)
		return i
	case "FilterBar":
		return pxl.Map{"id": e.key, "label": e.label, "selected": slices.Contains(all, e.key)}
	default:
		return e.key
	}
}

func toggled(keys []string, key string) []string {
	if i := slices.Index(keys, key); i >= 0 {
		return slices.Delete(slices.Clone(keys), i, i+1)
	}
	return append(slices.Clone(keys), key)
}

// keySet writes chosen keys as one text, and keysOf reads it.
func keySet(keys []string) string {
	if len(keys) == 0 {
		return ""
	}
	data, err := json.Marshal(keys)
	if err != nil {
		return ""
	}
	return string(data)
}

func keysOf(set string) []string {
	var out []string
	if json.Unmarshal([]byte(set), &out) != nil {
		return nil
	}
	return out
}

// entries are what a list to choose from offers, the prop with the current
// value and the event of a choice.
func (w *walker) entries(x *shown) (out []entry, prop, event string, several bool) {
	switch x.widget.Type {
	case "SegmentedButton":
		return x.entriesOf("segments", "value"), "selected", "onSelectionChanged", x.val("multiSelectionEnabled") == true
	case "DropdownMenu":
		return x.entriesOf("dropdownMenuEntries", "value"), "initialSelection", "onSelected", false
	case "SortSheet":
		return x.entriesOf("options", "id"), "selected", "onSelected", false
	case "FilterBar":
		return x.entriesOf("filters", "id"), "filters", "onToggle", true
	case "Autocomplete":
		for _, text := range x.strings("options") {
			out = append(out, entry{key: text, label: text})
		}
		return out, "initialValue", "onSelected", false
	case "CupertinoSlidingSegmentedControl":
		labels, disabled := x.slotNodes("segments"), x.strings("disabledChildren")
		for i, value := range x.strings("values") {
			if !slices.Contains(disabled, value) && i < len(labels) {
				out = append(out, entry{key: value, label: cmp.Or(w.labelAt(x, labels[i]), value)})
			}
		}
		return out, "groupValue", "onValueChanged", false
	case "CupertinoPicker":
		for i, child := range x.node.children {
			out = append(out, entry{key: strconv.Itoa(i), label: w.labelAt(x, child)})
		}
		return out, "selectedIndex", "onSelectedItemChanged", false
	case "CountryPicker":
		return w.countries(), "value", "onSelected", false
	case "CurrencyPicker":
		return w.currencies(x.strings("currencies")), "value", "onSelected", false
	default:
		return nil, "", "", false
	}
}

// labelAt is the text of one node.
func (w *walker) labelAt(x *shown, i int) string {
	sub := &walker{s: w.s, page: w.page, at: w.at}
	sub.visit(x.inside(), i)
	var texts []string
	for _, e := range sub.out {
		for _, b := range e.text {
			texts = append(texts, b.Text)
		}
	}
	return strings.Join(texts, " ")
}

// countries are the countries by their name in the session's language.
func (w *walker) countries() []entry {
	loc := w.s.formats()
	var out []entry
	for a := 'A'; a <= 'Z'; a++ {
		for b := 'A'; b <= 'Z'; b++ {
			code := string(a) + string(b)
			if !phone.Known(code) {
				continue
			}
			name := code
			if loc != nil {
				if known, ok := loc.TerritoryName(code); ok {
					name = known
				}
			}
			out = append(out, entry{key: code, label: name})
		}
	}
	slices.SortStableFunc(out, func(a, b entry) int { return cmp.Compare(a.label, b.label) })
	return out
}

func (w *walker) currencies(only []string) []entry {
	if len(only) == 0 {
		only = []string{"CHF", "EUR", "GBP", "JPY", "USD"} // As a device without currency names does.
	}
	loc := w.s.formats()
	var out []entry
	for _, code := range only {
		name := code
		if loc != nil {
			name = cmp.Or(loc.CurrencyName(code), code)
		}
		out = append(out, entry{key: code, label: name})
	}
	slices.SortStableFunc(out, func(a, b entry) int { return cmp.Compare(a.label, b.label) })
	return out
}
