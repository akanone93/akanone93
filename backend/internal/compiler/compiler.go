// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package compiler

import (
	"crypto/sha256"
	"fmt"
	"io/fs"
	"runtime/debug"
	"sync"

	"github.com/nightCode42/plux3/backend/internal/bundle"
	"github.com/nightCode42/plux3/backend/internal/icons"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
)

// Mode selects release or development bundles (CMP-041).
type Mode int

// Modes.
const (
	// Release bundles carry no source map; it is returned separately.
	Release Mode = iota
	// Development bundles embed their source map.
	Development
)

// Options configure a compilation.
type Options struct {
	// Limits are the effective limits (LIM-001); use limits.Defaults()
	// unless an installation, organisation, app or plugin tightens them.
	Limits limits.Set
	// Mode selects release or development bundles.
	Mode Mode
	// Version is the compiler version recorded in every bundle (CMP-005).
	Version string
	// AssetVariants returns the transcoded forms of an asset file by the
	// file's SHA-256 (CMP-030); nil, or no variants, lists none. The
	// server supplies the variants its asset pipeline made.
	AssetVariants func(sum [sha256.Size]byte) []AssetVariant
	// IconFont returns the font of an icon set subset to the named icons,
	// which the compiler has checked are the set's (THM-005); nil adds no
	// icon fonts. The server supplies it (package icons/fonts).
	IconFont func(set icons.Set, names []string) ([]byte, error)
	// Functions describes the functions of the app and environment being
	// compiled (FN-004, FN-008); nil checks only that an invokeFunction
	// step names a function its plugin grants. The step's output then has
	// no type: validating a page, or a Draft compilation, leaves an
	// expression that reads it unjudged, and any other compilation refuses
	// it.
	Functions FunctionCatalogue
	// Draft marks a compilation of drafts that builds nothing to ship: the
	// app canvas's per-plugin counts and ValidateDraft, which have no
	// environment and so no function catalogue. It judges a read of a
	// function step's output as validating a page does, so Studio's counts
	// agree with its Problems; the release's compilation, which has the
	// catalogue, checks the read in full.
	Draft bool
	// DeviceModules supplies the linked device module of a plugin that
	// grants device-placed functions (FN-051); nil packs none.
	DeviceModules DeviceModules
	// ValidateOnly marks a compilation that only judges its input and ships
	// nothing, such as Studio's validator: the device module is not built,
	// so a plugin with device-placed functions needs no DeviceModules. Every
	// other function check stays. A server build leaves it false and fails
	// without a supplier.
	ValidateOnly bool
	// Production is true when the build is for a production environment:
	// pseudo-locales are refused there (PLX-1614).
	Production bool
}

// AssetVariant is a transcoded form of an asset file.
type AssetVariant struct {
	MediaType string
	Density   int
	Width     int
	Height    int
	Hash      [sha256.Size]byte
	Size      int64
}

// DefaultOptions compiles release bundles with the registry defaults.
func DefaultOptions() Options {
	return Options{Limits: limits.Defaults(), Mode: Release, Version: "dev"}
}

// Bundle is one compiled bundle.
type Bundle struct {
	// Kind is the container's bundle kind.
	Kind bundle.Kind
	// ID is the app or plugin UUID; Key its key.
	ID  [16]byte
	Key string
	// Data is the bundle (Appendix B).
	Data []byte
	// Hash is the bundle hash (BND-005).
	Hash [sha256.Size]byte
	// Features are the bundle's required features, sorted (BND-008).
	Features []string
	// SourceMap is the source-map section of a release bundle, kept by
	// the server for symbolication (CMP-041); nil in development bundles,
	// which embed it.
	SourceMap []byte
}

// Result is the outcome of a compilation. Bundles are nil when the
// diagnostics contain an error.
type Result struct {
	// App is the app bundle; Plugins one bundle per plugin, by key
	// (BND-002).
	App     *Bundle
	Plugins []*Bundle
	// Graph is the reference graph (SCH-041), available whenever
	// resolution ran.
	Graph *Graph
	// SMSTemplates describe the plugins' SMS templates, by plugin and
	// declaration (CLI-014).
	SMSTemplates []SMSTemplate
	// Diagnostics are sorted by file, path and range.
	Diagnostics plxerr.Diagnostics
	// Files are the asset files the compilation made, the bundles' icon
	// fonts, by SHA-256; the server stores them with the uploaded ones.
	Files map[[sha256.Size]byte][]byte
	// Natives is the native catalogue the project is compiled against, or
	// nil; HostBuildIncompatibilities checks host builds against it.
	Natives *schema.NativeCatalogueDocument
	// Project is the loaded project, or nil when no app document was
	// found; plux codegen reads its documents (HST-030).
	Project *schema.Project
	// StoredState are the session, persisted and secure state entries of
	// each bundle, by bundle key ("" for the app): publishing compares
	// them with the previous release's (STA-040, CheckStoredState).
	StoredState map[string][]StoredEntry
	// DeviceUses are the steps that run an action of an optional package,
	// sorted; HostBuildLacksPackages checks host builds against them.
	DeviceUses []DeviceUse
	// Collections are the local collections of each bundle, by bundle key
	// ("" for the app): publishing compares them with the previous
	// release's (DB-005, CheckCollections).
	Collections map[string]CollectionSet
	// GatewaySources are the data sources that go through the Plux gateway,
	// sorted: the server checks them against the upstreams registered for
	// the environment before it creates a release (SEC-030, SEC-031).
	GatewaySources []GatewaySource
	// Accessibility is the accessibility report of the compilation
	// (A11Y-008); nil when the policy stage did not run.
	Accessibility *A11yReport
	// Localisation is the localisation report (I18N-008); nil when the
	// compilation failed or the app declares no translation keys.
	Localisation *L10nReport
	// Channels reports, per plugin on a text channel, the pages the channel
	// reaches and the elements it cannot run (CHN-005); filled whether or
	// not the compilation succeeds, so that Studio can list and fix them
	// (STU-136).
	Channels []ChannelReport
}

// stage is one step of the pipeline (CMP-003). Checking stages run even
// after errors, so one compilation reports every problem; producing
// stages run only on a project without errors.
type stage struct {
	name     string
	run      func(*unit)
	checking bool
}

// pipeline lists the stages after loading, in the order of CMP-003.
var pipeline = []stage{
	// A page experiment's variant pages are folded into its page before
	// anything reads the pages (build log row 329).
	{"pageExperiments", foldPageExperiments, true},
	{"resolve", resolve, true},
	{"typecheck", typecheck, true},
	{"semantic", semantic, true},
	{"functions", functions, true},
	{"policy", policy, true},
	{"channelFlow", channelFlow, true},
	{"optimise", optimise, false},
	{"lower", lower, false},
	{"encode", encode, false},
	{"assets", assets, false},
	{"hash", hash, false},
}

// Compile compiles the project in fsys, laid out as in SCH-006. It never
// panics: an unexpected failure is reported as PLX-2201 (CMP-052).
func Compile(fsys fs.FS, opts Options) *Result {
	res, _ := compileWith(fsys, opts, false)
	return res
}

// compileWith is Compile; with capture it also returns what Recompile reuses
// when the compilation has no diagnostics.
func compileWith(fsys fs.FS, opts Options, capture bool) (res *Result, memo *Memo) {
	res = &Result{}
	defer func() {
		if r := recover(); r != nil {
			memo = nil
			res.App, res.Plugins = nil, nil
			res.Diagnostics = append(res.Diagnostics, plxerr.NewDiagnostic(plxerr.InternalCompilerError, plxerr.Location{},
				"the compiler failed unexpectedly: %v\n%s", r, debug.Stack()))
			res.Diagnostics.Sort()
		}
	}()
	u := newUnit(opts)
	if capture {
		u.next = newMemo()
	}
	loader, err := NewLoader(opts)
	if err != nil {
		u.internalError("%v", err)
		res.Diagnostics = u.diags
		return res, nil
	}
	project, diags := loader.Load(fsys)
	u.project = project
	u.diags = append(u.diags, diags...)
	run(u, pipeline)
	u.diags.Sort()
	res.Diagnostics = u.diags
	res.Graph = u.graph
	res.Accessibility = u.a11y.report()
	res.Channels = u.channelReports
	res.SMSTemplates = u.smsTemplates
	if project != nil && project.NativeCatalogue != nil {
		res.Natives = project.NativeCatalogue.Doc
	}
	if project != nil && project.App.Doc != nil {
		res.Project = project
	}
	if !u.diags.HasErrors() {
		if project != nil && project.App.Doc != nil {
			res.Localisation = u.l10nReport()
		}
		res.App, res.Plugins, res.Files = u.app, u.outputs, u.files
		res.StoredState = u.storedOf()
		res.DeviceUses = u.sortedDeviceUses()
		res.Collections = u.collectionsOf()
		res.GatewaySources = u.sortedGatewaySources()
		if capture && res.App != nil && len(u.diags) == 0 {
			memo = u.finishMemo()
		}
	}
	return res, memo
}

// NewLoader returns the loader Compile uses for the limits of opts, so that
// a caller of Recompile can load the documents that changed.
func NewLoader(opts Options) (*schema.Loader, error) {
	v, err := sharedValidator()
	if err != nil {
		return nil, fmt.Errorf("compiler.NewLoader: the embedded JSON Schemas do not compile: %w", err)
	}
	return schema.NewLoader(v, schema.DefaultMigrator(), opts.Limits), nil
}

// run executes stages in order. Nothing runs without an app document, and
// producing stages stop at the first error.
func run(u *unit, stages []stage) {
	if u.project == nil || u.project.App.Doc == nil {
		return
	}
	for _, s := range stages {
		if !s.checking && u.diags.HasErrors() {
			return
		}
		s.run(u)
	}
}

// internalError reports a condition the compiler must never meet.
func (u *unit) internalError(format string, args ...any) {
	u.diags = append(u.diags, plxerr.NewDiagnostic(plxerr.InternalCompilerError, plxerr.Location{}, format, args...))
}

// sharedValidator builds the structural validator once: it compiles the
// embedded JSON Schemas, which never change while the process runs.
var sharedValidator = sync.OnceValues(schema.NewValidator)
