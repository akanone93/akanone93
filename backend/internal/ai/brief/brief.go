// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package brief

import (
	"fmt"
	"maps"
	"path"
	"slices"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/ai/ops"
	"github.com/nightCode42/plux3/backend/internal/compiler"
	"github.com/nightCode42/plux3/backend/internal/schema"
	"github.com/nightCode42/plux3/backend/internal/schema/jcs"
	"github.com/nightCode42/plux3/backend/internal/schema/registry"
)

// Focus is what a request is about.
type Focus struct {
	// Plugin is the key of the plugin the work is in; empty for the app.
	Plugin string
	// Document is the identifier of the document to edit; empty when the
	// request makes a new one.
	Document string
	// Nodes are the identifiers of what the person selected in it.
	Nodes []string
}

// Input is what a Brief is made from.
type Input struct {
	Project *ops.Project
	Aliases *ops.Aliases
	// Files is the draft in the Git layout. The theme, the translations,
	// the asset index, the native catalogue and the functions are read from
	// it.
	Files map[string][]byte
	// Depth bounds the nesting of a document (limits.DocumentJSONDepth).
	Depth int
	Focus Focus
	// Budget bounds the overview, in bytes.
	Budget int
}

// Brief describes one project. It is not safe for concurrent use.
type Brief struct {
	in       Input
	app      map[string]any
	messages map[string]string // the default locale's text by key ID
	sections []*section
}

// section is one list of the overview.
type section struct {
	// name is the title and the word a model asks for the list with.
	name    string
	hint    string
	entries []entry
}

// entry is one line of a section, written only when it is shown.
type entry struct {
	// search is what a search looks in.
	search string
	line   func() string
}

// New reads a project.
func New(in Input) (*Brief, error) {
	b := &Brief{in: in, messages: map[string]string{}}
	if d := in.Project.Document("app.json"); d != nil {
		b.app = d.Tree
	}
	for _, file := range in.Project.Paths() {
		d := in.Project.Document(file)
		if prefix, ok := documentPrefixes[d.Place.Kind]; ok {
			in.Aliases.Alias(prefix, d.ID())
		}
	}
	if locale := str(b.app, "defaultLocale"); locale != "" {
		texts, err := b.file(path.Join("translations", locale+".json"))
		if err != nil {
			return nil, err
		}
		messages, _ := texts["messages"].(map[string]any)
		for id, v := range messages {
			b.messages[id], _ = v.(string)
		}
	}
	return b, b.collect()
}

// documentPrefixes say what an alias names: p1 is a page, c1 a component.
var documentPrefixes = map[schema.DocumentKind]string{
	schema.KindApp: "n", schema.KindPlugin: "n", schema.KindPage: "p", schema.KindComponent: "c", schema.KindActionGraph: "g",
}

// file parses a file of the draft that is no document of the project; nil
// when there is none.
func (b *Brief) file(name string) (map[string]any, error) {
	data, ok := b.in.Files[name]
	if !ok {
		return nil, nil //nolint:nilnil // an absent file is an empty one
	}
	v, err := jcs.Parse(data, b.in.Depth)
	if err != nil {
		return nil, fmt.Errorf("brief: %s: %w", name, err)
	}
	doc, _ := v.(map[string]any)
	return doc, nil
}

// collect lists what the model may use, in the order in which it is shown.
func (b *Brief) collect() error {
	theme, err := b.file("theme.json")
	if err != nil {
		return err
	}
	keys, err := b.file("translations/keys.json")
	if err != nil {
		return err
	}
	assets, err := b.file("assets/index.json")
	if err != nil {
		return err
	}
	native, err := b.file("native-catalogue.json")
	if err != nil {
		return err
	}
	functions, err := b.functions()
	if err != nil {
		return err
	}
	owners := b.owners()
	b.sections = []*section{
		{name: "plugins", entries: b.documents(schema.KindPlugin, b.pluginLine)},
		{name: "pages", hint: "opened by their route", entries: b.documents(schema.KindPage, b.pageLine)},
		{name: "components", hint: `used as {"component":{"id":"c1"},"props":{…}}`, entries: b.documents(schema.KindComponent, b.componentLine)},
		{name: "graphs", hint: `an event uses one as {"$graph":"g1"}, a step with callFlow by its name`, entries: b.documents(schema.KindActionGraph, b.graphLine)},
		{name: "state", entries: each(owners, "state", b.stateLine)},
		{name: "types", entries: each(owners, "types", b.typeLine)},
		{name: "data", hint: "read as data.<name>", entries: each(owners, "dataSources", b.dataLine)},
		{name: "collections", hint: "local database", entries: each(owners, "collections", b.collectionLine)},
		{name: "functions", hint: "called with invokeFunction", entries: functions},
		{name: "variables", entries: each(owners[:1], "variables", b.fieldLine("env."))},
		{name: "flags", entries: each(owners[:1], "flags", b.fieldLine("flags."))},
		{name: "user", entries: each(owners[:1], "userContext", b.fieldLine("user."))},
		{name: "events", hint: "sent to the host app with emitHostEvent", entries: each(owners[:1], "hostEvents", b.eventLine)},
		{name: "native", hint: "what the host app brings", entries: b.natives(native)},
		{name: "tokens", hint: `used as {"$token":"color.primary"}`, entries: tokens(theme["tokens"], "", "")},
		{name: "texts", hint: `used as {"$t":"t1"}`, entries: each([]owner{{doc: keys}}, "keys", b.textLine)},
		{name: "assets", hint: `used as {"$asset":"a1"}`, entries: each([]owner{{doc: assets}}, "assets", b.assetLine)},
	}
	return nil
}

// owner is a document whose lists the focus can use, with the root its
// state is read by.
type owner struct {
	scope string
	doc   map[string]any
}

// owners returns the app, and the plugin of the focus.
func (b *Brief) owners() []owner {
	out := []owner{{scope: "app", doc: b.app}}
	if d := b.in.Project.Document(path.Join("plugins", b.in.Focus.Plugin, "plugin.json")); d != nil {
		out = append(out, owner{scope: "plugin", doc: d.Tree})
	}
	return out
}

// documents lists the documents of a kind the focus can use, its own
// plugin's first.
func (b *Brief) documents(kind schema.DocumentKind, line func(*ops.Document) string) []entry {
	var own, others []entry
	for _, file := range b.in.Project.Paths() {
		d := b.in.Project.Document(file)
		if d.Place.Kind != kind || !b.usable(d) {
			continue
		}
		e := entry{search: d.Place.Plugin + "/" + str(d.Tree, "key") + " " + str(d.Tree, "name") + " " + str(d.Tree, "description"), line: func() string { return line(d) }}
		if d.Place.Plugin == b.in.Focus.Plugin {
			own = append(own, e)
		} else {
			others = append(others, e)
		}
	}
	return append(own, others...)
}

// usable reports whether the focus can refer to a document: a component or
// a graph of another plugin only when it is exported (SCH-030).
func (b *Brief) usable(d *ops.Document) bool {
	if d.Place.Kind != schema.KindComponent && d.Place.Kind != schema.KindActionGraph {
		return true
	}
	return d.Place.Plugin == "" || d.Place.Plugin == b.in.Focus.Plugin || d.Tree["exported"] == true
}

// each lists the entries of a named list of the owners.
func each(owners []owner, list string, line func(scope string, item map[string]any) string) []entry {
	var out []entry
	for _, o := range owners {
		for _, item := range objects(o.doc, list) {
			out = append(out, entry{
				search: str(item, "name") + " " + str(item, "key") + " " + str(item, "description"),
				line:   func() string { return line(o.scope, item) },
			})
		}
	}
	return out
}

// functions lists the app's functions.
func (b *Brief) functions() ([]entry, error) {
	var out []entry
	for _, file := range slices.Sorted(maps.Keys(b.in.Files)) {
		if place, ok := schema.PlaceOf(file); !ok || place.Kind != schema.KindFunction {
			continue
		}
		doc, err := b.file(file)
		if err != nil {
			return nil, err
		}
		out = append(out, entry{search: str(doc, "name") + " " + str(doc, "description"), line: func() string { return functionLine(doc) }})
	}
	return out, nil
}

// natives lists the actions, routes and slots of the host app.
func (*Brief) natives(catalogue map[string]any) []entry {
	own := []owner{{doc: catalogue}}
	out := each(own, "actions", func(_ string, a map[string]any) string {
		return "action " + str(a, "name") + params(a, "inputs") + result(a, "output") + note(a)
	})
	out = append(out, each(own, "routes", func(_ string, r map[string]any) string {
		return "route " + str(r, "name") + params(r, "params") + result(r, "result") + note(r)
	})...)
	for i, s := range objects(catalogue, "slots") {
		out = append(out, entry{search: str(s, "type") + " " + str(s, "description"), line: func() string {
			return "widget " + str(s, "type") + params(objects(catalogue, "slots")[i], "props") + events(s) + note(s)
		}})
	}
	return out
}

// Overview writes the project, the document of the focus and the selection.
func (b *Brief) Overview() (string, error) {
	document, err := b.focused(b.in.Budget / 2)
	if err != nil {
		return "", err
	}
	var out strings.Builder
	out.WriteString("# The project\n")
	out.WriteString(b.appLine() + "\n")
	out.WriteString(b.unsupported())
	room := b.in.Budget - out.Len() - len(document)
	for _, s := range b.sections {
		text, err := b.section(s, s.entries, room/2)
		if err != nil {
			return "", err
		}
		out.WriteString(text)
		room -= len(text)
	}
	out.WriteString(document)
	return out.String(), nil
}

// appLine describes the app in one line.
func (b *Brief) appLine() string {
	if b.app == nil {
		return "There is no app document."
	}
	locales, _ := b.app["supportedLocales"].([]any)
	others := make([]string, 0, len(locales))
	for _, l := range locales {
		if name, _ := l.(string); name != str(b.app, "defaultLocale") {
			others = append(others, name)
		}
	}
	line := fmt.Sprintf("App %s %q, written in %s", b.alias(b.app), clip(str(b.app, "name")), str(b.app, "defaultLocale"))
	if len(others) > 0 {
		line += ", translated into " + strings.Join(others, ", ")
	}
	return line + ", starts at " + str(b.app, "entryRoute") + note(b.app)
}

// featureWords say what an engine feature is to a person. A feature that
// needs no word is one the model meets as an action or a widget.
var featureWords = map[string]string{
	"actions.concurrency": "a concurrency policy", "actions.retry": "retry of a step", "actions.triggers": "triggers",
	"anim": "animations", "anim.timelines": "timelines", "anim.transitions": "page transitions",
	"data": "data sources", "data.confirmation": "confirmation of what is done, with the key of the phone", "data.outbox": "an offline outbox", "data.streams": "streamed data", "data.transfers": "file transfers",
	"data.function":  "a data source that a Plux Function answers",
	"data.money":     "money that a server counts in the smallest unit",
	"data.transport": "calls passed on to the application or sealed for it",
	"db":             "local collections", "experiments.variant": "experiment variants",
	"forms": "forms", "forms.sensitive": "sensitive form fields", "navigation.guards": "guards",
	"pxl.calendar": "calendar functions in expressions", "pxl.format": "format functions in expressions",
	"pxl.l10n": "l10n functions in expressions", "pxl.phone": "phone functions in expressions", "pxl.regex": "regular expressions",
	"security.secureui": "protected screens", "state.computed": "computed state", "state.persistence": "persisted state",
}

// unsupported names what the oldest runtime of the app does not have, when
// the app refuses to leave it behind (WGT-004). A model would learn it from
// the compiler, one repair later.
func (b *Brief) unsupported() string {
	oldest := str(b.app, "minRuntimeVersion")
	if oldest == "" || str(b.app, "requiredFeatures") == string(schema.RequiredFeaturesPolicyRaise) {
		return ""
	}
	newer := func(runtime string) bool { return runtime != "" && compiler.RuntimeOlder(oldest, runtime) }
	var widgets, actions, others []string
	for _, w := range registry.Widgets() {
		if newer(w.Runtime(1)) {
			widgets = append(widgets, w.Type)
		}
	}
	for _, a := range registry.Actions() {
		if newer(compiler.ActionRuntime(a.Name)) {
			actions = append(actions, a.Name)
		}
	}
	for _, f := range compiler.EngineFeatures() {
		words, first := featureWords[strings.TrimSuffix(f.Name, ".v1")]
		if first && newer(f.Runtime) {
			others = append(others, words)
		}
	}
	var out strings.Builder
	for _, l := range []struct {
		name  string
		items []string
	}{{"widgets", widgets}, {"actions", actions}, {"also", others}} {
		if len(l.items) > 0 {
			fmt.Fprintf(&out, "- %s: %s\n", l.name, strings.Join(l.items, ", "))
		}
	}
	if out.Len() == 0 {
		return ""
	}
	return "The app must keep running on devices with runtime " + oldest + ", which does not have:\n" + out.String()
}

// section writes a list within its room, and how many entries are missing.
func (*Brief) section(s *section, entries []entry, room int) (string, error) {
	if len(entries) == 0 {
		return "", nil
	}
	var out strings.Builder
	out.WriteString("## " + s.name)
	if s.hint != "" {
		out.WriteString(" — " + s.hint)
	}
	out.WriteString("\n")
	for i, e := range entries {
		line := e.line()
		if left := len(entries) - i; out.Len()+len(line) > room && i > 0 {
			fmt.Fprintf(&out, "… and %d more; to find some, ask for %q and a word, such as %q\n", left, s.name, s.name+" "+firstWord(entries[i].search))
			break
		}
		if err := guardText(s.name, line); err != nil {
			return "", err
		}
		out.WriteString(line + "\n")
	}
	return out.String(), nil
}

// firstWord returns the first word of a search text.
func firstWord(s string) string {
	word, _, _ := strings.Cut(strings.TrimSpace(s), " ")
	return word
}

// alias returns the alias of an object with an identifier.
func (b *Brief) alias(obj map[string]any) string { return b.in.Aliases.Alias("n", str(obj, "id")) }
