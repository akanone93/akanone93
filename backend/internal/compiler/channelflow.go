// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package compiler

import (
	"cmp"
	"encoding/json"
	"maps"
	"regexp"
	"slices"
	"strconv"
	"strings"
	"unicode/utf16"

	"github.com/nightCode42/plux3/backend/internal/bundle/fbs"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/schema/registry"
)

// ChannelReport says what one plugin reaches on a text channel and what the
// channel cannot run there (CHN-005).
type ChannelReport struct {
	Channel string
	Plugin  string
	// Pages are the keys of the reached pages, sorted.
	Pages []string
	// Blocked are the reached elements the channel cannot run, sorted by
	// file and pointer.
	Blocked []BlockedElement
}

// BlockedElement is a reached widget or action that a channel cannot run.
type BlockedElement struct {
	File, Pointer, NodeID, Element, Reason string
	// Flow holds the page keys from an entry point to the element.
	Flow []string
}

const (
	// controlLabelChars is the longest label of a control (USSD-015); the
	// registry has no limit key for it.
	controlLabelChars = 20
	// choicePrefix is the room a numbered line needs before its label: a
	// digit, a full stop and a space.
	choicePrefix = 3
	// shownFlow is the number of pages a message names.
	shownFlow = 5
)

// hasTextChannel reports whether the app or a plugin is on a text channel.
func hasTextChannel(p *schema.Project) bool {
	if a := p.App.Doc; a != nil && a.Channels != nil && a.Channels.Ussd != nil {
		return true
	}
	return slices.ContainsFunc(p.Plugins, func(pl schema.Plugin) bool {
		d := pl.Doc
		return d != nil && d.Channels != nil && d.Channels.Ussd != nil && d.Channels.Ussd.Enabled
	})
}

// fieldRef is a form field a node binds to.
type fieldRef struct{ form, field string }

// hiddenInput is an input the channel drops, with the field it fills.
type hiddenInput struct {
	n   *node
	ref fieldRef
}

type pageVisit struct {
	pg   *page
	flow []string
}

// flowWalker walks what a text channel can reach, breadth first over pages.
type flowWalker struct {
	u       *unit
	queue   []pageVisit
	queued  map[*page]bool
	comps   map[*component]bool
	graphs  map[*graph]bool
	seen    map[[2]string]bool // element diagnostics, by file and pointer
	reports map[*plugin]*ChannelReport
	// flow and pl are those of the page being walked; content is set when
	// the page shows something.
	flow    []string
	pl      *plugin
	content bool
	// shown, hidden and submitted are keyed by the file of the owner of a
	// form.
	shown     map[string]map[fieldRef]bool
	hidden    map[string][]hiddenInput
	submitted map[string]map[string]bool
	owners    map[string]owner
}

// channelFlow reports what the text channel cannot run on the flows it can
// reach (CHN-005, CHN-008, CHN-015). It needs the whole project, so it does
// nothing when only some documents are checked. What it reports is marked as
// its own (fromChannelFlow).
func channelFlow(u *unit) {
	if u.focus != nil {
		return
	}
	u.flowDiags.from = len(u.diags)
	defer func() { u.flowDiags.to = len(u.diags) }()
	app := u.project.App.Doc
	var settings *schema.AppChannel
	if app.Channels != nil {
		settings = app.Channels.Ussd
	}
	w := &flowWalker{
		u: u, queued: map[*page]bool{}, comps: map[*component]bool{}, graphs: map[*graph]bool{},
		seen: map[[2]string]bool{}, reports: map[*plugin]*ChannelReport{},
		shown: map[string]map[fieldRef]bool{}, hidden: map[string][]hiddenInput{}, submitted: map[string]map[string]bool{},
		owners: map[string]owner{},
	}
	var on []*plugin
	for _, pl := range u.plugins {
		if !pluginOnUSSD(pl) {
			continue
		}
		on = append(on, pl)
		w.reports[pl] = &ChannelReport{Channel: registry.ChannelUSSD, Plugin: pl.key}
		if settings == nil {
			u.report(plxerr.ChannelNotPublishable, pl.file, "/channels/ussd/enabled",
				"the plugin is on USSD and the app is not; add the app's channels.ussd settings, or disable the plugin's")
		}
	}
	u.checkChannelLabels(settings)
	w.entries(on, settings)
	w.drain()
	w.triggers(on)
	w.drain()
	// Every other page that is not excluded can be opened by a sub-code or
	// another plugin.
	for _, pl := range on {
		for _, pg := range pl.pages {
			w.enqueue(pg, nil)
			w.drain()
		}
	}
	w.checkHiddenInputs()
	w.checkSensitiveForms()
	for _, pl := range on {
		r := w.reports[pl]
		slices.Sort(r.Pages)
		slices.SortFunc(r.Blocked, func(a, b BlockedElement) int {
			return cmp.Or(cmp.Compare(a.File, b.File), cmp.Compare(a.Pointer, b.Pointer))
		})
		u.channelReports = append(u.channelReports, *r)
	}
}

// entries enqueues the pages a person can start at, first, so that flows start
// there too.
func (w *flowWalker) entries(on []*plugin, settings *schema.AppChannel) {
	for _, pl := range on {
		id := pl.doc.Channels.Ussd.EntryPage
		if id == "" {
			id = pl.doc.EntryPage
		}
		if pg := w.u.pages[id]; pg != nil && pg.plugin == pl {
			w.enqueue(pg, nil)
		}
	}
	if settings != nil {
		for _, m := range settings.HomeMenu {
			if r := w.u.routes[m.Route]; r != nil && r.page != nil {
				w.enqueue(r.page, nil)
			}
		}
	}
}

// triggers walks the graphs that run by themselves on a plugin's entry page.
func (w *flowWalker) triggers(on []*plugin) {
	for _, pl := range on {
		w.pl, w.flow = pl, nil
		if pg := w.u.pages[pl.doc.EntryPage]; pg != nil && !pageExcluded(pg) {
			w.flow = []string{pg.doc.Key}
		}
		for _, tr := range pl.triggers {
			w.graph(tr.graph)
		}
	}
}

// fromChannelFlow reports whether the i-th diagnostic of the unit is one
// channelFlow reported; the stages after it only add more.
func (u *unit) fromChannelFlow(i int) bool {
	return u.flowDiags.from <= i && i < u.flowDiags.to
}

// enqueue adds a page the channel opens from the flow.
func (w *flowWalker) enqueue(pg *page, flow []string) {
	if w.queued[pg] || pageExcluded(pg) || w.reports[pg.plugin] == nil {
		return
	}
	w.queued[pg] = true
	w.queue = append(w.queue, pageVisit{pg: pg, flow: append(slices.Clip(flow), pg.doc.Key)})
}

func (w *flowWalker) drain() {
	for len(w.queue) > 0 {
		v := w.queue[0]
		w.queue = w.queue[1:]
		w.page(v)
	}
}

func (w *flowWalker) page(v pageVisit) {
	pg := v.pg
	w.pl, w.flow, w.content = pg.plugin, v.flow, false
	r := w.reports[pg.plugin]
	r.Pages = append(r.Pages, pg.doc.Key)
	for _, s := range pg.doc.DataSources {
		if s.Kind == schema.DataSourceKindDatabase {
			w.storage(pg.file, "/dataSources", "data source "+strconv.Quote(s.Name))
		}
	}
	if pg.root != nil {
		w.node(pg.root)
	}
	// Components walked for an earlier page do not set content again.
	content := w.content || pg.root != nil && w.hasContent(pg.root)
	for _, name := range sortedKeys(pg.graphs) {
		w.graph(pg.graphs[name])
	}
	for _, g := range pg.guards {
		w.graph(g)
		w.redirects(g)
	}
	for _, tr := range pg.triggers {
		w.graph(tr.graph)
	}
	if !content {
		w.u.report(plxerr.ChannelPageInvalid, pg.file, "/root",
			"the page shows nothing on USSD: it has no text, choice or input; give it an alternative, or exclude it from the channel")
	}
}

// hasContent reports whether a subtree shows a text, a choice or an input on
// the channel.
func (w *flowWalker) hasContent(n *node) bool {
	if hiddenOnChannel(n) {
		return false
	}
	if n.alternative != nil {
		return w.hasContent(n.alternative)
	}
	if ch := n.channel; ch != nil && (ch.label != nil || ch.text != nil) {
		return true
	}
	if n.widget != nil {
		if c := n.widget.On(registry.ChannelUSSD); c.Mapping != "" || c.Class == registry.ClassBlocked {
			return true // a blocked element has its own diagnostic
		}
	}
	if n.target != nil && n.target.root != nil && w.hasContent(n.target.root) {
		return true
	}
	return slices.ContainsFunc(subnodes(n), w.hasContent)
}

// subnodes lists the children and slot nodes of a node.
func subnodes(n *node) []*node {
	out := slices.Clone(n.children)
	for _, sf := range n.slots {
		out = append(out, sf.nodes...)
	}
	return out
}

func hiddenOnChannel(n *node) bool {
	return n.channel != nil && n.channel.hide ||
		n.visible != nil && n.visible.kind == fbs.ValueKindBool && n.visible.i == 0
}

// node walks a node the channel shows, unless it is hidden or replaced.
func (w *flowWalker) node(n *node) {
	if hiddenOnChannel(n) {
		w.drop(n)
		return
	}
	if n.alternative != nil {
		w.drop(n)
		w.node(n.alternative)
		return
	}
	silent := false
	if n.widget != nil {
		c := n.widget.On(registry.ChannelUSSD)
		if c.Class == registry.ClassBlocked {
			w.blocked(n.owner.file(), n.ptr, n.doc.ID, n.doc.Type, c.Reason)
			return
		}
		silent = c.Class == registry.ClassSilent
		if n.widget.Category == "input" {
			for _, ref := range fieldRefs(n) {
				set := w.shown[n.owner.file()]
				if set == nil {
					set = map[fieldRef]bool{}
					w.shown[n.owner.file()] = set
				}
				set[ref] = true
			}
		}
	}
	w.binding(n.owner, n.ptr, "widget "+n.doc.Type, nodeSource(n))
	if !silent {
		for _, name := range sortedKeys(n.graphs) {
			w.graph(n.graphs[name])
		}
	}
	if c := n.target; c != nil && !w.comps[c] && c.root != nil {
		w.comps[c] = true
		w.node(c.root)
	}
	for _, child := range subnodes(n) {
		w.node(child)
	}
}

// drop records the inputs of a subtree the channel does not show.
func (w *flowWalker) drop(n *node) {
	if n.widget != nil && n.widget.Category == "input" {
		for _, ref := range fieldRefs(n) {
			w.hidden[n.owner.file()] = append(w.hidden[n.owner.file()], hiddenInput{n, ref})
		}
	}
	for _, child := range subnodes(n) {
		w.drop(child)
	}
}

// nodeSource is a node's own document text, without its subtrees.
func nodeSource(n *node) string {
	d := *n.doc
	d.Children, d.Slots, d.Control, d.Variants = nil, nil, nil, nil
	if c := d.Channels; c != nil && c.Ussd != nil {
		ussd := *c.Ussd
		ussd.Alternative = nil
		d.Channels = &schema.NodeChannels{Ussd: &ussd}
	}
	b, err := json.Marshal(d)
	if err != nil {
		return ""
	}
	return string(b)
}

var formPath = regexp.MustCompile(`\b(?:page|component)\.([A-Za-z_]\w*)\.values\.([A-Za-z_]\w*)`)

// fieldRefs lists the form fields a node reads or writes.
func fieldRefs(n *node) []fieldRef {
	var out []fieldRef
	for _, m := range formPath.FindAllStringSubmatch(nodeSource(n), -1) {
		if ref := (fieldRef{m[1], m[2]}); !slices.Contains(out, ref) {
			out = append(out, ref)
		}
	}
	return out
}

// checkHiddenInputs reports a required field whose only inputs the channel
// drops while its form is submitted on it.
func (w *flowWalker) checkHiddenInputs() {
	for _, file := range slices.Sorted(maps.Keys(w.hidden)) {
		for _, h := range w.hidden[file] {
			if w.shown[file][h.ref] || !w.submitted[file][h.ref.form] || !requiredField(h.n.owner, h.ref) {
				continue
			}
			w.u.report(plxerr.ChannelPageInvalid, file, h.n.ptr,
				"the required field %q of form %q has no input on USSD, and the form is submitted there; show the input or give it an alternative", h.ref.field, h.ref.form)
		}
	}
}

// ownerForms returns the forms of a page or component.
func ownerForms(o owner) []schema.Form {
	if o.page != nil {
		return o.page.doc.Forms
	}
	return o.component.doc.Forms
}

// checkSensitiveForms reports a form that is submitted on the channel and
// asks for more than one sensitive value there. Each value arrives with a
// request of its own, and one that is sensitive is never kept until the next
// (USSD-021), so only the last can still be there when the form is sent.
func (w *flowWalker) checkSensitiveForms() {
	for _, file := range slices.Sorted(maps.Keys(w.submitted)) {
		for i, form := range ownerForms(w.owners[file]) {
			if !w.submitted[file][form.Name] {
				continue
			}
			var asked []string
			for _, f := range form.Fields {
				if f.Sensitive != nil && *f.Sensitive && w.shown[file][fieldRef{form.Name, f.Name}] {
					asked = append(asked, f.Name)
				}
			}
			if len(asked) > 1 {
				w.u.report(plxerr.ChannelPageInvalid, file, plxerr.Pointer("forms", strconv.Itoa(i)),
					"form %q asks for %d sensitive values on USSD (%s), which never keeps one until the next is typed; submit them in separate forms", form.Name, len(asked), strings.Join(asked, ", "))
			}
		}
	}
}

func requiredField(o owner, ref fieldRef) bool {
	f := formNamed(ownerForms(o), ref.form)
	return f != nil && slices.ContainsFunc(f.Fields, func(fd schema.FormField) bool {
		return fd.Name == ref.field && slices.ContainsFunc(fd.Validators, func(v schema.FormValidator) bool {
			return v.Kind == schema.FormValidatorKindRequired
		})
	})
}

// graph walks the steps reachable from the first one.
func (w *flowWalker) graph(g *graph) {
	if g == nil || w.graphs[g] || len(g.steps) == 0 {
		return
	}
	w.graphs[g] = true
	index := map[string]int{}
	for i, st := range g.steps {
		if _, dup := index[st.ID]; !dup {
			index[st.ID] = i
		}
	}
	seen := map[int]bool{}
	for queue := []int{0}; len(queue) > 0; {
		i := queue[0]
		queue = queue[1:]
		if seen[i] {
			continue
		}
		seen[i] = true
		st := g.steps[i]
		next := []string{st.Next}
		if s := stepSettings(st); s == nil || s.Hide == nil || !*s.Hide {
			next = append(next, st.OnSuccess, st.OnError)
			for _, name := range sortedKeys(st.Branches) {
				next = append(next, st.Branches[name])
			}
			w.step(g, i)
		}
		for _, id := range next {
			if j, ok := index[id]; ok {
				queue = append(queue, j)
			}
		}
	}
}

// step checks one step the channel runs, or its alternative.
func (w *flowWalker) step(g *graph, i int) {
	st := g.steps[i]
	ptr := g.ptr + plxerr.Pointer("steps", strconv.Itoa(i))
	action, input, at := st.Action, st.Input, ptr
	if s := stepSettings(st); s != nil && s.Alternative != nil {
		action, input, at = s.Alternative.Action, s.Alternative.Input, ptr+"/channels/ussd/alternative"
	}
	a, ok := registry.LookupAction(action)
	if !ok {
		if _, native := w.u.natives.actions[action]; !native {
			return // reported as an unknown action
		}
		a, _ = registry.LookupAction("callNative")
	}
	if c := a.On(registry.ChannelUSSD); c.Class == registry.ClassBlocked {
		w.blocked(g.file, at+"/action", st.ID, action, c.Reason)
		return
	}
	if dbActions[a.Name] {
		w.storage(g.file, at, "action "+a.Name)
	}
	if b, err := json.Marshal(input); err == nil {
		w.binding(graphOwner(g), at, "action "+a.Name, string(b))
	}
	switch a.Name {
	case "submitForm":
		w.submits(graphOwner(g), literalString(input["form"]))
	case "navigate", "openDialog", "openBottomSheet":
		if r := w.u.routes[literalString(input["route"])]; r != nil && r.page != nil {
			w.open(r.page, g.file, at+"/input/route")
		}
	case "callFlow":
		name := literalString(input["flow"])
		if g.plugin != nil || strings.Contains(name, "/") {
			if f, _ := w.u.flowRef(g.plugin, name); f != nil {
				w.graph(f)
			}
		}
	}
}

// submits notes that a step sends a form of its owner.
func (w *flowWalker) submits(o owner, form string) {
	if o.page == nil && o.component == nil {
		return // a flow has no forms
	}
	file := o.file()
	if w.submitted[file] == nil {
		w.submitted[file] = map[string]bool{}
		w.owners[file] = o
	}
	w.submitted[file][form] = true
}

func graphOwner(g *graph) owner { return owner{page: g.page, component: g.component} }

// open follows a navigation, or says that the channel cannot (CHN-008).
func (w *flowWalker) open(pg *page, file, ptr string) {
	if !pageExcluded(pg) && w.reports[pg.plugin] != nil {
		w.enqueue(pg, w.flow)
		return
	}
	if w.seen[[2]string{file, ptr}] {
		return
	}
	w.seen[[2]string{file, ptr}] = true
	d := plxerr.NewDiagnostic(plxerr.ChannelPageInvalid, plxerr.Location{File: file, Path: ptr},
		"page %q is not on USSD: a person who reaches it sees the \"available in the app\" screen", pg.doc.Key)
	d.Severity = plxerr.SeverityInfo
	w.u.diags = append(w.u.diags, d)
}

// redirects follows the pages a guard sends a person to.
func (w *flowWalker) redirects(g *graph) {
	for i, st := range g.steps {
		if st.Action != "stop" {
			continue
		}
		if pg := w.u.redirectTarget(st.Input["result"]); pg != nil {
			w.open(pg, g.file, g.ptr+plxerr.Pointer("steps", strconv.Itoa(i), "input", "result"))
		}
	}
}

// blocked reports a reached element the channel cannot run, once.
func (w *flowWalker) blocked(file, ptr, id, element, reason string) {
	if w.seen[[2]string{file, ptr}] {
		return
	}
	w.seen[[2]string{file, ptr}] = true
	if r := w.reports[w.pl]; r != nil {
		r.Blocked = append(r.Blocked, BlockedElement{File: file, Pointer: ptr, NodeID: id, Element: element, Reason: reason, Flow: slices.Clone(w.flow)})
	}
	shown := w.flow
	if len(shown) > shownFlow {
		shown = append(slices.Clone(shown[:shownFlow-1]), "…", shown[len(shown)-1])
	}
	d := plxerr.NewDiagnostic(plxerr.ChannelBlockedElement, plxerr.Location{File: file, Path: ptr},
		"%s is not available on USSD: %s Reached by %s. Hide it on USSD, or give it an alternative.", element, reason, strings.Join(shown, " → "))
	if w.u.opts.Mode == Development {
		d.Severity = plxerr.SeverityWarning
	}
	w.u.diags = append(w.u.diags, d)
}

var statePath = regexp.MustCompile(`\b(app|plugin|page|component)\.([A-Za-z_]\w*)`)

// binding reports source that reads device storage through a stored state
// entry.
func (w *flowWalker) binding(o owner, ptr, what, source string) {
	for _, m := range statePath.FindAllStringSubmatch(source, -1) {
		var entries []schema.StateEntry
		switch {
		case m[1] == "app":
			entries = w.u.project.App.Doc.State
		case m[1] == "plugin" && w.pl != nil:
			entries = w.pl.doc.State
		case m[1] == "page" && o.page != nil:
			entries = o.page.doc.State
		case m[1] == "component" && o.component != nil:
			entries = o.component.doc.State
		}
		if slices.ContainsFunc(entries, func(e schema.StateEntry) bool {
			return e.Name == m[2] && (e.Persistence == schema.PersistencePersisted || e.Persistence == schema.PersistenceSecure)
		}) {
			file := ""
			if o.page != nil || o.component != nil {
				file = o.file()
			} else if w.pl != nil {
				file = w.pl.file
			}
			w.storage(file, ptr, what)
			return
		}
	}
}

// storage reports a use of device storage while the app has chosen no store
// for text channels (CHN-015).
func (w *flowWalker) storage(file, ptr, what string) {
	c := w.u.project.App.Doc.Channels
	if c != nil && c.Ussd != nil && c.Ussd.UserData != "" || w.seen[[2]string{file, "store" + ptr}] {
		return
	}
	w.seen[[2]string{file, "store" + ptr}] = true
	w.u.report(plxerr.ChannelStoreModeMissing, file, ptr,
		"%s uses device storage on USSD; set the app's channels.ussd.userData", what)
}

// checkChannelLabels reports labels that do not fit the smallest screen of
// the channel, or the room of a control (USSD-016).
func (u *unit) checkChannelLabels(app *schema.AppChannel) {
	if app != nil {
		for i, m := range app.HomeMenu {
			u.checkLabel("app.json", plxerr.Pointer("channels", "ussd", "homeMenu", strconv.Itoa(i), "label"), m.Label, 0)
		}
		if k := app.Controls; k != nil {
			u.checkLabel("app.json", "/channels/ussd/controls/more", k.More, controlLabelChars)
			u.checkLabel("app.json", "/channels/ussd/controls/back", k.Back, controlLabelChars)
			u.checkLabel("app.json", "/channels/ussd/controls/home", k.Home, controlLabelChars)
		}
	}
	for _, pl := range u.plugins {
		if !pluginOnUSSD(pl) {
			continue
		}
		u.checkLabel(pl.file, "/channels/ussd/label", pl.doc.Channels.Ussd.Label, 0)
		for _, pg := range pl.pages {
			u.checkNodeLabels(pg.nodes)
		}
		for _, c := range pl.components {
			u.checkNodeLabels(c.nodes)
		}
	}
	for _, c := range u.shared {
		u.checkNodeLabels(c.nodes)
	}
}

func (u *unit) checkNodeLabels(nodes []*node) {
	for _, n := range nodes {
		u.checkNodeLabel(n)
	}
}

func (u *unit) checkNodeLabel(n *node) {
	if c := n.doc.Channels; c != nil && c.Ussd != nil && u.channelOn(n.owner.plugin()) {
		u.checkLabel(n.owner.file(), n.ptr+"/channels/ussd/label", c.Ussd.Label, 0)
	}
}

// checkLabel checks a literal or translated label in every language; a
// control has room characters, and a numbered line (room 0) a screen less
// its number. Bound labels and messages with arguments are known only when
// they are shown.
func (u *unit) checkLabel(file, ptr string, raw json.RawMessage, room int) {
	texts := map[string]string{} // by language; "" for a literal
	var literal string
	var ref struct {
		ID string `json:"$t"`
	}
	switch {
	case len(raw) == 0:
		return
	case json.Unmarshal(raw, &literal) == nil:
		texts[""] = literal
	case json.Unmarshal(raw, &ref) == nil && ref.ID != "":
		texts = u.messages(ref.ID)
		maps.DeleteFunc(texts, func(_, s string) bool { return strings.Contains(s, "{") })
	}
	for _, locale := range slices.Sorted(maps.Keys(texts)) {
		n, unicode := screenLength(texts[locale])
		limit := room
		if limit == 0 {
			key := limits.UssdScreenCharsGsm
			if unicode {
				key = limits.UssdScreenCharsUnicode
			}
			limit = int(u.opts.Limits.Get(key)) - choicePrefix
		}
		if n > limit {
			where := "the label"
			if locale != "" {
				where = "the " + locale + " label"
			}
			u.report(plxerr.ChannelLabelTooLong, file, ptr, "%s has %d characters on USSD and fits %d; shorten it", where, n, limit)
			return
		}
	}
}

const (
	gsmBasic     = "@£$¥èéùìòÇ\nØø\rÅåΔ_ΦΓΛΩΠΨΣΘΞÆæßÉ !\"#¤%&'()*+,-./0123456789:;<=>?¡ABCDEFGHIJKLMNOPQRSTUVWXYZÄÖÑÜ§¿abcdefghijklmnopqrstuvwxyzäöñüà"
	gsmExtension = "\f^{}\\[~]|€"
)

// screenLength is the room a text takes on a screen: GSM-7 septets, where an
// extension character takes two, or UTF-16 code units when the text needs
// UCS-2.
func screenLength(s string) (n int, unicode bool) {
	for _, r := range s {
		switch {
		case strings.ContainsRune(gsmExtension, r):
			n += 2
		case strings.ContainsRune(gsmBasic, r):
			n++
		default:
			return len(utf16.Encode([]rune(s))), true
		}
	}
	return n, false
}
