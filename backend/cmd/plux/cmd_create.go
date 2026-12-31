// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package main

import (
	"context"
	"encoding/hex"
	"errors"
	"flag"
	"fmt"
	"io/fs"
	"os"
	"os/exec"
	"path/filepath"
	"strings"

	"connectrpc.com/connect"

	"github.com/nightCode42/plux3/backend/internal/bundle"
	"github.com/nightCode42/plux3/backend/internal/bundle/fbs"
	"github.com/nightCode42/plux3/backend/internal/cliio"
	"github.com/nightCode42/plux3/backend/internal/codegen"
	"github.com/nightCode42/plux3/backend/internal/generator"
	"github.com/nightCode42/plux3/backend/internal/pluxv1"
)

// createFlags are plux create's flags beyond the server's.
type createFlags struct {
	env, channel, out, zip, remote, branch       *string
	name, applicationID, bundleID, version, icon *string
	splash, pluxPath, router                     *string
}

func registerCreate(set *flag.FlagSet) createFlags {
	return createFlags{
		env:           set.String("env", "production", "the environment `key` the app syncs from"),
		channel:       set.String("channel", "production", "the channel `key` whose release is embedded"),
		out:           set.String("out", "", "write the project into this new or empty `directory`"),
		zip:           set.String("zip", "", "write the project as this zip `file`"),
		remote:        set.String("git", "", "commit the project and push it to this Git `remote` with your own git"),
		branch:        set.String("branch", "main", "the `branch` --git pushes"),
		name:          set.String("name", "", "the app's display `name` (default the app's name)"),
		applicationID: set.String("application-id", "", "the Android application `ID` (default com.example.<package>)"),
		bundleID:      set.String("bundle-id", "", "the iOS bundle `ID` (default the application ID)"),
		version:       set.String("version", "1.0.0+1", "the app's `version`, major.minor.patch+build"),
		icon:          set.String("icon", "", "the icon, a square PNG `file` of 1024 to 4096 pixels (default a generated icon)"),
		splash:        set.String("splash", "#FFFFFF", "the launch screen's `colour`, #RRGGBB"),
		pluxPath:      set.String("plux-path", "", "depend on plux_flutter at this `directory` instead of its release (development, CI)"),
		router:        set.String("router", "none", "the `router` the navigation runs on: none, go_router or auto_route"),
	}
}

// create generates the Flutter project of a no-code app (GEN-001,
// ADR-0024): the shell from the app's release and the flags, the release
// itself embedded as its baseline, written to a directory, a zip or a Git
// remote (GEN-003).
func (e env) create(args []string) int {
	var c common
	set := flag.NewFlagSet("create", flag.ContinueOnError)
	c.register(set, true)
	f := registerCreate(set)
	rest, code, ok := parse(set, args, e.stderr, "Usage: plux create <app> --out dir | --zip file | --git remote [--branch name] [flags]\n\n"+
		"Generates a ready-to-build Flutter project for a Plux app: its name, identifiers,\n"+
		"icons, splash, permissions from its plugins' device APIs, push and deep links, the\n"+
		"runtime wired in with the environment's root keys, the channel's release embedded,\n"+
		"build scripts and CI templates for signed releases. --router runs the navigation on\n"+
		"plux_go_router or plux_auto_route. --git commits and pushes with your own git and\n"+
		"credentials; nothing is stored.", 1)
	if !ok {
		return code
	}
	outputs := 0
	for _, o := range []string{*f.out, *f.zip, *f.remote} {
		if o != "" {
			outputs++
		}
	}
	if outputs != 1 {
		return e.fail("create", usageError("give exactly one of --out, --zip and --git"))
	}
	if err := generator.CheckRouter(*f.router); err != nil {
		return e.fail("create", usageError(err.Error()))
	}
	if *f.remote != "" {
		if err := generator.CheckGitTarget(*f.remote, *f.branch); err != nil {
			return e.fail("create", usageError(err.Error()))
		}
	}
	c.app = rest[0]
	if err := c.resolve(); err != nil {
		return e.fail("create", err)
	}
	cl, err := e.connect(c, true)
	if err != nil {
		return e.fail("create", err)
	}
	ctx := context.Background()
	app, err := findApp(ctx, cl, c.app)
	if err != nil {
		return e.fail("create", err)
	}
	c.app = app.GetId()
	in, base, err := projectInput(ctx, cl, c, *f.env, *f.channel)
	if err != nil {
		return e.fail("create", err)
	}
	pkg := generator.PackageName(app.GetKey())
	if err := f.apply(&in, pkg, app.GetKey(), app.GetId(), c.server); err != nil {
		return e.fail("create", err)
	}
	files, err := generator.Generate(in)
	if err != nil {
		return e.fail("create", err)
	}
	where, err := deliver(ctx, files, pkg, *f.out, *f.zip, *f.remote, *f.branch)
	if err != nil {
		return e.fail("create", err)
	}
	text := fmt.Sprintf("Generated %s (%d files) with release %d embedded: %s.\n", pkg, len(files), base.Sequence, where)
	if len(in.DevKeys) == 0 {
		text += fmt.Sprintf("The app has no %s key yet, so its debug builds cannot pair with a dev session; run plux create again once it has one.\n", generator.DevEnvironment)
	}
	return e.emit(c.json, map[string]any{"package": pkg, "files": len(files), "release": base.Sequence, "output": where, "devKeys": len(in.DevKeys)}, text)
}

// devKeys returns the keys of the app's development environment, which the
// generated project's debug builds verify Studio's dev bundles with
// (DEV-040); none when the app has no such environment, or only a
// production one, whose keys a dev session never uses (SEC-056).
func devKeys(ctx context.Context, cl *clients, app string) ([]codegen.RootKey, error) {
	envs, err := cl.app.ListEnvironments(ctx, connect.NewRequest(&pluxv1.ListEnvironmentsRequest{AppId: app, Page: &pluxv1.Page{PageSize: 1000}}))
	if err != nil {
		return nil, err //nolint:wrapcheck // reported as is
	}
	for _, en := range envs.Msg.GetEnvironments() {
		if en.GetKey() != generator.DevEnvironment || en.GetProduction() {
			continue
		}
		keys, err := cl.manifest.GetRootKeys(ctx, connect.NewRequest(&pluxv1.GetRootKeysRequest{AppId: app, Environment: en.GetKey()}))
		if err != nil {
			return nil, err //nolint:wrapcheck // reported as is
		}
		out := make([]codegen.RootKey, 0, len(keys.Msg.GetKeys()))
		for _, k := range keys.Msg.GetKeys() {
			out = append(out, codegen.RootKey{KeyID: k.GetKeyId(), Algorithm: k.GetAlgorithm(), Role: k.GetRole(), PublicKey: k.GetPublicKey()})
		}
		return out, nil
	}
	return nil, nil
}

// apply sets what the flags give on the shell read from the release.
func (f createFlags) apply(in *generator.Input, pkg, key, appID, server string) error {
	in.Spec.Name = firstOf(*f.name, in.Spec.Name, key)
	in.Spec.Package = pkg
	in.Spec.ApplicationID = firstOf(*f.applicationID, "com.example."+pkg)
	in.Spec.BundleID = firstOf(*f.bundleID, in.Spec.ApplicationID)
	in.Spec.AppVersion = *f.version
	in.Spec.SplashColor = *f.splash
	in.Spec.Router = *f.router
	in.Spec.Plux = generator.PluxSource{AppKey: key, AppID: appID, Endpoint: server, Environment: *f.env, Channel: *f.channel, EntryRoute: in.Spec.Plux.EntryRoute}
	in.PluxPath = *f.pluxPath
	if *f.icon != "" {
		icon, err := os.ReadFile(*f.icon) //nolint:gosec // the developer's own file
		if err != nil {
			return fmt.Errorf("read the icon: %w", err)
		}
		in.Icon = icon
	}
	return nil
}

// createInput reads the shell's settings from the pulled release — the
// app's name, entry route, push and deep links, and the device APIs its
// plugins request — and loads the release as the project's baseline.
func createInput(dir string, base baseline) (generator.Input, error) {
	var in generator.Input
	tree, err := readTree(dir)
	if err != nil {
		return in, err
	}
	in.Baseline = tree
	for _, b := range base.Bundles {
		meta, err := bundleMeta(tree[b.File])
		if err != nil {
			return in, fmt.Errorf("bundle %s: %w", b.File, err)
		}
		shellFrom(meta, &in.Spec)
	}
	if in.Spec.Plux.EntryRoute == "" {
		return in, errors.New("the app names no entry route, which the generated app opens")
	}
	for _, k := range base.Keys {
		key, err := hex.DecodeString(k.PublicKey)
		if err != nil {
			return in, fmt.Errorf("key %s: %w", k.KeyID, err)
		}
		in.Keys = append(in.Keys, codegen.RootKey{KeyID: k.KeyID, Algorithm: k.Algorithm, Role: k.Role, PublicKey: key})
	}
	return in, nil
}

// projectInput pulls the channel's release into a directory of its own and
// reads the project's input from it: the shell, the release, its keys and
// the development keys.
func projectInput(ctx context.Context, cl *clients, c common, env, channel string) (generator.Input, baseline, error) {
	pulled, err := os.MkdirTemp("", "plux-create-")
	if err != nil {
		return generator.Input{}, baseline{}, fmt.Errorf("create a directory for the release: %w", err)
	}
	defer func() { _ = os.RemoveAll(pulled) }()
	base, sealed, err := pullBaseline(ctx, cl, c, env, channel, pulled, false, true)
	if err != nil {
		return generator.Input{}, baseline{}, err
	}
	in, err := createInput(pulled, base)
	if err != nil {
		return generator.Input{}, baseline{}, err
	}
	if sealed {
		// The shell is read from the bundles, but a confidential release is not embedded: the project gets its
		// keys alone and syncs the release on first launch, as Studio's download does (build log row 294).
		in.Baseline = keysOnly(in.Baseline)
	}
	if in.DevKeys, err = devKeys(ctx, cl, c.app); err != nil {
		return generator.Input{}, baseline{}, err
	}
	return in, base, nil
}

// readTree reads every file under dir, by slash path.
func readTree(dir string) (map[string][]byte, error) {
	out := map[string][]byte{}
	err := filepath.WalkDir(dir, func(p string, d fs.DirEntry, err error) error {
		if err != nil || d.IsDir() {
			return err
		}
		rel, err := filepath.Rel(dir, p)
		if err != nil {
			return err //nolint:wrapcheck // wrapped below
		}
		data, err := os.ReadFile(p) //nolint:gosec // the release just pulled
		if err != nil {
			return err //nolint:wrapcheck // wrapped below
		}
		out[filepath.ToSlash(rel)] = data
		return nil
	})
	if err != nil {
		return nil, fmt.Errorf("read the release: %w", err)
	}
	return out, nil
}

// shellFrom adds what a bundle's meta says about the shell: an app
// bundle's name, entry route, push and deep links, a plugin bundle's
// device APIs.
func shellFrom(meta *fbs.Meta, s *generator.ShellSpec) {
	if meta.Kind() != fbs.BundleKindApp {
		if caps := meta.Capabilities(nil); caps != nil {
			for i := range caps.DeviceApisLength() {
				s.DeviceAPIs = append(s.DeviceAPIs, string(caps.DeviceApis(i)))
			}
		}
		return
	}
	s.Name = string(meta.Name())
	s.Plux.EntryRoute = string(meta.EntryRoute())
	if p := meta.Push(nil); p != nil {
		s.Push = p.Enabled()
	}
	if links := meta.DeepLinks(nil); links != nil {
		for i := range links.HostsLength() {
			s.DeepLinkHosts = append(s.DeepLinkHosts, string(links.Hosts(i)))
		}
		for i := range links.SchemesLength() {
			s.DeepLinkSchemes = append(s.DeepLinkSchemes, string(links.Schemes(i)))
		}
	}
}

// bundleMeta is a bundle's meta section.
func bundleMeta(data []byte) (*fbs.Meta, error) {
	b, err := bundle.ReadStructure(data)
	if err != nil {
		return nil, fmt.Errorf("read: %w", err)
	}
	for _, s := range b.Sections {
		if s.Kind == bundle.SectionMeta {
			return fbs.GetRootAsMeta(s.Data, 0), nil
		}
	}
	return nil, errors.New("no meta section")
}

// deliver writes the project to the one output given (GEN-003).
func deliver(ctx context.Context, files []generator.File, pkg, out, zipFile, remote, branch string) (string, error) {
	switch {
	case out != "":
		return out, generator.WriteDir(out, files) //nolint:wrapcheck // its errors name the path
	case zipFile != "":
		data, err := generator.Zip(pkg, files)
		if err != nil {
			return "", err //nolint:wrapcheck // its errors say what failed
		}
		return zipFile, cliio.WriteFile(zipFile, data) //nolint:wrapcheck // the shared helper names the file or the input
	}
	// Checked again here, where git runs: a remote or branch git would
	// read as an option never reaches it (GEN-003).
	if err := generator.CheckGitTarget(remote, branch); err != nil {
		return "", err //nolint:wrapcheck // its errors name the value
	}
	dir, err := os.MkdirTemp("", "plux-create-git-")
	if err != nil {
		return "", fmt.Errorf("create a work tree: %w", err)
	}
	defer func() { _ = os.RemoveAll(dir) }()
	if err := generator.WriteDir(dir, files); err != nil {
		return "", err //nolint:wrapcheck // its errors name the path
	}
	// The developer's own git, as a subprocess with arguments and never a
	// shell; it uses their identity and credential helpers.
	for _, args := range [][]string{
		{"init", "--quiet", "--initial-branch", branch},
		{"add", "--all"},
		{"commit", "--quiet", "--message", "Generate the Flutter project with plux create"},
		{"push", "--quiet", "--", remote, "HEAD:refs/heads/" + branch},
	} {
		cmd := exec.CommandContext(ctx, "git", args...) //nolint:gosec // G204: git with fixed subcommands and the developer's remote and branch
		cmd.Dir = dir
		cmd.Env = ownRepository(os.Environ())
		if msg, err := cmd.CombinedOutput(); err != nil {
			return "", fmt.Errorf("git %s: %w\n%s", args[0], err, msg)
		}
	}
	return remote + " " + branch, nil
}

// ownRepository is env without the variables that point git at a
// repository (`git rev-parse --local-env-vars`), which a git hook exports:
// the project is committed in its own work tree, never in the repository
// of whatever runs plux.
func ownRepository(env []string) []string {
	out := make([]string, 0, len(env))
	for _, kv := range env {
		name, _, _ := strings.Cut(kv, "=")
		switch name {
		case "GIT_ALTERNATE_OBJECT_DIRECTORIES", "GIT_CONFIG", "GIT_CONFIG_PARAMETERS", "GIT_CONFIG_COUNT",
			"GIT_OBJECT_DIRECTORY", "GIT_DIR", "GIT_WORK_TREE", "GIT_IMPLICIT_WORK_TREE", "GIT_GRAFT_FILE",
			"GIT_INDEX_FILE", "GIT_NO_REPLACE_OBJECTS", "GIT_REPLACE_REF_BASE", "GIT_PREFIX",
			"GIT_SHALLOW_FILE", "GIT_COMMON_DIR":
			continue
		}
		out = append(out, kv)
	}
	return out
}

// keysOnly is the part of a pulled baseline a confidential release embeds:
// its keys and root, never its bundles, assets or baseline.json.
func keysOnly(tree map[string][]byte) map[string][]byte {
	out := map[string][]byte{}
	for _, name := range []string{"keys.json", "root.json"} {
		if data, ok := tree[name]; ok {
			out[name] = data
		}
	}
	return out
}
