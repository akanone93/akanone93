// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"context"
	"crypto/sha256"
	"encoding/base64"
	"encoding/json"
	"slices"
	"strconv"
	"strings"
	"sync"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl"
	"github.com/nightCode42/plux3/backend/internal/schema/registry"
	"github.com/nightCode42/plux3/backend/internal/textrt/screen"
)

// element is one thing a page shows on a text channel, in reading order.
type element struct {
	// id is the path of node IDs from the page's root, with the key or the
	// index of each row: the same element has the same id for as long as the
	// page is open, whatever else appears or goes.
	id string
	// parent is the id of the node around it.
	parent string
	// rows is place.rows.
	rows string
	// Exactly one of these is set.
	title  string
	text   []screen.Block
	option *option
	choice *choice
	input  *input
}

// asks reports whether the element takes a screen of its own.
func (e *element) asks() bool { return e.choice != nil || e.input != nil }

// option is what a person can choose.
type option struct {
	// key tells the options of one element apart; it is a value, never a
	// label, so that a label may change between the screen and the reply.
	key      string
	label    string
	selected bool
	// handlers are what choosing it runs, for a form that looks for the
	// option that submits it.
	handlers []*handlerModel
	do       func(ctx context.Context)
	// pin is set when the person has to give the PIN first.
	pin *pinStep
}

// choice is a question with one answer, or with several and a last option
// that ends it.
type choice struct {
	// group names the questions whose fragments are one: radio buttons and
	// choice chips that share a binding. It is empty for a whole question.
	group    string
	label    string
	options  []*option
	multiple bool
	optional bool
	target   *target
}

// place is where nodes are read: the nodes they are indexes of, what their
// bindings see and the path so far.
type place struct {
	nodes  []*nodeModel
	env    evalEnv
	path   string
	plugin *pluginModel
	// scope is the path of the row or the component around the nodes.
	scope string
	// rows is a digest of the rows without a key around the nodes: when one
	// of them changes, an option in it is no longer the one that was shown.
	rows string
	// fills are the slots of the component instance the nodes belong to.
	fills *instance
}

// instance is a component on a page, seen from outside.
type instance struct {
	at    place
	node  *nodeModel
	model *componentModel
}

// walker reads the page on top. It keeps what it found in out.
type walker struct {
	s    *Session
	page *pageInstance
	at   *viewPage
	out  []*element
	// back goes to the step before, for a page with steps.
	back func(ctx context.Context)
	// tabs says that a tab bar already offers the tabs of the page.
	tabs bool
	// left are the elements that the channel does not show.
	left []LeftOut
}

// shown is a node with a widget that is on the page.
type shown struct {
	place
	walker *walker
	node   *nodeModel
	widget *registry.Widget
	id     string
}

// widgetsByID finds the descriptor of a node. It is built once and never
// changes.
var widgetsByID = sync.OnceValue(func() map[uint32]*registry.Widget {
	all := registry.Widgets()
	out := make(map[uint32]*registry.Widget, len(all))
	for i := range all {
		out[all[i].ID] = &all[i]
	}
	return out
})

// elements walks a page in document order (CHN-003, CHN-004, CHN-006).
func (s *Session) elements(p *pageInstance) []*element {
	return s.walk(p).out
}

func (s *Session) walk(p *pageInstance) *walker {
	w := &walker{s: s, page: p, at: s.placeOn(p)}
	if len(p.model.nodes) > 0 {
		w.visit(place{nodes: p.model.nodes, env: p.state.view(), plugin: p.model.plugin}, 0)
	}
	w.out = joinChoices(adoptLabels(w.out))
	if w.tabs {
		w.out = slices.DeleteFunc(w.out, func(e *element) bool { return e.option != nil && strings.HasPrefix(e.option.key, tabStep) })
	}
	return w
}

// short makes an id fit for the snapshot. It also hides what a row's key may
// tell of the person.
func short(id string) string {
	const bytes = 12
	sum := sha256.Sum256([]byte(id))
	return base64.RawURLEncoding.EncodeToString(sum[:bytes])
}

// eval gives a value of a node. One that cannot be evaluated is reported and
// absent, as on a device.
func (w *walker) eval(n *nodeModel, e evalEnv, v *valueModel) pxl.Value {
	out, err := eval(v, e)
	if err != nil {
		w.problem(n, err)
		return nil
	}
	return out
}

func (w *walker) problem(n *nodeModel, err error) {
	w.s.reportOnce(n.id+err.Error(), plxerr.Wrap(plxerr.PropValueInvalid, err, "node %s", n.id))
}

func (w *walker) text(n *nodeModel, e evalEnv, v *valueModel) string {
	text, _ := w.eval(n, e, v).(string)
	return strings.TrimSpace(text)
}

func (w *walker) visit(p place, i int) {
	n := p.nodes[i]
	if n.visible != nil && w.eval(n, p.env, n.visible) == false {
		return
	}
	if c := n.channel; c != nil {
		if c.hide {
			w.leave(n, LeftOutHidden, "")
			return
		}
		if c.alternative != 0 {
			w.leave(n, LeftOutReplaced, "")
			w.visit(p, c.alternative)
			return
		}
	}
	x := &shown{place: p, walker: w, node: n, id: p.path + "/" + n.id}
	switch {
	case n.widget != 0:
		x.widget = widgetsByID()[n.widget]
		w.visitWidget(x)
	case len(n.arms) > 0:
		w.variant(x)
	case n.component != "":
		w.component(x)
	default:
		w.refuse(x)
	}
}

// refuse takes the place of an element the channel cannot run. The compiler
// reports these, so one that gets here is a release that was published
// against its advice (CHN-005, CHN-008).
func (w *walker) refuse(x *shown) {
	what, why := "a native slot", ""
	if x.widget != nil {
		what, why = x.widget.Type, x.widget.On(registry.ChannelUSSD).Reason
	}
	w.leave(x.node, LeftOutBlocked, why)
	w.s.reportOnce(x.id, plxerr.New(plxerr.ChannelElementRefused, "node %s: %s does not run on the channel", x.node.id, what))
	w.add(x, &element{text: blocks(screen.BlockText, w.s.text(textInApp))})
}

func (w *walker) add(x *shown, e *element) {
	e.id, e.parent, e.rows = x.id, x.path, x.rows
	w.out = append(w.out, e)
}

func (w *walker) variant(x *shown) {
	assigned, _ := w.s.experiments[x.node.experiment].(string)
	arm := x.node.arms[0]
	for _, a := range x.node.arms {
		if a.name == assigned {
			arm = a
			break
		}
	}
	if drawn, ok := w.s.enrolled[x.node.experiment]; ok {
		w.s.noteExposure(x.node.experiment, drawn)
	}
	p := x.place
	p.path = x.id
	w.visit(p, arm.node)
}

// component shows an instance of a component in a scope of its own.
func (w *walker) component(x *shown) {
	if text := x.replacement(); text != "" {
		w.add(x, &element{text: blocks(screen.BlockText, text)})
		return
	}
	c, ok := x.plugin.component(x.node.component)
	if !ok || len(c.nodes) == 0 {
		w.refuse(x)
		return
	}
	props, sensitive := pxl.Map{}, map[string]bool{}
	for i, d := range c.props {
		given, from := x.node.prop(uint32(i)), x.env //nolint:gosec // A component has a few props.
		if given == nil {
			given, from.owner = d.def, c.owner
		}
		props[d.name] = w.eval(x.node, from, given)
		if d.sensitive || from.readsSensitive(given) {
			sensitive[d.name] = true
		}
	}
	st, err := w.page.component(short(x.id), c, x.env, props, sensitive)
	if err != nil {
		w.problem(x.node, err)
		return
	}
	in := &instance{at: x.place, node: x.node, model: c}
	w.s.view.instances[st] = in
	w.visit(place{nodes: c.nodes, env: st.view(), path: x.id, plugin: x.plugin, scope: x.id, rows: x.rows, fills: in}, 0)
}

// emitted finds the handlers a component's event runs: those of its
// instance on the page, with what the page's bindings see there.
func (s *Session) emitted(component *scopeState, event string) ([]*handlerModel, evalEnv) {
	view, err := s.viewOf()
	if err != nil {
		return nil, evalEnv{}
	}
	in, ok := view.instances[component]
	if !ok {
		for _, p := range s.pages {
			s.walk(p)
		}
		if in, ok = view.instances[component]; !ok {
			return nil, evalEnv{}
		}
	}
	i := slices.Index(in.model.events, event)
	if i < 0 {
		return nil, evalEnv{}
	}
	return handlersOf(in.node, uint32(i)), in.at.env //nolint:gosec // A component has a few events.
}

func handlersOf(n *nodeModel, event uint32) []*handlerModel {
	var out []*handlerModel
	for _, h := range n.handlers {
		if h.event == event && h.graph != nil {
			out = append(out, h)
		}
	}
	return out
}

// visitWidget shows a widget by its class and mapping on the channel.
func (w *walker) visitWidget(x *shown) {
	if x.widget == nil {
		w.refuse(x)
		return
	}
	c := x.widget.On(registry.ChannelUSSD)
	if c.Class == registry.ClassBlocked || c.Class == 0 {
		w.refuse(x)
		return
	}
	switch c.Mapping {
	case registry.MappingTitle:
		w.titleBar(x)
		return
	case registry.MappingOption:
		w.optionOf(x)
		return
	case registry.MappingPINStep:
		w.pinStep(x)
		return
	case registry.MappingChoice:
		w.choiceOf(x)
		return
	case registry.MappingInput:
		w.inputOf(x, c.Input)
		return
	}
	switch text := x.replacement(); {
	case text == "":
	case c.Mapping == registry.MappingMenu || c.Mapping == registry.MappingScreen:
		w.add(x, &element{text: blocks(screen.BlockHeading, text)})
	default:
		w.add(x, &element{text: blocks(screen.BlockText, text)})
		return
	}
	switch c.Mapping {
	case "":
		if c.Class == registry.ClassSilent && x.widget.Category == decoration && len(x.node.children)+len(x.node.slots) == 0 {
			w.leave(x.node, LeftOutSilent, "")
		}
		w.container(x)
	case registry.MappingText:
		w.composite(x)
	case registry.MappingPagedText:
		w.document(x)
	case registry.MappingMenu:
		w.menu(x)
	case registry.MappingScreen:
		w.steps(x)
	default:
		w.refuse(x)
	}
}

// container shows what is in a widget that shows nothing itself.
func (w *walker) container(x *shown) {
	switch x.widget.Type {
	case "If":
		if x.val("condition") == true {
			w.slot(x, "then")
		} else {
			w.slot(x, "else")
		}
	case "Match":
		w.match(x)
	case "Responsive":
		w.slot(x, "compact")
	case "Slot":
		w.fill(x)
	case "FormScope":
		x.env = x.env.withForm(x.str("form"))
		w.slot(x, "child")
	case "DataScope":
		w.dataScope(x)
	case "IndexedStack":
		if i := x.num("index"); i >= 0 && i < len(x.node.children) {
			w.visit(x.inside(), x.node.children[i])
		}
	case "AnimatedCrossFade":
		if x.enum("crossFadeState") == "showSecond" {
			w.slot(x, "secondChild")
		} else {
			w.slot(x, "firstChild")
		}
	case "Image":
		// Its slots stand in for a picture that is not there.
	default:
		if _, listed := x.widget.Slot("item"); listed {
			w.list(x)
			return
		}
		w.everything(x)
	}
}

// everything shows all slots in the order of the descriptor, then the
// children, but the slots named.
func (w *walker) everything(x *shown, but ...string) {
	for i := range x.widget.Slots {
		if name := x.widget.Slots[i].Name; !slices.Contains(but, name) {
			w.slot(x, name)
		}
	}
	for _, i := range x.node.children {
		w.visit(x.inside(), i)
	}
}

func (x *shown) inside() place {
	p := x.place
	p.path = x.id
	return p
}

func (w *walker) slot(x *shown, name string) {
	for _, i := range x.slotNodes(name) {
		w.visit(x.inside(), i)
	}
}

func (x *shown) slotNodes(name string) []int {
	slot, ok := x.widget.Slot(name)
	if !ok {
		return nil
	}
	for _, f := range x.node.slots {
		if f.id == slot.ID {
			return f.nodes
		}
	}
	return nil
}

func (w *walker) match(x *shown) {
	cases, _ := x.val("cases").(pxl.List)
	branches := x.slotNodes("branches")
	value := x.val("value")
	for i, c := range cases {
		if i < len(branches) && sameValue(c, value) {
			w.visit(x.inside(), branches[i])
			return
		}
	}
	w.slot(x, "otherwise")
}

// fill shows what the instance put in a slot of its component, in the scope
// of the instance.
func (w *walker) fill(x *shown) {
	if x.fills != nil {
		name := x.str("name")
		k := slices.IndexFunc(x.fills.model.slots, func(d slotModel) bool { return d.name == name })
		for _, f := range x.fills.node.slots {
			if k < 0 || int(f.id) != k || len(f.nodes) == 0 {
				continue
			}
			p := x.fills.at
			p.path = x.id
			for _, i := range f.nodes {
				w.visit(p, i)
			}
			return
		}
	}
	w.slot(x, "fallback")
}

func (w *walker) dataScope(x *shown) {
	status, empty := "", false
	if x.has("status") {
		status = x.enum("status")
	}
	if name := x.str("source"); name != "" {
		source, _ := valueAt(x.env.dataRoot(), []string{name}).(pxl.Map)
		if status == "" {
			status, _ = source["status"].(string)
		}
		switch v := source["value"].(type) {
		case nil:
			empty = source != nil
		case pxl.List:
			empty = len(v) == 0
		case pxl.Map:
			empty = len(v) == 0
		}
	}
	if given, ok := x.val("isEmpty").(bool); ok && x.has("isEmpty") {
		empty = given
	}
	switch {
	case status == "loading" || status == "error":
		w.slot(x, status)
	case empty:
		w.slot(x, "empty")
	default:
		w.slot(x, "success")
	}
}

// list shows a row for each item, or the slot of the list's status.
func (w *walker) list(x *shown) {
	items, _ := x.val("items").(pxl.List)
	status := x.enum("status")
	pending := status == "loading" || status == "error"
	// An endless list keeps its rows while it loads more.
	if pending && (x.widget.Type != "InfiniteList" || len(items) == 0) {
		w.slot(x, status)
		return
	}
	if len(items) == 0 {
		w.slot(x, "empty")
		return
	}
	template := x.slotNodes("item")
	if len(template) == 0 {
		return
	}
	var hidden map[string]bool
	if p, ok := x.widget.Prop("items"); ok && x.env.readsSensitive(x.node.prop(p.ID)) {
		hidden = map[string]bool{"": true}
	}
	seen := map[string]bool{}
	for i, item := range items {
		p := x.inside()
		key, keyed := rowKey(item)
		if !keyed || seen[key] {
			key = strconv.Itoa(i)
			p.rows = short(p.rows + digest(item))
		}
		seen[key] = true
		p.path += "[" + key + "]"
		p.scope = p.path
		p.env = p.env.withSensitive("item", item, hidden).with("index", int64(i))
		w.visit(p, template[0])
	}
	if pending {
		w.slot(x, status)
	}
	if more := x.on("onEndReached"); len(more) > 0 && x.val("hasMore") == true {
		w.add(x, &element{option: x.tap("more", w.s.text(textMore), "onEndReached", nil)})
	}
}

// rowKey is what tells a row from the others, wherever it stands: the field
// `id` or `key` of an object.
func rowKey(item pxl.Value) (string, bool) {
	m, _ := item.(pxl.Map)
	for _, name := range []string{"id", "key"} {
		switch v := m[name].(type) {
		case string:
			if v != "" {
				return name + ":" + v, true
			}
		case int64:
			return name + ":" + strconv.FormatInt(v, 10), true
		}
	}
	return "", false
}

func digest(v pxl.Value) string {
	data, err := json.Marshal(jsonOf(v))
	if err != nil {
		return ""
	}
	return short(string(data))
}

// has reports whether the node sets a prop.
func (x *shown) has(name string) bool {
	p, ok := x.widget.Prop(name)
	return ok && x.node.prop(p.ID) != nil
}

// val is a prop's value, or its default, which bundles leave out.
func (x *shown) val(name string) pxl.Value {
	p, ok := x.widget.Prop(name)
	if !ok {
		return nil
	}
	if v := x.node.prop(p.ID); v != nil {
		return x.walker.eval(x.node, x.env, v)
	}
	if p.Default == "" {
		return nil
	}
	var v any
	if json.Unmarshal([]byte(p.Default), &v) != nil {
		return nil
	}
	if f, number := v.(float64); number && strings.HasPrefix(p.Type, "int") {
		return int64(f)
	}
	return v
}

func (x *shown) str(name string) string {
	text, _ := x.val(name).(string)
	return strings.TrimSpace(text)
}

// num is a whole number, 0 for none.
func (x *shown) num(name string) int {
	n, _ := x.val(name).(int64)
	return int(n)
}

// enum is the name of an enum's value: a literal is a permanent ID and what
// a binding gives a name.
func (x *shown) enum(name string) string {
	p, ok := x.widget.Prop(name)
	if !ok {
		return ""
	}
	return enumName(p.Type, x.val(name))
}

func enumName(typ string, v pxl.Value) string {
	id, isID := v.(int64)
	if !isID {
		text, _ := v.(string)
		return text
	}
	e, _ := registry.LookupEnum(strings.TrimSuffix(typ, "?"))
	for _, value := range e.Values {
		if int64(value.ID) == id {
			return value.Name
		}
	}
	return ""
}

// objects are the values of a prop that is a list of a registry type, each
// with its fields by name.
func (x *shown) objects(name string) []pxl.Map {
	p, ok := x.widget.Prop(name)
	if !ok {
		return nil
	}
	typ := strings.TrimSuffix(strings.TrimPrefix(strings.TrimSuffix(p.Type, "?"), "list<"), ">")
	v := x.node.prop(p.ID)
	var out []pxl.Map
	if v != nil && len(v.items) > 0 {
		for _, item := range v.items {
			if m := x.object(typ, item); m != nil {
				out = append(out, m)
			}
		}
		return out
	}
	list, _ := x.val(name).(pxl.List)
	for _, item := range list {
		if m, ok := item.(pxl.Map); ok {
			out = append(out, m)
		}
	}
	return out
}

// object is a value of a registry type. One written in the document names
// its fields by their permanent IDs.
func (x *shown) object(typ string, v *valueModel) pxl.Map {
	if v == nil {
		return nil
	}
	if len(v.entries) == 0 {
		m, _ := x.walker.eval(x.node, x.env, v).(pxl.Map)
		return m
	}
	t, _ := registry.LookupValueType(typ)
	out := pxl.Map{}
	for _, e := range v.entries {
		name, inner := e.name, ""
		for _, f := range t.Fields {
			if f.ID == e.id {
				name, inner = f.Name, strings.TrimSuffix(f.Type, "?")
			}
		}
		if element, list := strings.CutPrefix(inner, "list<"); list && e.value != nil && len(e.value.items) > 0 {
			var items pxl.List
			for _, item := range e.value.items {
				if m := x.object(strings.TrimSuffix(element, ">"), item); m != nil {
					items = append(items, m)
				} else {
					items = append(items, x.walker.eval(x.node, x.env, item))
				}
			}
			out[name] = items
			continue
		}
		out[name] = x.walker.eval(x.node, x.env, e.value)
	}
	return out
}

func field(m pxl.Map, name string) string {
	text, _ := m[name].(string)
	return strings.TrimSpace(text)
}

// replacement is the text the channel's settings put in the place of a
// widget that cannot be chosen (CHN-006).
func (x *shown) replacement() string {
	if c := x.node.channel; c != nil {
		if text := x.walker.text(x.node, x.env, c.text); text != "" {
			return text
		}
		return x.walker.text(x.node, x.env, c.label)
	}
	return ""
}

// ownLabel is the channel's label of an element that can be chosen or
// filled in.
func (x *shown) ownLabel() string {
	if c := x.node.channel; c != nil {
		if label := x.walker.text(x.node, x.env, c.label); label != "" {
			return label
		}
		return x.walker.text(x.node, x.env, c.text)
	}
	return ""
}

// spoken is the accessibility label.
func (x *shown) spoken() string { return x.walker.text(x.node, x.env, x.node.label) }

// on are the handlers of an event.
func (x *shown) on(event string) []*handlerModel {
	e, ok := x.widget.Event(event)
	if !ok {
		return nil
	}
	return handlersOf(x.node, e.ID)
}

// firstOf is the first event of those named that has a handler.
func (x *shown) firstOf(events ...string) string {
	for _, e := range events {
		if len(x.on(e)) > 0 {
			return e
		}
	}
	return ""
}

// fire runs an event's handlers with the payload a device sends. A handler
// that opened another page or asked something ends it: what follows belongs
// to a page that is no longer shown.
func (x *shown) fire(ctx context.Context, event string, payload pxl.Value, sensitive bool) {
	s := x.walker.s
	for _, h := range x.on(event) {
		if s.top() != x.walker.page || s.asked() != nil {
			return
		}
		s.runner.fire(ctx, h, x.env, payload, sensitive)
	}
}

// tap is an option that fires an event.
func (x *shown) tap(key, label, event string, payload pxl.Value) *option {
	return &option{key: key, label: label, handlers: x.on(event), do: func(ctx context.Context) {
		x.fire(ctx, event, payload, false)
	}}
}

// held is the value a widget keeps itself, as on a device: what the person
// chose, until its prop says something else than it did then.
func (x *shown) held(prop string) string {
	return x.walker.at.held(short(x.id), prop)
}

func (x *shown) hold(prop, value string) {
	if !x.node.masked {
		x.walker.at.hold(short(x.id), prop, value)
	}
}

// inner reads slots apart: their texts, for a label, and everything that
// can be chosen or filled in, which stays an element of its own.
func (w *walker) inner(x *shown, slots ...string) (texts []string, rest []*element) {
	sub := &walker{s: w.s, page: w.page, at: w.at}
	for _, name := range slots {
		sub.slot(x, name)
	}
	for _, e := range sub.out {
		switch {
		case e.title != "":
			texts = append(texts, e.title)
		case e.text != nil:
			for _, b := range e.text {
				texts = append(texts, b.Text)
			}
		default:
			rest = append(rest, e)
		}
	}
	w.tabs = w.tabs || sub.tabs
	return texts, rest
}

func blocks(kind screen.BlockKind, texts ...string) []screen.Block {
	var out []screen.Block
	for _, t := range texts {
		if t = strings.TrimSpace(t); t != "" {
			out = append(out, screen.Block{Kind: kind, Text: t})
		}
	}
	return out
}

// adoptLabels gives a choice without a label the text beside it: a checkbox
// and its text are two widgets in one row.
func adoptLabels(in []*element) []*element {
	var out []*element
	beside := func(c, t *element) bool {
		return len(t.text) == 1 && strings.HasPrefix(t.id, c.parent+"/")
	}
	for i := 0; i < len(in); i++ {
		e := in[i]
		out = append(out, e)
		if e.choice == nil || e.choice.label != "" {
			continue
		}
		switch before := len(out) - 2; {
		case i+1 < len(in) && beside(e, in[i+1]):
			e.choice.label = in[i+1].text[0].Text
			i++
		case before >= 0 && beside(e, out[before]):
			e.choice.label = out[before].text[0].Text
			out = append(out[:before], e)
		}
	}
	return out
}

// joinChoices makes one question of the fragments of a group that follow
// each other.
func joinChoices(in []*element) []*element {
	var out []*element
	for _, e := range in {
		if e.choice == nil || e.choice.group == "" {
			out = append(out, e)
			continue
		}
		e.choice.options[0].label, e.choice.label = e.choice.label, ""
		if n := len(out); n > 0 && out[n-1].choice != nil && out[n-1].choice.group == e.choice.group {
			out[n-1].choice.options = append(out[n-1].choice.options, e.choice.options...)
			continue
		}
		out = append(out, e)
	}
	return out
}
