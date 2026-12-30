// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"slices"
	"time"

	"github.com/nightCode42/plux3/backend/internal/bundle/fbs"
	"github.com/nightCode42/plux3/backend/internal/pxl"
)

// The models are a release's documents as Go values: names and references
// are resolved, programs are decoded, and nothing refers to the bytes of the
// bundle any more. They are built once by Open and never change, so every
// session of the release shares them.

// ownerModel is what the app and a plugin have in common: the documents of
// one bundle.
type ownerModel struct {
	// key is the plugin's key, or empty for the app; id and name are the
	// document's.
	key, id, name string
	// types resolves the type expressions of the bundle.
	types *pxl.Env
	// state are the entries of the scope `app` or `plugin`.
	state    []*stateModel
	sources  []*sourceModel
	triggers []*triggerModel
	// components and graphs are found by their document ID.
	components map[string]*componentModel
	graphs     map[string]*graphModel
	// catalogues are the bundle's messages by locale tag.
	catalogues map[string]*catalogue
	limits     pxl.Limits
	// collections are what the plugin, or the app for all of them, stores
	// records in (DB-004).
	collections []*collectionModel
	// sensitiveFields names the sensitive fields of the object types the
	// bundle declares (SCH-012).
	sensitiveFields map[string]map[string]bool
}

// appModel is the app bundle.
type appModel struct {
	ownerModel
	defaultLocale string
	locales       []string
	entryRoute    string
	calendar      string
	// flags, experiments and env are the roots of the same names: a flag's
	// default, an experiment's control arm, and the variables of the
	// release's environment.
	flags, experiments, env pxl.Map
	// arms are the props of each variant of an experiment, by its key.
	arms map[string]map[string]pxl.Map
	// user are the attributes of the user context.
	user    []*paramModel
	channel *appChannelModel
	// tabs are the initial routes of the tabs of the app's shells.
	tabs map[string]string
}

// appChannelModel is how the app is shown on the channel (CHN-007).
type appChannelModel struct {
	title *valueModel
	// menu is the home menu in order; empty means every enabled plugin.
	menu             []menuEntryModel
	userData         fbs.UserDataMode
	slowCall         fbs.SlowCallPolicy
	consent, handoff bool
	appLink          string
	more, back, home *valueModel
	riskLimits       []riskLimitModel
	textOnly         bool
}

// menuEntryModel is an entry of the home menu; page is empty for the
// plugin's entry page.
type menuEntryModel struct {
	plugin, page string
	label        *valueModel
}

// riskLimitModel bounds a signed operation (USSD-025). Amounts are decimal
// strings.
type riskLimitModel struct {
	source, operation, currency string
	maxAmount, maxUnverifiedSIM string
	perDay                      uint32
	inAppApproval               bool
}

// pluginModel is a plugin that is enabled on the channel.
type pluginModel struct {
	ownerModel
	app *appModel
	// pages are in the bundle's order; byPage finds one by its ID.
	pages  []*pageModel
	byPage map[string]*pageModel
	// label is the plugin's name in the home menu, nil for none, and entry
	// the page it opens there.
	label     *valueModel
	entry     *pageModel
	functions []functionModel
	messaging []string
	// domains are where an address the plugin opens may lead (SEC-080).
	domains   []string
	templates map[string]*templateModel
}

// component finds a component of the plugin, or a shared one of the app.
func (p *pluginModel) component(id string) (*componentModel, bool) {
	if c, ok := p.components[id]; ok {
		return c, true
	}
	c, ok := p.app.components[id]
	return c, ok
}

// functionModel is a function the plugin may call (FN-012).
type functionModel struct {
	function, alias string
	version         uint32
	attested, sca   bool
}

// templateModel is an SMS the plugin can send (CHN-027).
type templateModel struct {
	id, key string
	params  []*paramModel
	text    *valueModel
}

// pageModel is a page. A page the plugin leaves out of the channel is
// excluded: it is known, so that a link to it can say so, and never opened.
type pageModel struct {
	plugin         *pluginModel
	id, key, route string
	title          *valueModel
	params         []*paramModel
	state          []*stateModel
	sources        []*sourceModel
	forms          []*formModel
	lifecycle      []*handlerModel
	triggers       []*triggerModel
	guards         []*graphModel
	result         string
	secure         bool
	assurance      uint32
	// nodes[0] is the root; other nodes are named by their index.
	nodes          []*nodeModel
	excluded, only bool
}

// componentModel is a component with its own nodes and state.
type componentModel struct {
	owner   *ownerModel
	id, key string
	version uint32
	props   []*paramModel
	slots   []slotModel
	events  []string
	state   []*stateModel
	forms   []*formModel
	nodes   []*nodeModel
}

// slotModel is a declared slot of a component.
type slotModel struct {
	name               string
	required, multiple bool
}

// nodeModel is a node of a page or component. widget is the permanent ID of
// a widget, zero for an instance of a component or a native widget.
type nodeModel struct {
	id         string
	widget     uint32
	component  string
	nativeSlot string
	testID     string
	props      []propModel
	handlers   []*handlerModel
	children   []int
	slots      []slotFillModel
	visible    *valueModel
	// label and hint are the accessibility texts, which a text channel
	// falls back to.
	label, hint *valueModel
	masked      bool
	// experiment and arms are set for a node that shows a variant.
	experiment string
	arms       []armModel
	channel    *nodeChannelModel
}

// prop returns the value of the prop with a permanent ID, or nil.
func (n *nodeModel) prop(id uint32) *valueModel { return propOf(n.props, id) }

// slotFillModel is the nodes in a slot.
type slotFillModel struct {
	id    uint32
	nodes []int
}

// armModel is the subtree of a variant.
type armModel struct {
	name string
	node int
}

// nodeChannelModel is how the channel shows a node (CHN-006). alternative
// is the root of the subtree that takes its place, zero for none.
type nodeChannelModel struct {
	hide        bool
	label, text *valueModel
	alternative int
}

// propModel is a value by its permanent ID.
type propModel struct {
	id    uint32
	value *valueModel
}

// propOf finds a value by its ID, or returns nil.
func propOf(ps []propModel, id uint32) *valueModel {
	for _, p := range ps {
		if p.id == id {
			return p.value
		}
	}
	return nil
}

// handlerModel runs a graph on an event.
type handlerModel struct {
	event       uint32
	graph       *graphModel
	concurrency fbs.Concurrency
	interval    time.Duration
	detached    bool
}

// triggerModel runs a graph without a widget's event (ACT-002).
type triggerModel struct {
	kind     fbs.TriggerKind
	name     string
	interval time.Duration
	repeat   bool
	handler  *handlerModel
}

// graphModel is an action graph; steps[0] is its entry.
type graphModel struct {
	owner *ownerModel
	// key is set for a graph other documents name; page is the ID of the
	// page that owns it, empty for a flow.
	id, key, page string
	exported      bool
	inputs        []*paramModel
	output        string
	steps         []*stepModel
	state         []*stateModel
	// personalEvent says that a widget starts the graph with a value a person
	// typed that is no secret, such as an amount or a phone number (SCH-012).
	// Such a value is never recorded; the sealed state of the session may hold
	// it (ADR-0124).
	personalEvent bool
}

// stepModel is a step. The edges are indexes into the graph's steps, -1 for
// none.
type stepModel struct {
	id                       string
	action                   uint32
	input                    []propModel
	next, onSuccess, onError int
	branches                 []branchModel
	retry                    *retryModel
	timeout                  time.Duration
	// redact are the inputs whose values are never recorded (ACT-031).
	redact  []uint32
	channel *stepChannelModel
}

// redacts says whether the value of an input is never recorded.
func (s *stepModel) redacts(input string) bool {
	a, ok := actionsByID()[s.action]
	if !ok {
		return false
	}
	in, ok := a.Input(input)
	return ok && slices.Contains(s.redact, in.ID)
}

// branchModel is a named successor.
type branchModel struct {
	name string
	step int
}

// retryModel is how often a failed step runs again.
type retryModel struct {
	count               uint32
	backoff, maxBackoff time.Duration
	jitter              bool
	on                  []fbs.ErrorKind
}

// stepChannelModel is what the channel runs in a step's place (CHN-006);
// action is zero when it keeps the step's own.
type stepChannelModel struct {
	hide   bool
	action uint32
	input  []propModel
	redact []uint32
}

// paramModel is a parameter, prop or input.
type paramModel struct {
	id, name string
	// typ is nil for a type that depends on a component's type parameter:
	// such a value is not checked, as on a device.
	typ       *pxl.Type
	required  bool
	def       *valueModel
	sensitive bool
}

// stateModel is a state entry.
type stateModel struct {
	id, name string
	typ      *pxl.Type
	def      *valueModel
	// computed is nil for an entry that is written.
	computed    *program
	persistence fbs.Persistence
	sensitive   bool
	exposed     bool
	fingerprint string
}

// sourceModel is a data source.
type sourceModel struct {
	id, name string
	kind     fbs.DataSourceKind
	typ      *pxl.Type
	config   *valueModel
}

// formModel is a form; its state is the scope's entry of the same name.
type formModel struct {
	id, name string
	fields   []*fieldModel
}

// field finds a field by name, or returns nil.
func (f *formModel) field(name string) *fieldModel {
	for _, x := range f.fields {
		if x.name == name {
			return x
		}
	}
	return nil
}

// fieldModel is a field of a form.
type fieldModel struct {
	name       string
	typ        *pxl.Type
	initial    *valueModel
	validators []*validatorModel
	sensitive  bool
}

// validatorModel is a rule for a field. The digits are -1 when they are not
// limited.
type validatorModel struct {
	kind                   fbs.ValidatorKind
	message                string
	translated             *valueModel
	min, max               *valueModel
	pattern, region        string
	maxScale, maxIntDigits int
	rule                   *program
	graph                  *graphModel
	debounce               time.Duration
}
