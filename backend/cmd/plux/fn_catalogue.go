// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package main

import (
	"context"
	"fmt"
	"os"
	"path/filepath"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/builder"
	"github.com/nightCode42/plux3/backend/internal/compiler"
	"github.com/nightCode42/plux3/backend/internal/localproject"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
)

// builtDir is where `plux fn build` wrote the output of a function.
func builtDir(project, name string) string {
	return filepath.Join(crateDir(project, name), filepath.FromSlash(outputDir))
}

// localModules links the device functions of a plugin from the local build
// output, for plux build.
type localModules struct {
	e       env
	ctx     context.Context //nolint:containedctx // the compiler's interface has no context to pass.
	project string
}

var _ compiler.DeviceModules = localModules{}

// Module implements compiler.DeviceModules (FN-051). One function is its
// own module, which `plux fn build` wrote. Several are linked from their
// crates by the local toolchain, as `plux fn build` builds one, so that
// needs the Rust toolchain, the SDK and the crates in functions/<name>/.
func (m localModules) Module(pluginKey string, refs []compiler.DeviceFunctionRef) (compiler.DeviceModule, error) {
	if len(refs) == 1 {
		name := refs[0].Name
		wasm, err := os.ReadFile(filepath.Join(builtDir(m.project, name), moduleName)) //nolint:gosec // G304: the developer's own build output.
		if err != nil {
			return compiler.DeviceModule{}, localproject.MissingBuild(name) //nolint:wrapcheck // the shared helper names the file or the input
		}
		return compiler.DeviceModule{Wasm: wasm, ABIVersion: builder.ABIVersion, Index: map[string]uint32{name: 0}}, nil
	}
	names := make([]string, len(refs))
	for i, r := range refs {
		names[i] = r.Name
	}
	mod, err := m.e.linkFunctions(m.ctx, m.project, names)
	if err != nil {
		return compiler.DeviceModule{}, fmt.Errorf("link %s for plugin %s: %w", strings.Join(names, ", "), pluginKey, err)
	}
	return mod, nil
}

// linkFunctions links the crates of several device functions into one
// module with the local toolchain, the way the builder role links them on the
// server (FN-051). names are sorted.
func (e env) linkFunctions(ctx context.Context, project string, names []string) (compiler.DeviceModule, error) {
	set := limits.Defaults()
	b, closeBuilder, err := e.localBuilder(ctx, "", set)
	if err != nil {
		return compiler.DeviceModule{}, err
	}
	defer closeBuilder()
	sources := make([]builder.FunctionSource, 0, len(names))
	for _, name := range names {
		src, _, err := e.readCrate(ctx, project, name, "", set)
		if err != nil {
			return compiler.DeviceModule{}, err
		}
		sources = append(sources, src)
	}
	artifact, err := b.Build(ctx, sources, builder.Options{})
	if err != nil {
		return compiler.DeviceModule{}, fmt.Errorf("build: %w", err)
	}
	index := make(map[string]uint32, len(artifact.Functions))
	for _, f := range artifact.Functions {
		index[f.Name] = uint32(f.Index) //nolint:gosec // G115: an index is small and non-negative.
	}
	return compiler.DeviceModule{Wasm: artifact.Module, ABIVersion: uint32(artifact.ABIVersion), Index: index}, nil //nolint:gosec // G115: the ABI version is small and positive.
}
