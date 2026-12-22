// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"encoding/binary"
	"encoding/hex"
	"encoding/json"
	"io/fs"
	"os"
	"path/filepath"
	"strings"
	"sync"
	"testing"
	"testing/fstest"
	"time"

	flatbuffers "github.com/google/flatbuffers/go"

	"github.com/nightCode42/plux3/backend/internal/bundle"
	"github.com/nightCode42/plux3/backend/internal/bundle/fbs"
	"github.com/nightCode42/plux3/backend/internal/compiler"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl"
)

// The project of these tests is the state conformance project with a second
// page, a form, translations and sensitive values added.
const (
	appFile    = "app.json"
	pluginFile = "plugins/notes/plugin.json"
	homeFile   = "plugins/notes/pages/home.page.json"
	detailFile = "plugins/notes/pages/detail.page.json"

	homeID   = "01f0c450-6c00-7000-8000-000000000504"
	detailID = "01f0c450-6c00-7000-8000-000000000600"
	tallyID  = "01f0c450-6c00-7000-8000-000000000506"
	countKey = "01f0c450-6c00-7000-8000-000000000701"
	onlyKey  = "01f0c450-6c00-7000-8000-000000000702"
	dayKey   = "01f0c450-6c00-7000-8000-000000000703"
)

const appEdits = `{
	"minRuntimeVersion": "0.5.0",
	"supportedLocales": ["en", "am-ET"],
	"environments": [{"key": "production", "name": "Production", "values": {"base": "https://a.example"}}, {"key": "staging", "name": "Staging"}],
	"variables": [{"name": "base", "type": "string"}],
	"flags": [{"name": "rate", "type": "double", "default": 0.5}],
	"userContext": [{"name": "tier", "type": "string"}, {"name": "fullName", "type": "string", "sensitive": true}]
}`

const appState = `[
	{"id": "01f0c450-6c00-7000-8000-000000000610", "name": "hidden", "type": "string", "computed": {"$expr": "app.token + \"!\""}},
	{"id": "01f0c450-6c00-7000-8000-000000000611", "name": "price", "type": "decimal", "default": "1.50"},
	{"id": "01f0c450-6c00-7000-8000-000000000612", "name": "greeting", "type": "string", "computed": {"$expr": "device.locale + (user.authenticated ? \" in\" : \" out\")"}}
]`

const detailPage = `{
	"id": "01f0c450-6c00-7000-8000-000000000600", "key": "detail", "kind": "page", "pageKind": "screen", "route": "detail",
	"schemaVersion": "1.0.0", "title": {"$t": "01f0c450-6c00-7000-8000-000000000702"},
	"params": [
		{"id": "01f0c450-6c00-7000-8000-000000000620", "name": "itemId", "type": "string", "required": true, "mock": "1"},
		{"id": "01f0c450-6c00-7000-8000-000000000621", "name": "count", "type": "int", "default": 2, "mock": 2},
		{"id": "01f0c450-6c00-7000-8000-000000000622", "name": "secret", "type": "string", "required": true, "sensitive": true, "mock": "x"},
		{"id": "01f0c450-6c00-7000-8000-000000000623", "name": "day", "type": "date?", "mock": null}
	],
	"state": [
		{"id": "01f0c450-6c00-7000-8000-000000000630", "name": "n", "type": "int", "default": 1},
		{"id": "01f0c450-6c00-7000-8000-000000000631", "name": "twice", "type": "int", "computed": {"$expr": "page.n * params.count"}},
		{"id": "01f0c450-6c00-7000-8000-000000000632", "name": "chain", "type": "int", "computed": {"$expr": "page.twice + app.doubled"}},
		{"id": "01f0c450-6c00-7000-8000-000000000633", "name": "note", "type": "string", "default": ""},
		{"id": "01f0c450-6c00-7000-8000-000000000634", "name": "ratio", "type": "double", "default": 0.25},
		{"id": "01f0c450-6c00-7000-8000-000000000635", "name": "tags", "type": "list<string>", "default": []},
		{"id": "01f0c450-6c00-7000-8000-000000000636", "name": "failed", "type": "int", "computed": {"$expr": "1 % (page.n - 5)"}},
		{"id": "01f0c450-6c00-7000-8000-000000000637", "name": "cost", "type": "money?", "default": null}
	],
	"forms": [{"id": "01f0c450-6c00-7000-8000-000000000640", "name": "send", "fields": [
		{"name": "to", "type": "string", "initial": "", "validators": [{"kind": "required", "message": "Enter a name"}]},
		{"name": "amount", "type": "decimal", "initial": "0"},
		{"name": "pin", "type": "string", "initial": "", "sensitive": true}
	]}],
	"root": {"id": "01f0c450-6c00-7000-8000-000000000650", "type": "Column", "children": [
		{"id": "01f0c450-6c00-7000-8000-000000000651", "type": "Text", "props": {"data": {"$t": "01f0c450-6c00-7000-8000-000000000701", "args": {"count": {"$expr": "page.n"}}}}},
		{"id": "01f0c450-6c00-7000-8000-000000000652", "type": "Text", "props": {"data": {"$t": "01f0c450-6c00-7000-8000-000000000703", "args": {"day": {"$expr": "params.day ?? date(\"2026-03-14\")"}}}}},
		{"id": "01f0c450-6c00-7000-8000-000000000653", "type": "Text", "props": {"data": {"$expr": "params.secret"}, "style": {"fontSize": 12}}},
		{"id": "01f0c450-6c00-7000-8000-000000000654", "type": "Text", "props": {"data": {"$expr": "format.number(1234.5)"}}}
	]}
}`

const translationKeys = `{"id": "01f0c450-6c00-7000-8000-000000000700", "kind": "translationKeys", "schemaVersion": "1.0.0", "keys": [
	{"id": "01f0c450-6c00-7000-8000-000000000701", "key": "notes.count", "description": "Notes", "args": [{"name": "count", "type": "int"}]},
	{"id": "01f0c450-6c00-7000-8000-000000000702", "key": "notes.only", "description": "Title"},
	{"id": "01f0c450-6c00-7000-8000-000000000703", "key": "notes.day", "description": "Day", "args": [{"name": "day", "type": "date"}]}
]}`

const english = `{"id": "01f0c450-6c00-7000-8000-000000000710", "kind": "translations", "schemaVersion": "1.0.0", "locale": "en", "messages": {
	"01f0c450-6c00-7000-8000-000000000701": "{count, plural, one {# note} other {# notes}}",
	"01f0c450-6c00-7000-8000-000000000702": "Only in English",
	"01f0c450-6c00-7000-8000-000000000703": "On {day, date, long}"
}}`

const amharic = `{"id": "01f0c450-6c00-7000-8000-000000000711", "kind": "translations", "schemaVersion": "1.0.0", "locale": "am-ET", "messages": {
	"01f0c450-6c00-7000-8000-000000000701": "{count, plural, one {# ማስታወሻ} other {# ማስታወሻዎች}}",
	"01f0c450-6c00-7000-8000-000000000703": "ቀን {day, date, long}"
}}`

// stateProject reads the conformance project and adds the documents above.
func stateProject(t testing.TB) fstest.MapFS {
	t.Helper()
	dir := os.DirFS(filepath.Join("..", "..", "..", "schema", "testdata", "documents", "state"))
	m := fstest.MapFS{}
	err := fs.WalkDir(dir, ".", func(p string, d fs.DirEntry, err error) error {
		if err != nil || d.IsDir() {
			return err
		}
		data, err := fs.ReadFile(dir, p)
		m[p] = &fstest.MapFile{Data: data}
		return err
	})
	if err != nil {
		t.Fatal(err)
	}
	editDoc(t, m, appFile, func(doc map[string]any) {
		for k, v := range parse[map[string]any](t, appEdits) {
			doc[k] = v
		}
		doc["state"] = append(doc["state"].([]any), parse[[]any](t, appState)...)
	})
	editDoc(t, m, pluginFile, func(doc map[string]any) { doc["pages"] = append(doc["pages"].([]any), detailID) })
	for name, text := range map[string]string{
		detailFile: detailPage, "translations/keys.json": translationKeys, "translations/en.json": english, "translations/am-ET.json": amharic,
	} {
		m[name] = &fstest.MapFile{Data: []byte(text)}
	}
	return m
}

func parse[T any](t testing.TB, text string) T {
	t.Helper()
	var out T
	if err := json.Unmarshal([]byte(text), &out); err != nil {
		t.Fatal(err)
	}
	return out
}

func editDoc(t testing.TB, m fstest.MapFS, file string, f func(doc map[string]any)) {
	t.Helper()
	doc := parse[map[string]any](t, string(m[file].Data))
	f(doc)
	data, err := json.Marshal(doc)
	if err != nil {
		t.Fatal(err)
	}
	m[file] = &fstest.MapFile{Data: data}
}

// compile gives the release of a project.
func compile(t testing.TB, project fs.FS) Source {
	t.Helper()
	res := compiler.Compile(project, compiler.DefaultOptions())
	if res.App == nil {
		for _, d := range res.Diagnostics {
			t.Log(d.String())
		}
		t.Fatal("the project does not compile")
	}
	src := Source{App: Bundle{Hash: res.App.Hash, Data: res.App.Data}, Sequence: 7, Environment: "production"}
	for _, p := range res.Plugins {
		src.Plugins = append(src.Plugins, Bundle{Key: p.Key, Hash: p.Hash, Data: p.Data})
	}
	return src
}

func everyFeature(string) bool { return true }

// compiled is the release every test reads.
var (
	compiled    Source
	compileOnce sync.Once
)

// stateSource compiles the project once for all tests, which only read it.
func stateSource(t testing.TB) Source {
	t.Helper()
	compileOnce.Do(func() { compiled = compile(t, stateProject(t)) })
	if compiled.App.Data == nil {
		t.Fatal("the project does not compile")
	}
	return compiled
}

func openState(t testing.TB) *Release {
	t.Helper()
	r, err := openForTest(stateSource(t), Options{Features: everyFeature})
	if err != nil {
		t.Fatal(err)
	}
	return r
}

// testHost has a fixed clock; everything else is unused here.
type testHost struct {
	Host
}

func (testHost) Now() time.Time {
	return time.Date(2026, 3, 14, 9, 30, 0, 0, time.FixedZone("EAT", 3*60*60))
}

func startSession(t testing.TB, r *Release, o sessionOptions) *Session {
	t.Helper()
	s, err := newSession(r, testHost{}, o)
	if err != nil {
		t.Fatal(err)
	}
	return s
}

// openDetail opens the second page.
func openDetail(t testing.TB, s *Session, extra pxl.Map) *pageInstance {
	t.Helper()
	pg, ok := s.rel.route("detail")
	if !ok {
		t.Fatal("no detail page")
	}
	params := pxl.Map{"itemId": "i-1", "secret": "s3cret-param"}
	for k, v := range extra {
		params[k] = v
	}
	in, err := s.push(pg, params, nil)
	if err != nil {
		t.Fatal(err)
	}
	return in
}

func wantCode(t testing.TB, err error, code plxerr.Code) {
	t.Helper()
	if got, _ := plxerr.CodeOf(err); got != code {
		t.Errorf("error %v, want code %d", err, code)
	}
}

// channelMeta says how a bundle is enabled on the channel.
type channelMeta struct {
	features []string
	entry    string
}

// withChannel writes the bundle again with settings for USSD in a new meta
// section, which the compiler does not write yet, and signs nothing: the
// hash is the new bundle's.
func withChannel(t testing.TB, b Bundle, c channelMeta) Bundle {
	t.Helper()
	read, err := bundle.ReadStructure(b.Data)
	if err != nil {
		t.Fatal(err)
	}
	for i, s := range read.Sections {
		if s.Kind == bundle.SectionMeta {
			read.Sections[i].Data = metaWith(t, fbs.GetRootAsMeta(s.Data, 0), c)
		}
	}
	data, err := bundle.Encode(read.Kind, read.Sections)
	if err != nil {
		t.Fatal(err)
	}
	hash, err := bundle.HashOf(data)
	if err != nil {
		t.Fatal(err)
	}
	return Bundle{Key: b.Key, Hash: hash, Data: data}
}

func metaWith(t testing.TB, m *fbs.Meta, c channelMeta) []byte {
	t.Helper()
	b := flatbuffers.NewBuilder(0)
	stringVector := func(start func(*flatbuffers.Builder, int) flatbuffers.UOffsetT, texts []string) flatbuffers.UOffsetT {
		offs := make([]flatbuffers.UOffsetT, len(texts))
		for i, s := range texts {
			offs[i] = b.CreateString(s)
		}
		start(b, len(offs))
		for i := len(offs) - 1; i >= 0; i-- {
			b.PrependUOffsetT(offs[i])
		}
		return b.EndVector(len(offs))
	}
	uuid := func(u *fbs.Uuid) flatbuffers.UOffsetT { return fbs.CreateUuid(b, u.Hi(), u.Lo()) }
	key, name, locale := b.CreateString(string(m.Key())), b.CreateString(string(m.Name())), b.CreateString(string(m.DefaultLocale()))
	var required []string
	for i := range m.RequiredFeaturesLength() {
		required = append(required, string(m.RequiredFeatures(i)))
	}
	requiredOff := stringVector(fbs.MetaStartRequiredFeaturesVector, required)
	fbs.MetaStartPluginsVector(b, m.PluginsLength())
	for i := m.PluginsLength() - 1; i >= 0; i-- {
		var u fbs.Uuid
		m.Plugins(&u, i)
		uuid(&u)
	}
	plugins := b.EndVector(m.PluginsLength())
	features := stringVector(fbs.ChannelSettingsStartFeaturesVector, c.features)
	label := b.CreateString("unused")
	fbs.ValueStart(b)
	fbs.ValueAddKind(b, fbs.ValueKindBool)
	fbs.ValueAddI(b, 1)
	labelValue := fbs.ValueEnd(b)
	fbs.ChannelMenuEntryStart(b)
	fbs.ChannelMenuEntryAddPlugin(b, uuid(m.Id(nil)))
	entry := fbs.ChannelMenuEntryEnd(b)
	fbs.ChannelSettingsStartHomeMenuVector(b, 1)
	b.PrependUOffsetT(entry)
	menu := b.EndVector(1)
	fbs.ChannelRiskLimitStart(b)
	fbs.ChannelRiskLimitAddOperation(b, label)
	fbs.ChannelRiskLimitAddPerDay(b, 3)
	limit := fbs.ChannelRiskLimitEnd(b)
	fbs.ChannelSettingsStartRiskLimitsVector(b, 1)
	b.PrependUOffsetT(limit)
	risk := b.EndVector(1)
	fbs.ChannelSettingsStart(b)
	fbs.ChannelSettingsAddChannel(b, fbs.TextChannelUssd)
	fbs.ChannelSettingsAddFeatures(b, features)
	fbs.ChannelSettingsAddLabel(b, labelValue)
	fbs.ChannelSettingsAddHomeMenu(b, menu)
	fbs.ChannelSettingsAddRiskLimits(b, risk)
	if c.entry != "" {
		fbs.ChannelSettingsAddEntryPage(b, uuid(parseUUID(t, c.entry)))
	}
	settings := fbs.ChannelSettingsEnd(b)
	fbs.MetaStartChannelsVector(b, 1)
	b.PrependUOffsetT(settings)
	channels := b.EndVector(1)
	fbs.MetaStart(b)
	fbs.MetaAddKind(b, m.Kind())
	fbs.MetaAddId(b, uuid(m.Id(nil)))
	fbs.MetaAddKey(b, key)
	fbs.MetaAddName(b, name)
	fbs.MetaAddRequiredFeatures(b, requiredOff)
	fbs.MetaAddPlugins(b, plugins)
	fbs.MetaAddDefaultLocale(b, locale)
	fbs.MetaAddChannels(b, channels)
	bundle.Finish(b, fbs.MetaEnd(b), bundle.SectionMeta)
	return b.FinishedBytes()
}

func parseUUID(t testing.TB, s string) *fbs.Uuid {
	t.Helper()
	raw, err := hex.DecodeString(strings.ReplaceAll(s, "-", ""))
	if err != nil || len(raw) != 16 {
		t.Fatalf("%s is no UUID", s)
	}
	b := flatbuffers.NewBuilder(0)
	fbs.CreateUuid(b, binary.BigEndian.Uint64(raw), binary.BigEndian.Uint64(raw[8:]))
	u := &fbs.Uuid{}
	u.Init(b.Bytes, b.Head())
	return u
}
