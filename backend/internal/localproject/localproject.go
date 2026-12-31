// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

// Package localproject compiles a project directory without a server, for the
// command-line programs (CLI-005).
package localproject

import (
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"io/fs"
	"os"
	"path/filepath"
	"slices"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/builder"
	"github.com/nightCode42/plux3/backend/internal/buildinfo"
	"github.com/nightCode42/plux3/backend/internal/cliio"
	"github.com/nightCode42/plux3/backend/internal/compiler"
	"github.com/nightCode42/plux3/backend/internal/pluxv1"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema"
)

// Files `plux fn build` writes beside the module, which the offline
// catalogue reads.
const (
	InputSchemaFile  = "input.schema.json"
	OutputSchemaFile = "output.schema.json"
)

// LocalVersion is the version of every function offline: the one local
// build. Versions are a server concept (FN-006), so a bundle built offline
// pins this one.
const LocalVersion = 1

// Catalogue is the function catalogue of an offline compilation
// (CLI-005): the function documents of the project's functions/<name>/ and
// the schemas `plux fn build` derived from their Rust types (FN-004). It
// has no deployed versions, so every alias resolves to the one local build,
// and no security profile, so device placement is allowed; the server
// judges both when the project is published (FN-055). It is read once and
// never changed, so it is safe for concurrent use.
type Catalogue struct {
	infos map[string]compiler.FunctionInfo
}

var _ compiler.FunctionCatalogue = (*Catalogue)(nil)

// Function implements compiler.FunctionCatalogue.
func (c *Catalogue) Function(name, _ string) (compiler.FunctionInfo, bool) {
	info, ok := c.infos[name]
	return info, ok
}

// DeviceFunctionsEnabled implements compiler.FunctionCatalogue.
func (*Catalogue) DeviceFunctionsEnabled() bool { return true }

// OutputDir is where `plux fn build` writes the output of a function, below
// the function's own directory.
const OutputDir = "target/plux"

// BuiltDir is where `plux fn build` wrote the output of a function.
func BuiltDir(project, name string) string {
	return filepath.Join(project, "functions", name, filepath.FromSlash(OutputDir))
}

// MissingBuild is the error of a function whose build output is absent.
func MissingBuild(name string) error {
	return fmt.Errorf("function %s has no build output: run plux fn build %s", name, name)
}

// Load reads the functions of a project directory. A function
// with a document but no build output makes the project unusable offline,
// and every such function is named. A document that cannot be read is left
// out for the compiler to report.
func Load(project string) (*Catalogue, error) {
	cat := &Catalogue{infos: map[string]compiler.FunctionInfo{}}
	entries, err := os.ReadDir(filepath.Join(project, "functions"))
	if errors.Is(err, fs.ErrNotExist) {
		return cat, nil
	}
	if err != nil {
		return nil, fmt.Errorf("read the functions of %s: %w", project, err)
	}
	var missing []error
	for _, entry := range entries {
		if !entry.IsDir() {
			continue
		}
		info, name, ok := readLocalFunction(project, entry.Name())
		if !ok {
			continue
		}
		if info.InputSchema == nil {
			missing = append(missing, MissingBuild(name))
			continue
		}
		cat.infos[name] = info
	}
	if len(missing) > 0 {
		return nil, errors.Join(missing...)
	}
	return cat, nil
}

// readLocalFunction describes the function in functions/<dir>/. ok is false
// when the directory holds no readable function document. The schemas are
// nil when the function was not built.
func readLocalFunction(project, dir string) (info compiler.FunctionInfo, name string, ok bool) {
	data, err := os.ReadFile(filepath.Join(project, "functions", dir, builder.DeclarationFile)) //nolint:gosec // G304: the developer's own project.
	if err != nil {
		return info, "", false
	}
	var doc struct {
		schema.FunctionDocument
		Attestation bool `json:"attestation"`
		SCA         bool `json:"sca"`
	}
	if json.Unmarshal(data, &doc) != nil || doc.Name == "" {
		return info, "", false
	}
	info = compiler.FunctionInfo{
		Placement: doc.Placement, Capabilities: doc.Capabilities, Limits: doc.Limits, Version: LocalVersion,
		RequiresAttestation: doc.Attestation, RequiresSCA: doc.SCA,
	}
	built := BuiltDir(project, dir)
	in, inErr := os.ReadFile(filepath.Join(built, InputSchemaFile))    //nolint:gosec // G304: the developer's own build output.
	out, outErr := os.ReadFile(filepath.Join(built, OutputSchemaFile)) //nolint:gosec // G304: the developer's own build output.
	if inErr != nil || outErr != nil {
		return info, doc.Name, true
	}
	info.InputSchema, info.OutputSchema = in, out
	return info, doc.Name, true
}

// Unlinked stands in for the device modules where the bundles are
// not kept (validate, codegen and the checks of other commands): the
// compiler needs a module source to finish a plugin that grants a device
// function, but nothing is written, so an empty module is enough.
type Unlinked struct{}

// emptyModule is the smallest valid WebAssembly module: the header alone.
var emptyModule = []byte{0x00, 'a', 's', 'm', 0x01, 0x00, 0x00, 0x00}

// Module implements compiler.DeviceModules.
func (Unlinked) Module(_ string, refs []compiler.DeviceFunctionRef) (compiler.DeviceModule, error) {
	index := make(map[string]uint32, len(refs))
	for i, r := range refs {
		index[r.Name] = uint32(i) //nolint:gosec // G115: a plugin grants few functions.
	}
	return compiler.DeviceModule{Wasm: slices.Clone(emptyModule), ABIVersion: builder.ABIVersion, Index: index}, nil
}

// Options returns the compiler options of the CLI: the registry's
// default limits and this binary's version (CMP-005).
func Options(dev bool) compiler.Options {
	opts := compiler.DefaultOptions()
	opts.Version = buildinfo.Get().Version
	if dev {
		opts.Mode = compiler.Development
	}
	return opts
}

// Compile compiles a project directory offline (CLI-005) with the
// function catalogue of its functions/ directory. modules supplies the
// device modules; nil packs none, which is enough where the bundles are
// not kept.
func Compile(dir string, dev bool, modules compiler.DeviceModules) (*compiler.Result, error) {
	cat, err := Load(dir)
	if err != nil {
		return nil, err
	}
	opts := Options(dev)
	opts.Functions = cat
	opts.DeviceModules = modules
	if modules == nil {
		opts.DeviceModules = Unlinked{}
	}
	return compiler.Compile(os.DirFS(dir), opts), nil
}

// Report is the --json output of validate and build.
type Report struct {
	OK          bool               `json:"ok"`
	Errors      int                `json:"errors"`
	Warnings    int                `json:"warnings"`
	Bundles     []Bundle           `json:"bundles,omitempty"`
	Diagnostics plxerr.Diagnostics `json:"diagnostics"`
}

// Bundle describes a written bundle.
type Bundle struct {
	Role        string   `json:"role"` // "app" or "plugin"
	Key         string   `json:"key"`
	ID          string   `json:"id"`
	Development bool     `json:"development"`
	File        string   `json:"file"`
	SourceMap   string   `json:"sourceMap,omitempty"`
	Size        int      `json:"size"`
	Hash        string   `json:"hash"`
	Features    []string `json:"features"`
}

// Print prints the diagnostics and written bundles and returns the exit
// code: 1 when an error was reported.
func Print(diags plxerr.Diagnostics, bundles []Bundle, jsonOut bool, stdout, stderr io.Writer) int {
	rep := Report{
		OK: !diags.HasErrors(), Errors: diags.Count(plxerr.SeverityError), Warnings: diags.Count(plxerr.SeverityWarning),
		Bundles: bundles, Diagnostics: diags,
	}
	if rep.Diagnostics == nil {
		rep.Diagnostics = plxerr.Diagnostics{}
	}
	if jsonOut {
		enc := json.NewEncoder(stdout)
		enc.SetIndent("", "  ")
		if err := enc.Encode(rep); err != nil {
			_, _ = fmt.Fprintf(stderr, "plux: %v\n", err)
			return cliio.ExitFailed
		}
	} else {
		for _, d := range diags {
			_, _ = fmt.Fprintln(stderr, d.String())
		}
		for _, b := range bundles {
			_, _ = fmt.Fprintf(stdout, "%s  %s (%d bytes)\n", b.Hash, b.File, b.Size)
		}
		_, _ = fmt.Fprintf(stderr, "%d errors, %d warnings\n", rep.Errors, rep.Warnings)
	}
	if !rep.OK {
		return cliio.ExitFailed
	}
	return cliio.ExitOK
}

// DiagnosticsLine joins diagnostics as " CODE: message;" for one error line.
func DiagnosticsLine(ds []*pluxv1.Diagnostic) string {
	var b strings.Builder
	for _, d := range ds {
		fmt.Fprintf(&b, " %s: %s;", d.GetCode(), d.GetMessage())
	}
	return strings.TrimSuffix(b.String(), ";")
}
