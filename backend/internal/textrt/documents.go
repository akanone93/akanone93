// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"slices"

	"github.com/nightCode42/plux3/backend/internal/bundle"
	"github.com/nightCode42/plux3/backend/internal/bundle/fbs"
	"github.com/nightCode42/plux3/backend/internal/pxl"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/schema/registry"
)

// readApp reads the app bundle, and gives the types its plugins may name
// and the size of the model.
func readApp(b *bundle.Bundle, settings *fbs.ChannelSettings, environment string, set limits.Set) (*appModel, map[string]pxl.TypeSpec, int64, error) {
	m := b.Meta
	a := &appModel{
		ownerModel:    ownerModel{id: idOf(m.Id(nil)), name: string(m.Name()), limits: pxlLimits(set, m)},
		defaultLocale: string(m.DefaultLocale()), entryRoute: string(m.EntryRoute()), calendar: "gregorian",
		flags: pxl.Map{}, experiments: pxl.Map{}, env: pxl.Map{}, arms: map[string]map[string]pxl.Map{},
	}
	if a.defaultLocale == "" {
		a.defaultLocale = fallbackLocale
	}
	for i := range m.SupportedLocalesLength() {
		a.locales = append(a.locales, string(m.SupportedLocales(i)))
	}
	if l := m.Localisation(nil); l != nil && len(l.Calendar()) > 0 {
		a.calendar = string(l.Calendar())
	}
	a.tabs = map[string]string{}
	for _, shell := range items(m.ShellsLength(), m.Shells) {
		for _, tab := range items(shell.TabsLength(), shell.Tabs) {
			a.tabs[string(tab.Key())] = string(tab.InitialRoute())
		}
	}
	d, declared := newDecoder(b, &a.ownerModel, nil)
	d.readOwner()
	t := d.table()
	t.appRoots(a, environment)
	a.channel = t.appChannel(settings)
	return a, declared, d.size, d.err
}

// appRoots reads the constants every expression of the release can read.
func (t table) appRoots(a *appModel, environment string) {
	m := t.b.Meta
	for _, f := range items(m.FlagsLength(), m.Flags) {
		a.flags[string(f.Name())] = t.constant(f.Default(nil))
	}
	for _, e := range items(m.ExperimentsLength(), m.Experiments) {
		key := string(e.Key())
		a.experiments[key] = string(e.Control())
		for _, p := range items(e.PropsLength(), e.Props) {
			a.experiments[key+"."+string(p.Name())] = t.constant(p.Value(nil))
		}
		a.arms[key] = t.arms(e)
	}
	s := t.schemas()
	if s == nil {
		return
	}
	a.user = t.params(s.UserContextLength(), s.UserContext)
	for _, v := range items(s.VariablesLength(), s.Variables) {
		// A variable without a value here is null: another environment's
		// value is never used (GOV-010).
		a.env[t.str(v.Name())] = nil
		for _, ev := range items(v.EnvironmentValuesLength(), v.EnvironmentValues) {
			if t.str(ev.Environment()) == environment {
				a.env[t.str(v.Name())] = t.constant(ev.Value(nil))
			}
		}
	}
}

// constant reads a value that must be a literal.
func (t table) constant(v *fbs.Value) pxl.Value {
	m := t.value(v)
	if !m.isLiteral() {
		t.fail("a constant is an expression")
	}
	return m.value()
}

func (t table) appChannel(s *fbs.ChannelSettings) *appChannelModel {
	c := alloc[appChannelModel](t.decoder)
	if s == nil {
		return c
	}
	c.title, c.more, c.back, c.home = t.value(s.Title(nil)), t.value(s.MoreLabel(nil)), t.value(s.BackLabel(nil)), t.value(s.HomeLabel(nil))
	c.userData, c.slowCall = s.UserData(), s.SlowCall()
	c.consent, c.handoff, c.textOnly = s.Consent(), s.Handoff(), s.TextOnly()
	c.appLink = string(s.AppLink())
	for _, e := range items(s.HomeMenuLength(), s.HomeMenu) {
		c.menu = append(c.menu, menuEntryModel{plugin: idOf(e.Plugin(nil)), page: idOf(e.Page(nil)), label: t.value(e.Label(nil))})
	}
	for _, l := range items(s.RiskLimitsLength(), s.RiskLimits) {
		c.riskLimits = append(c.riskLimits, riskLimitModel{
			source: string(l.DataSource()), operation: string(l.Operation()), currency: string(l.Currency()),
			maxAmount: string(l.MaxAmount()), maxUnverifiedSIM: string(l.MaxAmountUnverifiedSim()),
			perDay: l.PerDay(), inAppApproval: l.InAppApproval(),
		})
	}
	return c
}

// readPlugin reads a plugin that is enabled on the channel.
func readPlugin(b *bundle.Bundle, key string, settings *fbs.ChannelSettings, app *appModel, shared map[string]pxl.TypeSpec) (*pluginModel, int64, error) {
	m := b.Meta
	p := &pluginModel{
		ownerModel: ownerModel{key: key, id: idOf(m.Id(nil)), name: string(m.Name()), limits: app.limits},
		app:        app, byPage: map[string]*pageModel{}, templates: map[string]*templateModel{},
	}
	d, _ := newDecoder(b, &p.ownerModel, shared)
	d.readOwner()
	t := d.table()
	for _, s := range b.Sections {
		if s.Kind == bundle.SectionPage {
			pg := d.page(fbs.GetRootAsPage(s.Data, 0), p)
			p.pages = append(p.pages, pg)
			p.byPage[pg.id] = pg
		}
	}
	if c := m.Capabilities(nil); c != nil {
		for _, f := range items(c.FunctionsLength(), c.Functions) {
			p.functions = append(p.functions, functionModel{
				function: string(f.Function()), alias: string(f.Alias()), version: f.Version(), attested: f.RequiresAttestation(), sca: f.RequiresSca(),
			})
		}
		for i := range c.MessagingLength() {
			p.messaging = append(p.messaging, string(c.Messaging(i)))
		}
		for i := range c.NetworkDomainsLength() {
			p.domains = append(p.domains, string(c.NetworkDomains(i)))
		}
	}
	for _, s := range items(m.SmsTemplatesLength(), m.SmsTemplates) {
		k := string(s.Key())
		p.templates[k] = &templateModel{id: idOf(s.Id(nil)), key: k, params: t.params(s.ParamsLength(), s.Params), text: t.value(s.Text(nil))}
	}
	p.entry = p.byPage[idOf(m.EntryPage(nil))]
	if settings != nil {
		p.label = t.value(settings.Label(nil))
		if e := idOf(settings.EntryPage(nil)); e != "" {
			p.entry = p.byPage[e]
		}
	}
	return p, d.size, d.err
}

// readOwner reads the documents an app and a plugin both have. Graphs are
// made before anything refers to them.
func (d *decoder) readOwner() {
	o, t := d.owner, d.table()
	o.components, o.graphs = map[string]*componentModel{}, map[string]*graphModel{}
	o.catalogues = d.readCatalogues()
	if s, ok := d.single(bundle.SectionActions); ok {
		a := fbs.GetRootAsActions(s.Data, 0)
		for _, g := range items(a.GraphsLength(), a.Graphs) {
			m := t.graph(g)
			o.graphs[m.id] = m
		}
	}
	if s := d.schemas(); s != nil {
		o.state = t.state(s.StateLength(), s.State)
		o.sources = t.sources(s.DataSourcesLength(), s.DataSources)
		o.collections = t.collections(s.CollectionsLength(), s.Collections)
		o.sensitiveFields = t.sensitiveFields(s)
	}
	o.triggers = t.triggers(d.b.Meta.TriggersLength(), d.b.Meta.Triggers)
	for _, s := range d.b.Sections {
		if s.Kind == bundle.SectionComponent {
			c := d.component(fbs.GetRootAsComponent(s.Data, 0))
			o.components[c.id] = c
		}
	}
}

func (d *decoder) page(p *fbs.Page, owner *pluginModel) *pageModel {
	t := table{decoder: d, strings: d.stringTable(p.StringsLength(), p.Strings)}
	m := alloc[pageModel](d)
	m.plugin, m.id, m.key, m.route = owner, idOf(p.Id(nil)), t.str(p.Key()), t.str(p.Route())
	m.title = t.value(p.Title(nil))
	m.params = t.params(p.ParamsLength(), p.Params)
	m.state = t.state(p.StateLength(), p.State)
	m.sources = t.sources(p.DataSourcesLength(), p.DataSources)
	m.forms = t.forms(p.FormsLength(), p.Forms)
	m.lifecycle = t.handlers(p.LifecycleLength(), p.Lifecycle)
	m.triggers = t.triggers(p.TriggersLength(), p.Triggers)
	for _, g := range items(p.GuardsLength(), p.Guards) {
		m.guards = append(m.guards, t.graphRef(g))
	}
	m.result, m.secure, m.assurance = t.str(p.Result()), p.Secure(), p.RequiresAssurance()
	m.nodes = t.nodes(p.NodesLength(), p.Nodes)
	for _, c := range items(p.ChannelsLength(), p.Channels) {
		if c.Channel() == fbs.TextChannelUssd {
			m.excluded, m.only = c.Exclude(), c.Only()
			if title := t.value(c.Title(nil)); title != nil {
				m.title = title
			}
		}
	}
	return m
}

func (d *decoder) component(c *fbs.Component) *componentModel {
	t := table{decoder: d, strings: d.stringTable(c.StringsLength(), c.Strings)}
	m := alloc[componentModel](d)
	m.owner, m.id, m.key, m.version = d.owner, idOf(c.Id(nil)), t.str(c.Key()), c.Version()
	m.props = t.params(c.PropsLength(), c.Props)
	for _, s := range items(c.SlotsLength(), c.Slots) {
		m.slots = append(m.slots, slotModel{name: t.str(s.Name()), required: s.Required(), multiple: s.Multiple()})
	}
	for _, e := range items(c.EventsLength(), c.Events) {
		m.events = append(m.events, t.str(e.Name()))
	}
	m.state = t.state(c.StateLength(), c.State)
	m.forms = t.forms(c.FormsLength(), c.Forms)
	m.nodes = t.nodes(c.NodesLength(), c.Nodes)
	return m
}

func (t table) nodes(n int, get func(*fbs.Node, int) bool) []*nodeModel {
	out := make([]*nodeModel, 0, n)
	for _, x := range items(n, get) {
		out = append(out, t.node(x, n))
	}
	return out
}

func (t table) node(n *fbs.Node, count int) *nodeModel {
	m := alloc[nodeModel](t.decoder)
	m.id, m.widget, m.component = idOf(n.Id(nil)), n.Widget(), idOf(n.Component(nil))
	m.nativeSlot, m.testID = t.str(n.NativeSlot()), t.str(n.TestId())
	m.props = t.props(n.PropsLength(), n.Props)
	m.handlers = t.handlers(n.HandlersLength(), n.Handlers)
	m.markPersonalEvents()
	for i := range n.ChildrenLength() {
		m.children = append(m.children, t.nodeRef(n.Children(i), count))
	}
	for _, s := range items(n.SlotsLength(), n.Slots) {
		fill := slotFillModel{id: s.Id()}
		for i := range s.NodesLength() {
			fill.nodes = append(fill.nodes, t.nodeRef(s.Nodes(i), count))
		}
		m.slots = append(m.slots, fill)
	}
	m.visible = t.value(n.Visible(nil))
	if s := n.Semantics(nil); s != nil {
		m.label, m.hint = t.value(s.Label(nil)), t.value(s.Hint(nil))
	}
	m.masked = n.Hints()&byte(fbs.NodeHintsMasked) != 0
	if v := n.Variant(nil); v != nil {
		m.experiment = t.str(v.Experiment())
		for _, a := range items(v.ArmsLength(), v.Arms) {
			m.arms = append(m.arms, armModel{name: t.str(a.Name()), node: t.nodeRef(a.Node(), count)})
		}
	}
	for _, c := range items(n.ChannelsLength(), n.Channels) {
		if c.Channel() == fbs.TextChannelUssd {
			m.channel = &nodeChannelModel{
				hide: c.Hide(), label: t.value(c.Label(nil)), text: t.value(c.Text(nil)), alternative: t.nodeRef(c.Alternative(), count),
			}
		}
	}
	return m
}

// markPersonalEvents marks the graphs that a widget starts with a value whose
// descriptor keeps it out of every record.
func (n *nodeModel) markPersonalEvents() {
	w := widgetsByID()[n.widget]
	if w == nil {
		return
	}
	for _, h := range n.handlers {
		if h.graph != nil && slices.ContainsFunc(w.Events, func(e registry.Event) bool { return e.ID == h.event && e.Sensitive }) {
			h.graph.personalEvent = true
		}
	}
}

// nodeRef checks the index of a node in its section.
func (t table) nodeRef(i uint32, count int) int {
	if int(i) >= count {
		t.fail("node %d is outside its section", i)
		return 0
	}
	return int(i)
}

func (t table) props(n int, get func(*fbs.Prop, int) bool) []propModel {
	out := make([]propModel, 0, n)
	for _, p := range items(n, get) {
		out = append(out, propModel{id: p.Id(), value: t.value(p.Value(nil))})
	}
	return out
}

func (t table) handlers(n int, get func(*fbs.Handler, int) bool) []*handlerModel {
	out := make([]*handlerModel, 0, n)
	for _, h := range items(n, get) {
		out = append(out, t.handler(h))
	}
	return out
}

func (t table) handler(h *fbs.Handler) *handlerModel {
	if h == nil {
		return nil
	}
	m := alloc[handlerModel](t.decoder)
	m.event, m.graph = h.Event(), t.graphRef(h.Graph(nil))
	m.concurrency, m.interval, m.detached = h.Concurrency(), millis(h.IntervalMs()), h.Detached()
	return m
}

func (t table) triggers(n int, get func(*fbs.Trigger, int) bool) []*triggerModel {
	out := make([]*triggerModel, 0, n)
	for _, x := range items(n, get) {
		m := alloc[triggerModel](t.decoder)
		m.kind, m.name, m.interval, m.repeat = x.Kind(), string(x.Name()), millis(x.IntervalMs()), x.Repeat()
		m.handler = t.handler(x.Handler(nil))
		out = append(out, m)
	}
	return out
}

// graphRef finds the graph a document runs.
func (t table) graphRef(u *fbs.Uuid) *graphModel {
	id := idOf(u)
	if id == "" {
		return nil
	}
	g, ok := t.owner.graphs[id]
	if !ok {
		t.fail("no action graph %s", id)
	}
	return g
}

func (t table) graph(g *fbs.Graph) *graphModel {
	m := alloc[graphModel](t.decoder)
	m.owner, m.id, m.key, m.page = t.owner, idOf(g.Id(nil)), t.str(g.Key()), idOf(g.Page(nil))
	m.exported, m.output = g.Exported(), t.str(g.Output())
	m.inputs = t.params(g.InputsLength(), g.Inputs)
	m.state = t.state(g.StateLength(), g.State)
	for _, s := range items(g.StepsLength(), g.Steps) {
		m.steps = append(m.steps, t.step(s, g.StepsLength()))
	}
	return m
}

func (t table) step(s *fbs.Step, count int) *stepModel {
	m := alloc[stepModel](t.decoder)
	m.id, m.action, m.timeout = t.str(s.Id()), s.Action(), millis(s.TimeoutMs())
	m.input = t.props(s.InputLength(), s.Input)
	m.next, m.onSuccess, m.onError = t.stepRef(s.Next(), count), t.stepRef(s.OnSuccess(), count), t.stepRef(s.OnError(), count)
	for _, b := range items(s.BranchesLength(), s.Branches) {
		m.branches = append(m.branches, branchModel{name: t.str(b.Name()), step: t.stepRef(b.Step(), count)})
	}
	if r := s.Retry(nil); r != nil {
		m.retry = &retryModel{count: r.Count(), backoff: millis(r.BackoffMs()), maxBackoff: millis(r.MaxBackoffMs()), jitter: r.Jitter()}
		for i := range r.OnLength() {
			m.retry.on = append(m.retry.on, r.On(i))
		}
	}
	for i := range s.RedactLength() {
		m.redact = append(m.redact, s.Redact(i))
	}
	for _, c := range items(s.ChannelsLength(), s.Channels) {
		if c.Channel() != fbs.TextChannelUssd {
			continue
		}
		m.channel = &stepChannelModel{hide: c.Hide(), action: c.Action(), input: t.props(c.InputLength(), c.Input)}
		for i := range c.RedactLength() {
			m.channel.redact = append(m.channel.redact, c.Redact(i))
		}
	}
	return m
}

// stepRef checks the index of a step in its graph; -1 is none.
func (t table) stepRef(i int32, count int) int {
	if i < -1 || int(i) >= count {
		t.fail("step %d is outside its graph", i)
		return -1
	}
	return int(i)
}

func (t table) params(n int, get func(*fbs.Param, int) bool) []*paramModel {
	out := make([]*paramModel, 0, n)
	for _, p := range items(n, get) {
		m := alloc[paramModel](t.decoder)
		m.id, m.name, m.typ = idOf(p.Id(nil)), t.str(p.Name()), t.typ(p.Type())
		m.required, m.sensitive, m.def = p.Required(), p.Sensitive(), t.value(p.Default(nil))
		out = append(out, m)
	}
	return out
}

func (t table) state(n int, get func(*fbs.StateEntry, int) bool) []*stateModel {
	out := make([]*stateModel, 0, n)
	for _, e := range items(n, get) {
		m := alloc[stateModel](t.decoder)
		m.id, m.name, m.typ = idOf(e.Id(nil)), t.str(e.Name()), t.typ(e.Type())
		m.def, m.computed = t.value(e.Default(nil)), t.program(e.Computed())
		m.persistence, m.sensitive, m.exposed = e.Persistence(), e.Sensitive(), e.Exposed()
		m.fingerprint = t.str(e.Fingerprint())
		out = append(out, m)
	}
	return out
}

func (t table) sources(n int, get func(*fbs.DataSource, int) bool) []*sourceModel {
	out := make([]*sourceModel, 0, n)
	for _, s := range items(n, get) {
		m := alloc[sourceModel](t.decoder)
		m.id, m.name, m.kind, m.typ = idOf(s.Id(nil)), t.str(s.Name()), s.Kind(), t.typ(s.Type())
		m.config = t.value(s.Config(nil))
		out = append(out, m)
	}
	return out
}

func (t table) forms(n int, get func(*fbs.Form, int) bool) []*formModel {
	out := make([]*formModel, 0, n)
	for _, f := range items(n, get) {
		m := alloc[formModel](t.decoder)
		m.id, m.name = idOf(f.Id(nil)), t.str(f.Name())
		for _, x := range items(f.FieldsLength(), f.Fields) {
			field := alloc[fieldModel](t.decoder)
			field.name, field.typ, field.sensitive = t.str(x.Name()), t.typ(x.Type()), x.Sensitive()
			field.initial = t.value(x.Initial(nil))
			for _, v := range items(x.ValidatorsLength(), x.Validators) {
				field.validators = append(field.validators, t.validator(v))
			}
			m.fields = append(m.fields, field)
		}
		out = append(out, m)
	}
	return out
}

func (t table) validator(v *fbs.FormValidator) *validatorModel {
	m := alloc[validatorModel](t.decoder)
	m.kind, m.message, m.translated = v.Kind(), t.str(v.Message()), t.value(v.MessageRef(nil))
	m.min, m.max = t.value(v.Min(nil)), t.value(v.Max(nil))
	m.pattern, m.region = t.str(v.Pattern()), t.str(v.Region())
	m.maxScale, m.maxIntDigits = int(v.MaxScale()), int(v.MaxIntegerDigits())
	m.rule, m.graph, m.debounce = t.program(v.Rule()), t.graphRef(v.Graph(nil)), millis(v.DebounceMs())
	return m
}
