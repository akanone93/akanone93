// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package compiler

import (
	"cmp"
	"crypto/sha256"
	"encoding/json"
	"errors"
	"fmt"
	"maps"
	"math"
	"regexp"
	"slices"
	"strconv"
	"strings"

	flatbuffers "github.com/google/flatbuffers/go"

	"github.com/nightCode42/plux3/backend/internal/bundle"
	"github.com/nightCode42/plux3/backend/internal/bundle/fbs"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl"
	"github.com/nightCode42/plux3/backend/internal/schema"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/schema/registry"
)

// FunctionInfo is what the compiler knows about a function of the app and
// environment being compiled (FN-004, FN-006, FN-008).
type FunctionInfo struct {
	// Placement is where the function runs.
	Placement schema.Placement
	// Capabilities are the host capabilities the function's declaration
	// asks for; nil asks for none.
	Capabilities *schema.FunctionCapabilities
	// Limits are the function's own limits; nil leaves the registry values.
	Limits *schema.FunctionLimits
	// InputSchema and OutputSchema are the JSON Schemas derived from the
	// function's Rust types (FN-004). Empty means unknown, which the
	// compiler treats as any value.
	InputSchema, OutputSchema json.RawMessage
	// Version is the version the name and alias resolve to (FN-006).
	Version uint32
	// RequiresAttestation and RequiresSCA say that the function declares
	// `attestation` and `sca` (FN-020); the bundle's grant carries them, so
	// that the device knows before it calls which evidence to add.
	RequiresAttestation, RequiresSCA bool
}

// FunctionCatalogue answers what the compiler needs to know about
// functions. It is injected, so the compiler stays a pure library (L-5);
// implementations must be safe for concurrent use and deterministic for
// one app, environment and moment: the same question gives the same answer
// throughout one compilation (CMP-002).
type FunctionCatalogue interface {
	// Function describes the function with a name for the app and
	// environment being compiled, at the version the alias selects (the
	// newest when alias is empty). ok is false for an unknown function or
	// alias.
	Function(name, alias string) (info FunctionInfo, ok bool)
	// DeviceFunctionsEnabled reports the effective security setting
	// deviceFunctions (FN-055).
	DeviceFunctionsEnabled() bool
}

// FunctionEntry is one answer of a FunctionCatalogue: what Function returns
// for a name and an alias. An empty alias selects the newest version.
type FunctionEntry struct {
	Name, Alias string
	Info        FunctionInfo
}

// FunctionLister is implemented by a catalogue that can list its answers, so
// that they can be handed to a process that has no access to the catalogue's
// source, such as the render worker (O-9). The list is sorted by name and
// alias.
type FunctionLister interface {
	FunctionEntries() []FunctionEntry
}

// FunctionListEntry is one function of a catalogue sent as JSON, as Studio
// sends the latest versions of an environment's functions (FunctionAdmin
// ListFunctions) to the validator it runs in the browser: its name, where it
// runs, its version and the JSON Schemas of its input and output, each as
// the text the server returns (build log rows 133, 184).
type FunctionListEntry struct {
	Name         string `json:"name"`
	Placement    string `json:"placement"`
	Version      uint32 `json:"version"`
	InputSchema  string `json:"inputSchema"`
	OutputSchema string `json:"outputSchema"`
}

// ParseFunctionList reads a JSON list of FunctionListEntry as a catalogue
// for checking drafts: device functions count as enabled, since whether an
// environment allows them is the release build's to check (FN-055), and an
// editor only needs their types (FN-004). The list names each function's
// latest version and no aliases, so an alias is answered with that version;
// the release build resolves aliases in full (build log row 427).
func ParseFunctionList(data []byte) (*FunctionSet, error) {
	var list []FunctionListEntry
	if err := json.Unmarshal(data, &list); err != nil {
		return nil, fmt.Errorf("compiler: the function list: %w", err)
	}
	entries := make([]FunctionEntry, 0, len(list))
	for _, e := range list {
		if e.Name == "" {
			return nil, errors.New("compiler: the function list has an entry without a name")
		}
		entries = append(entries, FunctionEntry{Name: e.Name, Info: FunctionInfo{
			Placement:    schema.Placement(e.Placement),
			Version:      e.Version,
			InputSchema:  rawSchema(e.InputSchema),
			OutputSchema: rawSchema(e.OutputSchema),
		}})
	}
	set := NewFunctionSet(entries, true)
	set.anyAlias = true
	return set, nil
}

// rawSchema is a schema's text as JSON, or nil when it is empty (unknown).
func rawSchema(text string) json.RawMessage {
	if text == "" {
		return nil
	}
	return json.RawMessage(text)
}

// FunctionSet is a FunctionCatalogue over a fixed list of entries. It is
// immutable and safe for concurrent use.
type FunctionSet struct {
	deviceFunctions bool
	// anyAlias answers an alias the set has no entry for with the name's
	// entry without an alias (ParseFunctionList).
	anyAlias bool
	byKey    map[[2]string]FunctionInfo
	entries  []FunctionEntry
}

var (
	_ FunctionCatalogue = (*FunctionSet)(nil)
	_ FunctionLister    = (*FunctionSet)(nil)
)

// NewFunctionSet returns the catalogue that answers with entries. A later
// entry for the same name and alias replaces an earlier one.
func NewFunctionSet(entries []FunctionEntry, deviceFunctions bool) *FunctionSet {
	set := &FunctionSet{deviceFunctions: deviceFunctions, byKey: make(map[[2]string]FunctionInfo, len(entries))}
	for _, e := range entries {
		set.byKey[[2]string{e.Name, e.Alias}] = e.Info
	}
	for k, info := range set.byKey {
		set.entries = append(set.entries, FunctionEntry{Name: k[0], Alias: k[1], Info: info})
	}
	slices.SortFunc(set.entries, func(a, b FunctionEntry) int {
		return cmp.Or(strings.Compare(a.Name, b.Name), strings.Compare(a.Alias, b.Alias))
	})
	return set
}

// Function implements FunctionCatalogue.
func (s *FunctionSet) Function(name, alias string) (FunctionInfo, bool) {
	info, ok := s.byKey[[2]string{name, alias}]
	if !ok && s.anyAlias && alias != "" {
		info, ok = s.byKey[[2]string{name, ""}]
	}
	return info, ok
}

// DeviceFunctionsEnabled implements FunctionCatalogue.
func (s *FunctionSet) DeviceFunctionsEnabled() bool { return s.deviceFunctions }

// FunctionEntries implements FunctionLister.
func (s *FunctionSet) FunctionEntries() []FunctionEntry { return slices.Clone(s.entries) }

// DeviceFunctionRef names a device-placed function a module must export.
type DeviceFunctionRef struct {
	// Name is the dotted function name.
	Name string
	// Version is the pinned version.
	Version uint32
}

// DeviceModule is the one module linking a plugin's device-placed
// functions (FN-051).
type DeviceModule struct {
	// Wasm is the module.
	Wasm []byte
	// ABIVersion is the host ABI version the module targets (FN-015).
	ABIVersion uint32
	// Index maps each function name to the index its dispatch export
	// takes.
	Index map[string]uint32
}

// DeviceModules supplies the linked device module of a plugin. It is
// injected: linking runs in the builder, not in the compiler. Safe for
// concurrent use; deterministic for the same functions and versions.
type DeviceModules interface {
	// Module returns the module linking the functions, which are sorted by
	// name, for the plugin with the key.
	Module(pluginKey string, functions []DeviceFunctionRef) (DeviceModule, error)
}

// serverOnlyCapabilities lists the capabilities a device-placed function
// asks for, which only a server function may have (FN-008, FN-052).
func serverOnlyCapabilities(c *schema.FunctionCapabilities) []string {
	if c == nil {
		return nil
	}
	var out []string
	if len(c.HTTP) > 0 {
		out = append(out, "http")
	}
	if len(c.Secrets) > 0 {
		out = append(out, "secrets")
	}
	if c.Claims != nil && *c.Claims {
		out = append(out, "claims")
	}
	if len(c.Functions) > 0 {
		out = append(out, "functions")
	}
	return out
}

// grantOf finds the grant a name refers to in a plugin: the granted
// function, or the alias of a grant.
func grantOf(pl *plugin, name string) *schema.FunctionGrant {
	if pl == nil || pl.doc.Capabilities == nil {
		return nil
	}
	for i := range pl.doc.Capabilities.Functions {
		g := &pl.doc.Capabilities.Functions[i]
		if g.Function == name || g.Alias == name {
			return g
		}
	}
	return nil
}

// functionInfo asks the catalogue about a grant; nil without a catalogue
// or for an unknown function.
func (u *unit) functionInfo(g *schema.FunctionGrant) *FunctionInfo {
	if u.opts.Functions == nil {
		return nil
	}
	info, ok := u.opts.Functions.Function(g.Function, g.Alias)
	if !ok {
		return nil
	}
	return &info
}

// stepFunction is the function an invokeFunction step calls, or nil when
// the reference is not resolved (which checkFunctionRef reports).
func (u *unit) stepFunction(g *graph, st schema.Step) *FunctionInfo {
	grant := grantOf(g.plugin, literalString(st.Input["function"]))
	if grant == nil {
		return nil
	}
	return u.functionInfo(grant)
}

// checkFunctionRef resolves the function of an invokeFunction step: it
// must be granted by the plugin's capabilities and known to the catalogue
// (PLX-7031).
func (u *unit) checkFunctionRef(g *graph, in registry.Input, raw json.RawMessage, c vctx) *value {
	name := literalString(raw)
	if name == "" {
		u.report(c.code, c.file, c.ptr, "input %q names a %s and is written as a literal string", in.Name, in.Ref)
		return nil
	}
	grant := grantOf(g.plugin, name)
	if grant == nil {
		u.report(plxerr.FunctionReferenceUnresolved, c.file, c.ptr, "function %q is not granted by the plugin's capabilities.functions", name)
		return nil
	}
	if u.opts.Functions != nil && u.functionInfo(grant) == nil {
		u.report(plxerr.FunctionReferenceUnresolved, c.file, c.ptr, "function %q is unknown to the app's function catalogue", grant.Function)
		return nil
	}
	u.graph.add(Edge{From: c.from, Kind: EdgeUsesFunction, To: name, File: c.file, Path: c.ptr})
	return &value{kind: fbs.ValueKindString, s: name}
}

// functionInput checks the input of an invokeFunction step against the
// function's input schema (ACT-001, FN-004) and returns its value as the
// step carries it.
func (u *unit) functionInput(g *graph, raw json.RawMessage, c vctx) *value {
	st := g.steps[stepIndex(c.ptr)]
	if info := u.stepFunction(g, st); info != nil && len(info.InputSchema) > 0 {
		if v, ok := decodeJSON(raw); ok {
			c.code = plxerr.FunctionTypeMismatch
			u.matchFunctionValue(c, v, parseFnSchema(info.InputSchema))
		}
	}
	return u.inferred(c, raw)
}

// matchFunctionValue checks a decoded input value against a function type
// and reports each mismatch at the value's pointer.
func (u *unit) matchFunctionValue(c vctx, v any, t *fnType) {
	if t.kind == fnAny {
		return
	}
	if obj, ok := v.(map[string]any); ok && isBinding(obj) {
		u.matchFunctionBinding(c, obj, t)
		return
	}
	if v == nil {
		if !t.nullable {
			u.report(c.code, c.file, c.ptr, "null is not a %s", t)
		}
		return
	}
	switch t.kind {
	case fnBool, fnInt, fnDouble, fnString, fnEnum:
		u.matchFunctionScalar(c, v, t)
	case fnList:
		items, ok := v.([]any)
		if !ok {
			u.report(c.code, c.file, c.ptr, "expected %s", t)
			return
		}
		for i, it := range items {
			u.matchFunctionValue(c.at(strconv.Itoa(i)), it, t.elem)
		}
	case fnMap:
		obj, ok := v.(map[string]any)
		if !ok {
			u.report(c.code, c.file, c.ptr, "expected %s", t)
			return
		}
		for _, k := range sortedKeys(obj) {
			u.matchFunctionValue(c.at(k), obj[k], t.elem)
		}
	case fnObject:
		u.matchFunctionObject(c, v, t)
	}
}

// matchFunctionBinding checks a binding: an expression by its inferred
// type, a translation as a string; any other binding is not judged.
func (u *unit) matchFunctionBinding(c vctx, obj map[string]any, t *fnType) {
	switch {
	case obj["$expr"] != nil:
		if e, ok := u.exprs[c.file+"#"+c.ptr]; ok && e.typ != nil && !t.accepts(e.typ) {
			u.report(c.code, c.file, c.ptr+"/$expr", "expected %s, the expression is %s", t, e.typ)
		}
	case obj["$t"] != nil:
		if t.kind != fnString {
			u.report(c.code, c.file, c.ptr, "a translation is a string, not a %s", t)
		}
	}
}

// matchFunctionScalar checks a literal against a scalar type.
func (u *unit) matchFunctionScalar(c vctx, v any, t *fnType) {
	ok := false
	switch x := v.(type) {
	case bool:
		ok = t.kind == fnBool
	case string:
		ok = t.kind == fnString || t.kind == fnEnum && slices.Contains(t.members, x)
	case json.Number:
		if i, err := x.Float64(); err == nil {
			ok = t.kind == fnDouble || t.kind == fnInt && i == math.Trunc(i)
		}
	}
	if !ok {
		u.report(c.code, c.file, c.ptr, "expected %s", t)
	}
}

// matchFunctionObject checks an object literal: required properties
// present, each property of its type, and no others when the schema is
// closed.
func (u *unit) matchFunctionObject(c vctx, v any, t *fnType) {
	obj, ok := v.(map[string]any)
	if !ok {
		u.report(c.code, c.file, c.ptr, "expected an object")
		return
	}
	for _, name := range sortedKeys(t.required) {
		if _, set := obj[name]; !set {
			u.report(c.code, c.file, c.ptr, "the function input needs the property %q", name)
		}
	}
	for _, k := range sortedKeys(obj) {
		ft, known := t.fields[k]
		switch {
		case known:
			u.matchFunctionValue(c.at(k), obj[k], ft)
		case t.closed:
			u.report(c.code, c.file, c.ptr+plxerr.Pointer(k), "the function input has no property %q", k)
		}
	}
}

// functionOutput declares the output type of an invokeFunction step in
// synth and returns it as a type expression, or "" when the function or
// its schema is unknown. The step may not have run, so the type is
// nullable.
func (t *typer) functionOutput(g *graph, st schema.Step, synth map[string]pxl.TypeSpec) string {
	name := literalString(st.Input["function"])
	info := t.u.stepFunction(g, st)
	declared := t.u.declaredOutput(name, g.plugin)
	if declared != "" && grantOf(g.plugin, name) != nil {
		// The function names the app type of its output (row 136): the step's output has that type, once its
		// output is known to have the same shape.
		if info != nil && len(info.OutputSchema) > 0 {
			t.u.checkDeclaredOutput(g, st, name, declared, info.OutputSchema)
		}
		t.u.fnSteps = noteStep(t.u.fnSteps, g.file, st.ID)
		return declared + "?"
	}
	if info == nil || len(info.OutputSchema) == 0 {
		if t.u.opts.Functions == nil && grantOf(g.plugin, name) != nil {
			t.u.fnUntyped = noteStep(t.u.fnUntyped, g.file, st.ID)
		}
		return ""
	}
	out := parseFnSchema(info.OutputSchema)
	out.nullable = true
	expr := out.typeExpr("PluxFn"+upperFirst(st.ID)+"Out", synth)
	if expr != "" {
		t.u.fnSteps = noteStep(t.u.fnSteps, g.file, st.ID)
	}
	return expr
}

// noteStep records step id of file in steps, creating the maps it needs,
// and returns steps.
func noteStep(steps map[string]map[string]bool, file, id string) map[string]map[string]bool {
	if steps == nil {
		steps = map[string]map[string]bool{}
	}
	if steps[file] == nil {
		steps[file] = map[string]bool{}
	}
	steps[file][id] = true
	return steps
}

// functionOutputUse matches a read of a step's output.
var functionOutputUse = regexp.MustCompile(`\bsteps\.([A-Za-z][A-Za-z0-9]*)\.output\b`)

// readsUntypedOutput reports whether an expression of file reads the
// output of an invokeFunction step that has no type because there is no
// function catalogue.
func (u *unit) readsUntypedOutput(file, src string) bool {
	for _, m := range functionOutputUse.FindAllStringSubmatch(src, -1) {
		if u.fnUntyped[file][m[1]] {
			return true
		}
	}
	return false
}

// mismatchCode is the code of a type mismatch of an expression: PLX-7032
// when the expression reads the output of an invokeFunction step, whose
// type the function's schema gives (ACT-001).
func (u *unit) mismatchCode(c vctx, e *expr) plxerr.Code {
	for _, m := range functionOutputUse.FindAllStringSubmatch(e.src, -1) {
		if u.fnSteps[c.file][m[1]] {
			return plxerr.FunctionTypeMismatch
		}
	}
	return c.code
}

// functions is the checking stage for function grants (FN-008, FN-055):
// what each plugin's grants ask of the catalogue and of the security
// settings, and what each function document of the project declares.
func functions(u *unit) {
	for _, fn := range u.project.Functions {
		if fn.Doc != nil {
			u.checkFunctionDocument(fn)
		}
	}
	if u.opts.Functions == nil {
		return
	}
	for _, pl := range u.plugins {
		if pl.doc.Capabilities == nil {
			continue
		}
		for i := range pl.doc.Capabilities.Functions {
			u.checkGrant(pl, i)
		}
	}
}

// checkFunctionDocument rejects a device-placed function document that
// declares server-only capabilities (FN-008).
func (u *unit) checkFunctionDocument(fn schema.Loaded[schema.FunctionDocument]) {
	if fn.Doc.Placement != schema.PlacementDevice {
		return
	}
	for _, c := range serverOnlyCapabilities(fn.Doc.Capabilities) {
		u.report(plxerr.DeviceFunctionServerCapability, fn.Source.File, plxerr.Pointer("capabilities", c),
			"function %q is placed on the device and so cannot declare %s, a server-only capability", fn.Doc.Name, c)
	}
}

// checkGrant checks one grant of a plugin against the catalogue: it must
// exist, a device-placed function asks for no server capability (PLX-7030)
// and the security settings must allow device placement (PLX-7014).
func (u *unit) checkGrant(pl *plugin, i int) {
	grant := &pl.doc.Capabilities.Functions[i]
	ptr := plxerr.Pointer("capabilities", "functions", strconv.Itoa(i))
	info := u.functionInfo(grant)
	if info == nil {
		u.report(plxerr.FunctionReferenceUnresolved, pl.file, ptr+"/function", "function %q is unknown to the app's function catalogue", grant.Function)
		return
	}
	if info.Placement != schema.PlacementDevice {
		return
	}
	for _, c := range serverOnlyCapabilities(info.Capabilities) {
		u.report(plxerr.DeviceFunctionServerCapability, pl.file, ptr+"/function",
			"function %q is placed on the device and so cannot declare %s, a server-only capability", grant.Function, c)
	}
	if !u.opts.Functions.DeviceFunctionsEnabled() {
		u.report(plxerr.DeviceFunctionsDisabled, pl.file, ptr+"/function",
			"function %q is placed on the device, which the security setting deviceFunctions does not allow", grant.Function)
	}
}

// grantInfos lists, for each function grant of a plugin in document order,
// what the catalogue resolves it to: the version (FN-006), so that the
// device sends the version the release pins, and whether the function
// declares attestation and sca (FN-020). It is nil without a catalogue,
// and zero for a grant the catalogue does not know.
func (u *unit) grantInfos(pl *plugin) []grantInfo {
	if u.opts.Functions == nil || pl.doc.Capabilities == nil {
		return nil
	}
	out := make([]grantInfo, len(pl.doc.Capabilities.Functions))
	for i := range pl.doc.Capabilities.Functions {
		if info := u.functionInfo(&pl.doc.Capabilities.Functions[i]); info != nil {
			out[i] = grantInfo{Version: info.Version, RequiresAttestation: info.RequiresAttestation, RequiresSCA: info.RequiresSCA}
		}
	}
	return out
}

// grantInfo is what a bundle's function grant carries beyond the document.
type grantInfo struct {
	Version                          uint32
	RequiresAttestation, RequiresSCA bool
}

// deviceFunctionsOf lists the device-placed functions a plugin grants,
// sorted by name, with their descriptions. Grants of one function under
// several aliases count once.
func (u *unit) deviceFunctionsOf(pl *plugin) ([]DeviceFunctionRef, map[string]*FunctionInfo) {
	infos := map[string]*FunctionInfo{}
	if u.opts.Functions == nil || pl.doc.Capabilities == nil {
		return nil, infos
	}
	var refs []DeviceFunctionRef
	for i := range pl.doc.Capabilities.Functions {
		grant := &pl.doc.Capabilities.Functions[i]
		info := u.functionInfo(grant)
		if info == nil || info.Placement != schema.PlacementDevice || infos[grant.Function] != nil {
			continue
		}
		infos[grant.Function] = info
		refs = append(refs, DeviceFunctionRef{Name: grant.Function, Version: info.Version})
	}
	slices.SortFunc(refs, func(a, b DeviceFunctionRef) int { return compareStrings(a.Name, b.Name) })
	return refs, infos
}

// compareStrings orders strings bytewise.
func compareStrings(a, b string) int {
	switch {
	case a < b:
		return -1
	case a > b:
		return 1
	}
	return 0
}

// wasmSection adds the plugin's device module to its bundle (FN-051): one
// module linking all its device-placed functions, with the functions it
// exports sorted by name. A plugin without device functions has none.
func (u *unit) wasmSection(o *out, pl *plugin) {
	refs, infos := u.deviceFunctionsOf(pl)
	if len(refs) == 0 {
		return
	}
	if u.opts.ValidateOnly {
		return
	}
	if u.opts.DeviceModules == nil {
		u.report(plxerr.FunctionModuleInvalid, pl.file, "/capabilities/functions", "plugin %q grants device-placed functions, but no device module source is available", pl.key)
		return
	}
	mod, err := u.opts.DeviceModules.Module(pl.key, refs)
	if err != nil {
		u.report(plxerr.FunctionModuleInvalid, pl.file, "/capabilities/functions", "the device module of plugin %q: %v", pl.key, err)
		return
	}
	for _, r := range refs {
		if _, ok := mod.Index[r.Name]; !ok {
			u.report(plxerr.FunctionModuleInvalid, pl.file, "/capabilities/functions", "the device module of plugin %q does not export %q", pl.key, r.Name)
			return
		}
	}
	if max := u.opts.Limits.Get(limits.BundleDeviceFunctionModuleSize); int64(len(mod.Wasm)) > max {
		u.report(plxerr.LimitExceeded, pl.file, "", "the device module has %d bytes, above bundle.deviceFunctionModuleSize = %d", len(mod.Wasm), max)
		return
	}
	o.features[bundle.FeatureWasm] = true
	o.add(bundle.SectionWasm, o.id, encodeWasmModule(o.id, mod, refs, infos))
}

// encodeWasmModule writes the wasm section: the module, its SHA-256, its
// ABI version and the exported functions sorted by name.
func encodeWasmModule(id [16]byte, mod DeviceModule, refs []DeviceFunctionRef, infos map[string]*FunctionInfo) []byte {
	b := flatbuffers.NewBuilder(len(mod.Wasm) + 512)
	sum := sha256.Sum256(mod.Wasm)
	offs := make([]flatbuffers.UOffsetT, len(refs))
	for i, r := range refs {
		name := b.CreateString(r.Name)
		var timeout, memory uint32
		if l := infos[r.Name].Limits; l != nil {
			timeout, memory = optionalU32(l.TimeoutMs), optionalU32(l.MemoryBytes)
		}
		fbs.DeviceFunctionStart(b)
		fbs.DeviceFunctionAddName(b, name)
		fbs.DeviceFunctionAddIndex(b, mod.Index[r.Name])
		fbs.DeviceFunctionAddVersion(b, r.Version)
		fbs.DeviceFunctionAddTimeoutMs(b, timeout)
		fbs.DeviceFunctionAddMemoryBytes(b, memory)
		offs[i] = fbs.DeviceFunctionEnd(b)
	}
	fns := offsetVector(b, offs)
	hash := b.CreateByteVector(sum[:])
	code := b.CreateByteVector(mod.Wasm)
	fbs.WasmModuleStart(b)
	fbs.WasmModuleAddId(b, createUUIDBytes(b, id))
	fbs.WasmModuleAddHash(b, hash)
	fbs.WasmModuleAddModule(b, code)
	fbs.WasmModuleAddAbiVersion(b, mod.ABIVersion)
	fbs.WasmModuleAddFunctions(b, fns)
	return finish(b, fbs.WasmModuleEnd(b), bundle.SectionWasm)
}

// optionalU32 converts an optional limit to the uint32 the table holds; an
// absent limit is 0, the registry default (FN-053).
func optionalU32(v *int64) uint32 {
	if v == nil || *v <= 0 {
		return 0
	}
	return uint32(min(*v, math.MaxUint32)) //nolint:gosec // G115: clamped.
}

// createUUIDBytes writes a UUID given as bytes as a bundle Uuid struct.
func createUUIDBytes(b *flatbuffers.Builder, id [16]byte) flatbuffers.UOffsetT {
	hi, lo := uuidHalves(id)
	return fbs.CreateUuid(b, hi, lo)
}

// declaredOutput is the type a function's document names for its output
// (`outputType`), when the project has the document and the plugin's scope
// declares the type; "" otherwise.
func (u *unit) declaredOutput(name string, pl *plugin) string {
	for _, fn := range u.project.Functions {
		if fn.Doc == nil || fn.Doc.Name != name || fn.Doc.OutputType == "" {
			continue
		}
		if _, ok := u.scopeTypes(pl)[fn.Doc.OutputType]; ok {
			return fn.Doc.OutputType
		}
	}
	return ""
}

// scopeTypes are the types a plugin's expressions may name: the registry's,
// the app's and the plugin's own.
func (u *unit) scopeTypes(pl *plugin) map[string]pxl.TypeSpec {
	out := map[string]pxl.TypeSpec{}
	for _, m := range []map[string]pxl.TypeSpec{u.types.base, u.types.app, u.types.plugin[pl]} {
		maps.Copy(out, m)
	}
	return out
}

// checkDeclaredOutput reports a function whose output does not have the
// shape of the type its document names (FN-004).
func (u *unit) checkDeclaredOutput(g *graph, st schema.Step, name, declared string, schemaText json.RawMessage) {
	fnTypes := map[string]pxl.TypeSpec{}
	out := parseFnSchema(schemaText)
	expr := out.typeExpr("PluxFnOut", fnTypes)
	if expr == "" || !sameShape(expr, fnTypes, declared, u.scopeTypes(g.plugin)) {
		u.report(plxerr.FunctionDeclarationMismatch, g.file, stepPointer(g, st.ID)+plxerr.Pointer("input", "function"),
			"function %q declares its output as %s, but its output has another shape", name, declared)
	}
}

// stepPointer is the JSON pointer of the step with id in its graph.
func stepPointer(g *graph, id string) string {
	i := slices.IndexFunc(g.steps, func(s schema.Step) bool { return s.ID == id })
	return g.ptr + plxerr.Pointer("steps", strconv.Itoa(i))
}

// sameShape reports whether type expression a, with its object and enum
// types in as, has the shape of b with its types in bs: the same fields of
// the same shapes, the same enumeration members, the same nullability.
func sameShape(a string, as map[string]pxl.TypeSpec, b string, bs map[string]pxl.TypeSpec) bool {
	if strings.HasSuffix(a, "?") != strings.HasSuffix(b, "?") {
		return false
	}
	a, b = strings.TrimSuffix(a, "?"), strings.TrimSuffix(b, "?")
	for _, wrap := range [][2]string{{"list<", ">"}, {"map<string,", ">"}} {
		ina, oka := strings.CutPrefix(a, wrap[0])
		inb, okb := strings.CutPrefix(b, wrap[0])
		if oka || okb {
			return oka && okb && sameShape(strings.TrimSuffix(ina, wrap[1]), as, strings.TrimSuffix(inb, wrap[1]), bs)
		}
	}
	sa, namedA := as[a]
	sb, namedB := bs[b]
	if !namedA || !namedB {
		return !namedA && !namedB && a == b
	}
	if len(sa.Enum) > 0 || len(sb.Enum) > 0 {
		return slices.Equal(slices.Sorted(slices.Values(sa.Enum)), slices.Sorted(slices.Values(sb.Enum)))
	}
	if len(sa.Fields) != len(sb.Fields) {
		return false
	}
	for f, ta := range sa.Fields {
		tb, ok := sb.Fields[f]
		if !ok || !sameShape(ta, as, tb, bs) {
			return false
		}
	}
	return true
}
