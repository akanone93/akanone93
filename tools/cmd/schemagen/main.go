// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

// Command schemagen regenerates the code and reference documents derived
// from schema/ (ADR-0025). It runs as part of `make gen`.
package main

import (
	"flag"
	"fmt"
	"io"
	"os"
	"path/filepath"

	"github.com/nightCode42/plux3/tools/internal/codegen"
	"github.com/nightCode42/plux3/tools/internal/registry"
)

// Exit codes: 0 success, 1 invalid source, 2 usage or I/O error.
const (
	exitOK      = 0
	exitInvalid = 1
	exitError   = 2
)

// main delegates to run so that the logic is testable.
func main() {
	os.Exit(run(os.Args[1:], os.Stdout, os.Stderr))
}

// run generates every output under -root and lists the files it changed.
// With -lock-base it instead checks that the committed permanent-ID lock
// keeps every entry of an earlier version of the lock (BND-011).
func run(args []string, stdout, stderr io.Writer) int {
	fs := flag.NewFlagSet("schemagen", flag.ContinueOnError)
	fs.SetOutput(stderr)
	root := fs.String("root", ".", "repository root")
	lockBase := fs.String("lock-base", "", "check the ID lock against this earlier `file` and write nothing")
	bfbs := fs.String("bfbs", "", "also generate the bundle verifier's layout tables from the binary schemas in `dir`")
	ctl := fs.String("control-bfbs", "", "also generate the control document's layout tables from the binary schema in `dir`")
	if err := fs.Parse(args); err != nil || fs.NArg() != 0 {
		return exitError
	}
	if *lockBase != "" {
		return checkLock(*root, *lockBase, stdout, stderr)
	}
	files, err := generate(*root, *bfbs, *ctl)
	if err != nil {
		_, _ = fmt.Fprintln(stderr, "schemagen:", err)
		return exitInvalid
	}
	changed, err := codegen.WriteAll(*root, files)
	if err != nil {
		_, _ = fmt.Fprintln(stderr, "schemagen:", err)
		return exitError
	}
	for _, p := range changed {
		_, _ = fmt.Fprintln(stdout, "schemagen: wrote", p)
	}
	return exitOK
}

// generate runs every generator; the layout tables need the binary
// schemas flatc writes, so they are generated only when bfbs (the bundle
// sections) or ctl (the control document) names them.
func generate(root, bfbs, ctl string) ([]codegen.File, error) {
	steps := []func(root string) ([]codegen.File, error){
		limitsFiles, settingsFiles, modelFiles, registryFiles, pxlFiles, phoneFiles, codegen.NoticeFiles,
	}
	var files []codegen.File
	for _, step := range steps {
		fs, err := step(root)
		if err != nil {
			return nil, err
		}
		files = append(files, fs...)
	}
	for _, layout := range []struct {
		dir    string
		render func(*codegen.FBS) ([]codegen.File, error)
	}{{bfbs, codegen.FBSFiles}, {ctl, codegen.ControlFiles}} {
		if layout.dir == "" {
			continue
		}
		fs, err := layoutFiles(layout.dir, layout.render)
		if err != nil {
			return nil, err
		}
		files = append(files, fs...)
	}
	return files, nil
}

// layoutFiles renders the verifier layout tables of the binary schemas in
// dir.
func layoutFiles(dir string, render func(*codegen.FBS) ([]codegen.File, error)) ([]codegen.File, error) {
	fbs, err := codegen.LoadFBS(dir)
	if err != nil {
		return nil, fmt.Errorf("fbs: %w", err)
	}
	files, err := render(fbs)
	if err != nil {
		return nil, fmt.Errorf("fbs: %w", err)
	}
	return files, nil
}

// limitsFiles generates the limits registry's files.
func limitsFiles(root string) ([]codegen.File, error) {
	limits, err := codegen.LoadLimits(filepath.Join(root, filepath.FromSlash(codegen.LimitsSource)))
	if err != nil {
		return nil, fmt.Errorf("limits: %w", err)
	}
	files, err := codegen.LimitsFiles(limits)
	if err != nil {
		return nil, fmt.Errorf("limits: %w", err)
	}
	return files, nil
}

// settingsFiles generates the security settings registry's files.
func settingsFiles(root string) ([]codegen.File, error) {
	settings, err := codegen.LoadSettings(filepath.Join(root, filepath.FromSlash(codegen.SettingsSource)))
	if err != nil {
		return nil, fmt.Errorf("security settings: %w", err)
	}
	files, err := codegen.SettingsFiles(settings)
	if err != nil {
		return nil, fmt.Errorf("security settings: %w", err)
	}
	return files, nil
}

// modelFiles generates the document model's files.
func modelFiles(root string) ([]codegen.File, error) {
	dir := filepath.Join(root, filepath.FromSlash(codegen.SchemaDir))
	model, err := codegen.LoadModel(dir)
	if err != nil {
		return nil, fmt.Errorf("document model: %w", err)
	}
	schemas, err := codegen.Schemas(dir)
	if err != nil {
		return nil, fmt.Errorf("document model: %w", err)
	}
	files, err := codegen.ModelFiles(model, schemas)
	if err != nil {
		return nil, fmt.Errorf("document model: %w", err)
	}
	profiles, err := codegen.GatewayProfiles(filepath.Join(root, "schema", "ussd", "profiles"))
	if err != nil {
		return nil, fmt.Errorf("gateway profiles: %w", err)
	}
	answer, err := codegen.AnswerSchema(filepath.Join(root, "schema", "ai"))
	if err != nil {
		return nil, fmt.Errorf("answer of a model: %w", err)
	}
	return append(append(files, profiles...), answer), nil
}

// registryFiles generates the action registry's files.
func registryFiles(root string) ([]codegen.File, error) {
	reg, err := registry.Load(root)
	if err != nil {
		return nil, fmt.Errorf("registry: %w", err)
	}
	files, err := codegen.RegistryFiles(reg)
	if err != nil {
		return nil, fmt.Errorf("registry: %w", err)
	}
	return files, nil
}

// pxlFiles generates the PXL tables' files.
func pxlFiles(root string) ([]codegen.File, error) {
	pxl, err := codegen.LoadPXL(root)
	if err != nil {
		return nil, fmt.Errorf("pxl: %w", err)
	}
	files, err := codegen.PXLFiles(pxl)
	if err != nil {
		return nil, fmt.Errorf("pxl: %w", err)
	}
	return files, nil
}

// phoneFiles generates the phone metadata's files.
func phoneFiles(root string) ([]codegen.File, error) {
	phone, err := codegen.LoadPhone(root)
	if err != nil {
		return nil, fmt.Errorf("phone: %w", err)
	}
	files, err := codegen.PhoneFiles(phone)
	if err != nil {
		return nil, fmt.Errorf("phone: %w", err)
	}
	return files, nil
}

// checkLock fails unless the lock under root keeps every entry of base.
func checkLock(root, base string, stdout, stderr io.Writer) int {
	old, err := registry.ReadLock(base)
	if err != nil {
		_, _ = fmt.Fprintln(stderr, "schemagen: lock base:", err)
		return exitError
	}
	cur, err := registry.ReadLock(filepath.Join(root, filepath.FromSlash(registry.LockFile)))
	if err != nil {
		_, _ = fmt.Fprintln(stderr, "schemagen:", err)
		return exitInvalid
	}
	if err := cur.CheckAppendOnly(old); err != nil {
		_, _ = fmt.Fprintln(stderr, "schemagen:", err)
		return exitInvalid
	}
	_, _ = fmt.Fprintf(stdout, "schemagen: %s keeps all %d entries of %s\n", registry.LockFile, len(old.IDs), base)
	return exitOK
}
