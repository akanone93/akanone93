// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package main

import (
	"bytes"
	"context"
	"encoding/base64"
	"encoding/hex"
	"encoding/json"
	"errors"
	"flag"
	"fmt"
	"io"
	"io/fs"
	"net/http"
	"os"
	"path/filepath"
	"slices"
	"strconv"
	"strings"
	"time"

	"connectrpc.com/connect"

	embedded "github.com/nightCode42/plux3/backend/internal/baseline"
	"github.com/nightCode42/plux3/backend/internal/bundle"
	"github.com/nightCode42/plux3/backend/internal/cliio"
	"github.com/nightCode42/plux3/backend/internal/localproject"
	"github.com/nightCode42/plux3/backend/internal/pluxv1"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/jcs"
)

// maxDocumentDepth bounds JSON nesting when comparing documents.
const maxDocumentDepth = 64

// init records a project's server, organisation and app in plux.json.
func (e env) initProject(args []string) int {
	var c common
	set := flag.NewFlagSet("init", flag.ContinueOnError)
	c.register(set, true)
	envKey := set.String("env", "development", "the environment `key` publishes go to")
	pkgs := set.String("packages", "", "in a Flutter app, the optional Plux `packages` to add, comma-separated")
	projectDir := set.String("project", "", "in a Flutter app, the Plux project `dir` whose device actions name the packages to add")
	if _, code, ok := parse(set, args, e.stderr, "Usage: plux init --server url --org id --app id-or-key [-C dir] [--env key] [--packages names] [--project dir] [--json]\n\n"+
		"In a Plux project, writes plux.json, which names the server, organisation and app of the\n"+
		"project; it holds no secret. In a Flutter app (a pubspec.yaml on the Flutter SDK), sets\n"+
		"the app up as a Plux host: plux_flutter and a router adapter in pubspec.yaml, plux.yaml,\n"+
		"lib/plux/plux_options.g.dart with the environment's root keys, and the runtime's start\n"+
		"in lib/main.dart when main only calls runApp; then the server checks of plux doctor.\n"+
		"The optional packages the app uses (--packages, and those the device actions and widgets\n"+
		"of the project at --project need) are added to pubspec.yaml and registered in the\n"+
		"configuration.\n"+
		"Running it again changes nothing; run it with other values to point the project at\n"+
		"another server, organisation or app (with another server, pass --app too).", 0); !ok {
		return code
	}
	host, err := dirKind(c.dir)
	if err != nil {
		return e.fail("init", err)
	}
	if host {
		names, err := hostPackages(*pkgs, *projectDir)
		if err != nil {
			return e.fail("init", err)
		}
		return e.initHost(c, *envKey, names)
	}
	if *pkgs != "" || *projectDir != "" {
		return e.fail("init", usageError("--packages and --project apply to a Flutter app, not a Plux project"))
	}
	old, err := c.readProject()
	if err != nil {
		return e.fail("init", err)
	}
	if err := c.repoint(old); err != nil {
		return e.fail("init", err)
	}
	cl, err := e.connect(c, true)
	if err != nil {
		return e.fail("init", err)
	}
	app, err := findApp(context.Background(), cl, c.app)
	if err != nil {
		return e.fail("init", err)
	}
	p := projectConfig{Server: c.server, Organization: firstOf(c.org, app.GetOrganizationId()), App: app.GetId(), Environment: *envKey}
	data, _ := json.MarshalIndent(p, "", "  ")
	path := filepath.Join(c.dir, projectFile)
	if err := os.WriteFile(path, append(data, '\n'), 0o644); err != nil { //nolint:gosec // G306: project configuration, no secret.
		return e.fail("init", err)
	}
	if old.App != "" && (old.Server != p.Server || old.Organization != p.Organization || old.App != p.App) {
		return e.emit(c.json, p, fmt.Sprintf("Pointed %s at app %s on %s (it named app %s on %s).", path, app.GetKey(), p.Server, old.App, old.Server))
	}
	return e.emit(c.json, p, "Wrote "+path+" for app "+app.GetKey()+".")
}

// repoint resolves init's server, organisation and app over the plux.json the project already has (old). The
// organisation and app a plux.json names belong to its server: pointing the project at another server takes them from
// the flags and the environment only, and needs --app (#280).
func (c *common) repoint(old projectConfig) error {
	given := *c
	if err := c.resolve(); err != nil {
		return err
	}
	if old.Server != "" && strings.TrimSuffix(old.Server, "/") != c.server {
		c.org = firstOf(given.org, os.Getenv(orgEnv))
		c.app = given.app
		if c.app == "" {
			return usageError(c.project + " names an app on " + old.Server + ": pass --app to point the project at " + c.server)
		}
	}
	return needApp(*c)
}

// findApp resolves an app by ID or key.
func findApp(ctx context.Context, cl *clients, idOrKey string) (*pluxv1.App, error) {
	res, err := cl.app.ListApps(ctx, connect.NewRequest(&pluxv1.ListAppsRequest{Page: &pluxv1.Page{PageSize: 1000}}))
	if err != nil {
		return nil, err //nolint:wrapcheck // reported as is
	}
	for _, a := range res.Msg.GetApps() {
		if a.GetId() == idOrKey || a.GetKey() == idOrKey {
			return a, nil
		}
	}
	return nil, fmt.Errorf("no app %q in this organisation", idOrKey)
}

// environmentID resolves an environment key of the app.
func environmentID(ctx context.Context, cl *clients, app, key string) (string, error) {
	res, err := cl.app.ListEnvironments(ctx, connect.NewRequest(&pluxv1.ListEnvironmentsRequest{AppId: app, Page: &pluxv1.Page{PageSize: 1000}}))
	if err != nil {
		return "", err //nolint:wrapcheck // reported as is
	}
	for _, en := range res.Msg.GetEnvironments() {
		if en.GetKey() == key || en.GetId() == key {
			return en.GetId(), nil
		}
	}
	return "", usageError("the app has no environment " + strconv.Quote(key))
}

// doctor checks the setup, step by step, and fails when a step does.
func (e env) doctor(args []string) int {
	var c common
	set := flag.NewFlagSet("doctor", flag.ContinueOnError)
	c.register(set, true)
	if _, code, ok := parse(set, args, e.stderr, "Usage: plux doctor [-C dir] [--json]\n\nChecks the project, the server, the credential and the app.", 0); !ok {
		return code
	}
	checks := e.doctorChecks(&c, true)
	failed := slices.ContainsFunc(checks, func(ch check) bool { return !ch.OK })
	var text strings.Builder
	for _, ch := range checks {
		mark := "ok  "
		if !ch.OK {
			mark = "FAIL"
		}
		fmt.Fprintf(&text, "%s %-10s %s\n", mark, ch.Name, ch.Detail)
	}
	code := e.emit(c.json, map[string]any{"ok": !failed, "checks": checks}, text.String())
	if failed && code == exitOK {
		return exitFailed
	}
	return code
}

// check is one step of doctor.
type check struct {
	Name   string `json:"name"`
	OK     bool   `json:"ok"`
	Detail string `json:"detail"`
}

func newCheck(name string, err error, ok string) check {
	if err != nil {
		return check{Name: name, Detail: err.Error()}
	}
	return check{Name: name, OK: true, Detail: ok}
}

// doctorChecks runs the checks in order; each server check needs the
// one before it to have passed. A host app has no project to check.
func (e env) doctorChecks(c *common, project bool) []check {
	ctx := context.Background()
	var out []check
	if project {
		if _, err := os.Stat(filepath.Join(c.dir, projectFile)); err != nil {
			out = append(out, newCheck("project", err, ""))
		} else {
			out = append(out, newCheck("project", nil, projectFile+" found"), newCheck("validate", validateDir(c.dir), "no errors"))
		}
	}
	var cl *clients
	steps := []struct {
		name, ok string
		run      func() error
	}{
		{"config", "found", c.resolve},
		{"server", "ready", func() error { return e.ready(ctx, c.server) }},
		{"credential", "present", func() (err error) { cl, err = e.connect(*c, true); return err }},
		{"sign-in", "accepted", func() error {
			_, err := cl.identity.GetCurrentUser(ctx, connect.NewRequest(&pluxv1.GetCurrentUserRequest{}))
			return err //nolint:wrapcheck // reported as is
		}},
		{"app", "readable", func() error {
			if c.app == "" {
				return usageError("no app in " + projectFile)
			}
			// The project may name the app by its key, which GetApp does not
			// take: resolve it first, as init and the other commands do.
			id := c.app
			if a, err := findApp(ctx, cl, c.app); err == nil {
				id = a.GetId()
			}
			_, err := cl.app.GetApp(ctx, connect.NewRequest(&pluxv1.GetAppRequest{Id: id}))
			return err //nolint:wrapcheck // reported as is
		}},
	}
	for _, st := range steps {
		ch := newCheck(st.name, st.run(), st.ok)
		out = append(out, ch)
		if !ch.OK {
			break
		}
	}
	return out
}

// validateDir compiles a project and reports whether it has errors.
func validateDir(dir string) error {
	res, err := localproject.Compile(dir, false, nil)
	if err != nil {
		return err //nolint:wrapcheck // the shared helper names the file or the input
	}
	if res.Diagnostics.HasErrors() {
		return fmt.Errorf("%d errors; run plux validate", res.Diagnostics.Count(plxerr.SeverityError))
	}
	return nil
}

// ready asks the server's readiness endpoint.
func (e env) ready(ctx context.Context, server string) error {
	req, err := http.NewRequestWithContext(ctx, http.MethodGet, server+"/readyz", nil)
	if err != nil {
		return fmt.Errorf("readyz: %w", err)
	}
	res, err := e.httpClient.Do(req)
	if err != nil {
		return fmt.Errorf("readyz: %w", err)
	}
	_ = res.Body.Close()
	if res.StatusCode != http.StatusOK {
		return fmt.Errorf("readyz answered %d", res.StatusCode)
	}
	return nil
}

// readProject reads the project's documents: every file except plux.json,
// hidden ones, Plux Test scenarios, which plux test runs locally and the
// server does not keep (TST-001), and the crate and build output of a
// function, which plux fn deploy sends instead; only functions/<name>/
// function.json is a document.
func readProject(dir string) (map[string][]byte, error) {
	out := map[string][]byte{}
	err := fs.WalkDir(os.DirFS(dir), ".", func(path string, d fs.DirEntry, err error) error {
		if err != nil {
			return err
		}
		if strings.HasPrefix(d.Name(), ".") && path != "." {
			if d.IsDir() {
				return fs.SkipDir
			}
			return nil
		}
		if inFunctionCrate(path) {
			if d.IsDir() {
				return fs.SkipDir
			}
			return nil
		}
		if d.IsDir() || path == projectFile || isScenario(path) {
			return nil
		}
		data, err := os.ReadFile(filepath.Join(dir, path)) //nolint:gosec // G304: the user's own project.
		if err != nil {
			return fmt.Errorf("read %s: %w", path, err)
		}
		out[path] = data
		return nil
	})
	if err != nil {
		return nil, fmt.Errorf("read the project: %w", err)
	}
	return out, nil
}

// projectDocuments is readProject for a command that sends the documents: a
// folder with none is refused here by its name, since the server knows only
// that nothing arrived.
func projectDocuments(dir string) (map[string][]byte, error) {
	files, err := readProject(dir)
	if err != nil || len(files) > 0 {
		return files, err
	}
	if abs, err := filepath.Abs(dir); err == nil {
		dir = abs
	}
	return nil, usageError("no documents in " + dir + ": run the command in the project's folder, or name it with -C dir")
}

// inFunctionCrate reports whether path is part of a function's crate or its
// build output: below functions/<name>/ and not the document function.json.
func inFunctionCrate(path string) bool {
	parts := strings.Split(path, "/")
	return len(parts) >= 3 && parts[0] == "functions" && (len(parts) != 3 || parts[2] != "function.json")
}

// isScenario reports whether path names a Plux Test scenario file.
func isScenario(path string) bool {
	return strings.HasSuffix(path, ".scenario.yaml") || strings.HasSuffix(path, ".scenario.json")
}

// exportDraft downloads the app's drafts in the Git layout.
func exportDraft(ctx context.Context, cl *clients, app string) (map[string][]byte, error) {
	stream, err := cl.document.ExportDraft(ctx, connect.NewRequest(&pluxv1.ExportDraftRequest{AppId: app}))
	if err != nil {
		return nil, err //nolint:wrapcheck // reported as is
	}
	out := map[string][]byte{}
	for stream.Receive() {
		out[stream.Msg().GetPath()] = stream.Msg().GetContent()
	}
	if err := stream.Err(); err != nil {
		return nil, err //nolint:wrapcheck // reported as is
	}
	return out, nil
}

// importSession is the editing session the CLI imports in.
const importSession = "plux-cli"

// importDraft replaces the app's drafts with the local project. The import
// takes the editing lock of every draft it writes; they are given up as soon
// as it is done, so nobody else waits for them to expire (SRV-040).
func importDraft(ctx context.Context, cl *clients, app string, files map[string][]byte) (*pluxv1.ImportDraftResponse, error) {
	stream := cl.document.ImportDraft(ctx)
	first := true
	for _, path := range slices.Sorted(mapKeys(files)) {
		m := &pluxv1.ImportDraftRequest{Path: path, Content: files[path]}
		if first {
			m.AppId, m.Session, first = app, importSession, false
		}
		if err := stream.Send(m); err != nil && !errors.Is(err, io.EOF) {
			return nil, err //nolint:wrapcheck // reported as is
		}
	}
	res, err := stream.CloseAndReceive()
	releaseImportLocks(ctx, cl, app)
	if err != nil {
		return nil, err //nolint:wrapcheck // reported as is
	}
	return res.Msg, nil
}

// releaseImportLocks gives up the locks the CLI's session holds on the app's
// draft and its plugins' drafts. It is best effort: a lock the session does
// not hold is refused, and an unreleased one expires on its own.
func releaseImportLocks(ctx context.Context, cl *clients, app string) {
	ids := []string{""}
	if res, err := cl.plugin.ListPlugins(ctx, connect.NewRequest(&pluxv1.ListPluginsRequest{AppId: app, Page: &pluxv1.Page{PageSize: 1000}})); err == nil {
		for _, p := range res.Msg.GetPlugins() {
			ids = append(ids, p.GetId())
		}
	}
	for _, id := range ids {
		_, _ = cl.plugin.ReleaseLock(ctx, connect.NewRequest(&pluxv1.ReleaseLockRequest{AppId: app, PluginId: id, Session: importSession}))
	}
}

func mapKeys[V any](m map[string]V) func(func(string) bool) {
	return func(yield func(string) bool) {
		for k := range m {
			if !yield(k) {
				return
			}
		}
	}
}

// sameDocument compares two files, JSON by canonical form.
func sameDocument(path string, a, b []byte) bool {
	if bytes.Equal(a, b) {
		return true
	}
	if !strings.HasSuffix(path, ".json") {
		return false
	}
	ca, err1 := jcs.Canonicalize(a, maxDocumentDepth)
	cb, err2 := jcs.Canonicalize(b, maxDocumentDepth)
	return err1 == nil && err2 == nil && bytes.Equal(ca, cb)
}

// diff lists what differs between the local project and the server's
// drafts.
func (e env) diff(args []string) int {
	var c common
	set := flag.NewFlagSet("diff", flag.ContinueOnError)
	c.register(set, true)
	if _, code, ok := parse(set, args, e.stderr, "Usage: plux diff [-C dir] [--json]\n\n"+
		"Lists the files that the local project adds, changes or lacks against the server's drafts.\n"+
		"Exit codes: 0 no differences, 1 differences or a failure.", 0); !ok {
		return code
	}
	if err := c.resolve(); err != nil {
		return e.fail("diff", err)
	}
	if err := needApp(c); err != nil {
		return e.fail("diff", err)
	}
	cl, err := e.connect(c, true)
	if err != nil {
		return e.fail("diff", err)
	}
	local, err := readProject(c.dir)
	if err != nil {
		return e.fail("diff", err)
	}
	remote, err := exportDraft(context.Background(), cl, c.app)
	if err != nil {
		return e.fail("diff", err)
	}
	type change struct {
		Path   string `json:"path"`
		Change string `json:"change"`
	}
	changes := []change{}
	for _, p := range slices.Sorted(mapKeys(local)) {
		r, ok := remote[p]
		switch {
		case !ok:
			changes = append(changes, change{p, "added"})
		case !sameDocument(p, local[p], r):
			changes = append(changes, change{p, "changed"})
		}
	}
	for _, p := range slices.Sorted(mapKeys(remote)) {
		if _, ok := local[p]; !ok {
			changes = append(changes, change{p, "removed"})
		}
	}
	var text strings.Builder
	for _, ch := range changes {
		fmt.Fprintf(&text, "%-8s %s\n", ch.Change, ch.Path)
	}
	code := e.emit(c.json, map[string]any{"changes": changes}, text.String())
	if code == exitOK && len(changes) > 0 {
		return exitFailed
	}
	return code
}

// export writes the server's drafts into a directory.
func (e env) export(args []string) int {
	var c common
	set := flag.NewFlagSet("export", flag.ContinueOnError)
	c.register(set, true)
	out := set.String("o", "", "the output `directory` (default the project directory)")
	if _, code, ok := parse(set, args, e.stderr, "Usage: plux export [-C dir] [-o out-dir] [--json]\n\nWrites the server's drafts in the Git layout.", 0); !ok {
		return code
	}
	if err := c.resolve(); err != nil {
		return e.fail("export", err)
	}
	if err := needApp(c); err != nil {
		return e.fail("export", err)
	}
	cl, err := e.connect(c, true)
	if err != nil {
		return e.fail("export", err)
	}
	files, err := exportDraft(context.Background(), cl, c.app)
	if err != nil {
		return e.fail("export", err)
	}
	dir := firstOf(*out, c.dir)
	for _, p := range slices.Sorted(mapKeys(files)) {
		clean := filepath.Clean(filepath.FromSlash(p))
		if !filepath.IsLocal(clean) {
			return e.fail("export", fmt.Errorf("the server sent an unsafe path %q", p))
		}
		target := filepath.Join(dir, clean)
		if err := os.MkdirAll(filepath.Dir(target), 0o755); err != nil { //nolint:gosec // G301: project files.
			return e.fail("export", err)
		}
		if err := cliio.WriteFile(target, files[p]); err != nil {
			return e.fail("export", err)
		}
	}
	return e.emit(c.json, map[string]any{"files": len(files), "directory": dir}, fmt.Sprintf("Wrote %d files to %s", len(files), shownPath(dir)))
}

// importCmd replaces the server's drafts with the local project, or imports
// a data-source fragment from an OpenAPI or GraphQL document (DAT-002).
func (e env) importCmd(args []string) int {
	if len(args) > 0 && (args[0] == "openapi" || args[0] == "graphql") {
		return e.importSource(args[0], args[1:])
	}
	var c common
	set := flag.NewFlagSet("import", flag.ContinueOnError)
	c.register(set, true)
	prune := set.Bool("prune", false, "move the app's plugins the project does not have to the trash")
	if _, code, ok := parse(set, args, e.stderr, importUsage, 0); !ok {
		return code
	}
	if err := c.resolve(); err != nil {
		return e.fail("import", err)
	}
	if err := needApp(c); err != nil {
		return e.fail("import", err)
	}
	cl, err := e.connect(c, true)
	if err != nil {
		return e.fail("import", err)
	}
	files, err := projectDocuments(c.dir)
	if err != nil {
		return e.fail("import", err)
	}
	ctx := context.Background()
	res, err := importDraft(ctx, cl, c.app, files)
	if err != nil {
		return e.fail("import", err)
	}
	left, err := leftoverPlugins(ctx, cl, c.app, files)
	if err != nil {
		return e.fail("import", err)
	}
	out := map[string]any{"files": len(files), "revision": res.GetRevision(), "leftover": keysOf(left)}
	text := fmt.Sprintf("Imported %d files.", len(files))
	switch {
	case len(left) > 0 && *prune:
		for _, p := range left {
			if _, err := cl.plugin.DeletePlugin(ctx, connect.NewRequest(&pluxv1.DeletePluginRequest{Id: p.GetId()})); err != nil {
				return e.fail("import", fmt.Errorf("move plugin %s to the trash: %w", p.GetKey(), err))
			}
		}
		out["pruned"] = keysOf(left)
		text += fmt.Sprintf("\nMoved to the trash, as the project does not have them: %s. They stay restorable for 30 days.", strings.Join(keysOf(left), ", "))
	case len(left) > 0:
		text += fmt.Sprintf("\nThe app also has plugins the project does not: %s. They are left as they are, and the imported app.json may no longer list them; "+
			"move them to the trash with plux import --prune, or in Studio.", strings.Join(keysOf(left), ", "))
	}
	return e.emit(c.json, out, text)
}

// leftoverPlugins are the app's plugins, archived ones aside, that the
// imported project has no directory for (build log row 209): the import
// replaces the drafts it names and leaves the others as they are.
func leftoverPlugins(ctx context.Context, cl *clients, app string, files map[string][]byte) ([]*pluxv1.Plugin, error) {
	inProject := map[string]bool{}
	for path := range files {
		if rest, ok := strings.CutPrefix(path, "plugins/"); ok {
			key, _, _ := strings.Cut(rest, "/")
			inProject[key] = true
		}
	}
	res, err := cl.plugin.ListPlugins(ctx, connect.NewRequest(&pluxv1.ListPluginsRequest{AppId: app, Page: &pluxv1.Page{PageSize: 1000}}))
	if err != nil {
		return nil, err //nolint:wrapcheck // reported as is
	}
	var out []*pluxv1.Plugin
	for _, p := range res.Msg.GetPlugins() {
		if !inProject[p.GetKey()] && !p.GetArchived() {
			out = append(out, p)
		}
	}
	slices.SortFunc(out, func(a, b *pluxv1.Plugin) int { return strings.Compare(a.GetKey(), b.GetKey()) })
	return out, nil
}

// keysOf lists plugins' keys.
func keysOf(plugins []*pluxv1.Plugin) []string {
	out := make([]string, len(plugins))
	for i, p := range plugins {
		out[i] = p.GetKey()
	}
	return out
}

// published is one publish's outcome.
type published struct {
	Plugin      string               `json:"plugin"`
	State       string               `json:"state"`
	Version     int64                `json:"version"`
	Diagnostics []*pluxv1.Diagnostic `json:"diagnostics,omitempty"`
}

// publish imports the local project, publishes the app bundle and every
// plugin to an environment, and optionally creates and promotes a
// release. A publish that fails exits 1.
func (e env) publish(args []string) int {
	var c common
	set := flag.NewFlagSet("publish", flag.ContinueOnError)
	c.register(set, true)
	envKey := set.String("env", "", "the environment `key` (default plux.json, then development)")
	noImport := set.Bool("no-import", false, "publish the server's drafts as they are")
	ack := set.Bool("acknowledge-warnings", false, "publish despite warnings")
	release := set.Bool("release", false, "create a release of the new versions")
	promote := set.String("promote", "", "promote the release to `env[/channel]`")
	notes := set.String("notes", "", "release notes")
	wait := set.Duration("wait", defaultSignWait, "how long a promotion waits for its signed manifest; 0 does not wait")
	if _, code, ok := parse(set, args, e.stderr, "Usage: plux publish [-C dir] [--env key] [--release] [--promote env[/channel]] [--wait duration] [--json]\n\n"+
		"Uploads the local project, publishes the app bundle and every plugin, and waits for each.\n"+
		"With --promote it also waits until the promoted release's manifest is signed, so devices get it.", 0); !ok {
		return code
	}
	if err := c.resolve(); err != nil {
		return e.fail("publish", err)
	}
	if err := needApp(c); err != nil {
		return e.fail("publish", err)
	}
	cl, err := e.connect(c, true)
	if err != nil {
		return e.fail("publish", err)
	}
	ctx := context.Background()
	if !*noImport {
		files, err := projectDocuments(c.dir)
		if err != nil {
			return e.fail("publish", err)
		}
		if _, err := importDraft(ctx, cl, c.app, files); err != nil {
			return e.fail("publish", err)
		}
	}
	envID, err := environmentID(ctx, cl, c.app, firstOf(*envKey, projectEnvironment(c.dir), "development"))
	if err != nil {
		return e.fail("publish", err)
	}
	results, ok, err := publishAll(ctx, cl, c.app, envID, *ack)
	if err != nil {
		return e.fail("publish", err)
	}
	out := map[string]any{"ok": ok, "publishes": results}
	var text strings.Builder
	text.WriteString(publishText(results))
	if ok && (*release || *promote != "") {
		seq, err := releaseAndPromote(ctx, cl, c.app, envID, *notes, *promote, *wait, results)
		if err != nil {
			return e.fail("publish", err)
		}
		out["release"] = seq
		fmt.Fprintf(&text, "release %d\n", seq)
		if *promote != "" {
			fmt.Fprintf(&text, "promoted to %s\n", *promote)
		}
	}
	code := e.emit(c.json, out, text.String())
	if !ok && code == exitOK {
		return exitFailed
	}
	return code
}

// publishText describes each publish and its diagnostics.
func publishText(results []published) string {
	var text strings.Builder
	for _, r := range results {
		fmt.Fprintf(&text, "%-10s %-24s version %d\n", r.State, firstOf(r.Plugin, "(app bundle)"), r.Version)
		for _, d := range r.Diagnostics {
			fmt.Fprintf(&text, "  %s %s: %s\n", d.GetSeverity(), d.GetCode(), d.GetMessage())
		}
	}
	return text.String()
}

// publishAll publishes the app bundle and every plugin.
func publishAll(ctx context.Context, cl *clients, app, envID string, ack bool) ([]published, bool, error) {
	plugins, err := cl.plugin.ListPlugins(ctx, connect.NewRequest(&pluxv1.ListPluginsRequest{AppId: app, Page: &pluxv1.Page{PageSize: 1000}}))
	if err != nil {
		return nil, false, err //nolint:wrapcheck // reported as is
	}
	targets := append([]*pluxv1.Plugin{{Key: ""}}, plugins.Msg.GetPlugins()...)
	var results []published
	ok := true
	for _, p := range targets {
		r, err := publishOne(ctx, cl, app, p, envID, ack)
		if err != nil {
			return nil, false, err
		}
		ok = ok && r.State == "succeeded"
		results = append(results, r)
	}
	return results, ok, nil
}

// releaseAndPromote releases what was published and, when asked,
// promotes it to env[/channel].
func releaseAndPromote(ctx context.Context, cl *clients, app, envID, notes, promote string, wait time.Duration, results []published) (int64, error) {
	rel, err := cl.release.CreateRelease(ctx, connect.NewRequest(&pluxv1.CreateReleaseRequest{AppId: app, EnvironmentId: envID, Notes: notes, PluginVersions: latestVersions(results)}))
	if err != nil {
		return 0, err //nolint:wrapcheck // reported as is
	}
	if rel.Msg.GetRelease() == nil {
		return 0, fmt.Errorf("the server created no release:%s", localproject.DiagnosticsLine(rel.Msg.GetDiagnostics()))
	}
	seq := rel.Msg.GetRelease().GetSequence()
	if promote == "" {
		return seq, nil
	}
	key, channel, _ := strings.Cut(promote, "/")
	target, err := environmentID(ctx, cl, app, key)
	if err != nil {
		return 0, err
	}
	if _, err := cl.release.PromoteRelease(ctx, connect.NewRequest(&pluxv1.PromoteReleaseRequest{AppId: app, Sequence: seq, EnvironmentId: target, ChannelKey: channel})); err != nil {
		return 0, err //nolint:wrapcheck // reported as is
	}
	return seq, waitSigned(ctx, cl, target, channel, seq, wait)
}

// latestVersions pins the release to what was just published.
func latestVersions(rs []published) map[string]int64 {
	out := map[string]int64{}
	for _, r := range rs {
		out[r.Plugin] = r.Version
	}
	return out
}

// projectEnvironment is plux.json's environment, if any.
func projectEnvironment(dir string) string {
	var p projectConfig
	if data, err := os.ReadFile(filepath.Join(dir, projectFile)); err == nil { //nolint:gosec // G304: the user's own project.
		_ = json.Unmarshal(data, &p)
	}
	return p.Environment
}

// publishOne publishes one draft and waits for the job to finish.
func publishOne(ctx context.Context, cl *clients, app string, p *pluxv1.Plugin, envID string, ack bool) (published, error) {
	job, err := cl.publish.Publish(ctx, connect.NewRequest(&pluxv1.PublishRequest{AppId: app, PluginId: p.GetId(), EnvironmentId: envID, AcknowledgeWarnings: ack}))
	if err != nil {
		return published{}, err //nolint:wrapcheck // reported as is
	}
	watch, err := cl.publish.WatchPublish(ctx, connect.NewRequest(&pluxv1.WatchPublishRequest{JobId: job.Msg.GetJob().GetId()}))
	if err != nil {
		return published{}, err //nolint:wrapcheck // reported as is
	}
	last := job.Msg.GetJob()
	for watch.Receive() {
		last = watch.Msg().GetJob()
	}
	if err := watch.Err(); err != nil {
		return published{}, err //nolint:wrapcheck // reported as is
	}
	return published{Plugin: p.GetKey(), State: last.GetState(), Version: last.GetVersion(), Diagnostics: last.GetDiagnostics()}, nil
}

// baseline describes what pull wrote.
// The baseline's format is shared with the server's project download
// (GEN-001), which embeds the same files (internal/baseline).
type (
	baseline      = embedded.Baseline
	baselineEntry = embedded.Entry
	baselineKey   = embedded.Key
)

// pull downloads the release a channel points at, with the root public
// keys, into the host project as its baseline (CLI-004, SYN-007). Every
// bundle is checked against the hash the server recorded for it.
func (e env) pull(args []string) int {
	var c common
	set := flag.NewFlagSet("pull", flag.ContinueOnError)
	c.register(set, true)
	envKey := set.String("env", "production", "the environment `key`")
	channel := set.String("channel", "production", "the channel `key`")
	out := set.String("o", filepath.Join("assets", "plux"), "the output `directory` in the host app (relative to the working directory)")
	if _, code, ok := parse(set, args, e.stderr, "Usage: plux pull [-C dir] [--env key] [--channel key] [-o dir] [--json]\n\n"+
		"Writes the channel's current release and the root public keys into the host app's\n"+
		"assets (run it from the host app, or pass -o):\n"+
		"<out>/bundles/<key>.pxb, <out>/assets/<sha256>, <out>/keys.json and <out>/baseline.json.\n"+
		"Before the channel's first release it writes only the keys (<out>/keys.json, <out>/root.json).", 0); !ok {
		return code
	}
	if err := c.resolve(); err != nil {
		return e.fail("pull", err)
	}
	if err := needApp(c); err != nil {
		return e.fail("pull", err)
	}
	cl, err := e.connect(c, true)
	if err != nil {
		return e.fail("pull", err)
	}
	b, sealed, err := pullBaseline(context.Background(), cl, c, *envKey, *channel, *out, true, false)
	if err != nil {
		return e.fail("pull", err)
	}
	if sealed {
		return e.emit(c.json, b, fmt.Sprintf("%s/%s holds confidential release %d, which is delivered sealed: pulled its %d keys into %s, not its bundles. The app syncs the release on first launch.", *envKey, *channel, b.Sequence, len(b.Keys), *out))
	}
	if b.Sequence == 0 {
		return e.emit(c.json, b, fmt.Sprintf("%s/%s has no release yet: pulled its %d keys into %s. The app syncs its first release when one is published.", *envKey, *channel, len(b.Keys), *out))
	}
	return e.emit(c.json, b, fmt.Sprintf("Pulled release %d (%d bundles, %d asset files, %d keys) into %s.", b.Sequence, len(b.Bundles), len(b.Assets), len(b.Keys), *out))
}

// pullBaseline writes a channel's release into dir as the app's baseline, and
// says whether the release is confidential (SEC-053). The bundles of a
// confidential release are written only when sealedBundles asks for them (to
// read the app's shell from, never to embed): otherwise dir gets its keys
// alone, as Studio's project download embeds it (build log row 294).
func pullBaseline(ctx context.Context, cl *clients, c common, envKey, channel, dir string, keysWithoutRelease, sealedBundles bool) (baseline, bool, error) {
	envID, err := environmentID(ctx, cl, c.app, envKey)
	if err != nil {
		return baseline{}, false, err
	}
	seq, err := channelSequence(ctx, cl, envID, channel)
	if err != nil {
		return baseline{}, false, err
	}
	out := baseline{App: c.app, Environment: envKey, Channel: channel, Sequence: seq, Bundles: []baselineEntry{}, Keys: []baselineKey{}}
	if seq == 0 {
		if !keysWithoutRelease {
			return baseline{}, false, fmt.Errorf("channel %s/%s has no release", envKey, channel)
		}
		// Before a first release the environment's keys are all there is: a host app's debug build embeds them and
		// syncs its first release when one is published (#274).
		out, err = keysAlone(ctx, cl, c, envKey, dir, out)
		return out, false, err
	}
	rel, err := cl.release.GetRelease(ctx, connect.NewRequest(&pluxv1.GetReleaseRequest{AppId: c.app, Sequence: seq}))
	if err != nil {
		return baseline{}, false, err //nolint:wrapcheck // reported as is
	}
	sealed := sealedRelease(rel.Msg)
	if sealed && !sealedBundles {
		// Its published bundles would put the confidential content into the app: the keys alone are embedded, and
		// the app syncs the release instead.
		out, err = keysAlone(ctx, cl, c, envKey, dir, out)
		return out, true, err
	}
	if err := os.MkdirAll(filepath.Join(dir, "bundles"), 0o755); err != nil { //nolint:gosec // G301: project files.
		return baseline{}, false, fmt.Errorf("create %s: %w", dir, err)
	}
	var bundles [][]byte
	if out.Bundles, bundles, err = cl.writeBundles(ctx, dir, rel.Msg.GetVersions()); err != nil {
		return baseline{}, false, err
	}
	files, err := baselineAssetFiles(bundles)
	if err != nil {
		return baseline{}, false, err
	}
	if out.Assets, err = cl.writeAssets(ctx, dir, files); err != nil {
		return baseline{}, false, err
	}
	if out.Keys, err = pullKeys(ctx, cl, c, envKey, dir); err != nil {
		return baseline{}, false, err
	}
	data, _ := json.MarshalIndent(out, "", "  ")
	if err := cliio.WriteFile(filepath.Join(dir, "baseline.json"), append(data, '\n')); err != nil {
		return baseline{}, false, err //nolint:wrapcheck // the shared helper names the file
	}
	return out, sealed, nil
}

// keysAlone writes the environment's keys into dir as all of out's baseline,
// and removes a baseline.json an earlier pull wrote, so the app imports none
// (instead of refusing one made for another channel) and syncs its release.
func keysAlone(ctx context.Context, cl *clients, c common, envKey, dir string, out baseline) (baseline, error) {
	keys, err := pullKeys(ctx, cl, c, envKey, dir)
	if err != nil {
		return baseline{}, err
	}
	out.Keys = keys
	if err := os.Remove(filepath.Join(dir, "baseline.json")); err != nil && !errors.Is(err, fs.ErrNotExist) {
		return baseline{}, fmt.Errorf("remove the earlier baseline: %w", err)
	}
	return out, nil
}

// sealedRelease reports whether a release is delivered sealed (SEC-053): made
// confidential, or holding a bundle that requires confidential delivery.
func sealedRelease(r *pluxv1.GetReleaseResponse) bool {
	if r.GetRelease().GetConfidential() {
		return true
	}
	return slices.ContainsFunc(r.GetVersions(), func(v *pluxv1.PluginVersion) bool {
		return slices.Contains(v.GetRequiredFeatures(), bundle.FeatureConfidential)
	})
}

// pullKeys writes the environment's public keys (keys.json) and its root, if an operator uploaded one, into dir.
func pullKeys(ctx context.Context, cl *clients, c common, envKey, dir string) ([]baselineKey, error) {
	keys, err := cl.manifest.GetRootKeys(ctx, connect.NewRequest(&pluxv1.GetRootKeysRequest{AppId: c.app, Environment: envKey}))
	if err != nil {
		return nil, err //nolint:wrapcheck // reported as is
	}
	out := []baselineKey{}
	for _, k := range keys.Msg.GetKeys() {
		out = append(out, baselineKey{KeyID: k.GetKeyId(), Algorithm: k.GetAlgorithm(), Role: k.GetRole(), PublicKey: hex.EncodeToString(k.GetPublicKey())})
	}
	if len(out) == 0 {
		return nil, errors.New("the environment has no signing key yet")
	}
	if err := os.MkdirAll(dir, 0o755); err != nil { //nolint:gosec // G301: project files.
		return nil, fmt.Errorf("create %s: %w", dir, err)
	}
	data, _ := json.MarshalIndent(out, "", "  ")
	if err := cliio.WriteFile(filepath.Join(dir, "keys.json"), append(data, '\n')); err != nil {
		return nil, err //nolint:wrapcheck // the shared helper names the file
	}
	if err := writeRoot(dir, keys.Msg.GetRoots()); err != nil {
		return nil, err
	}
	return out, nil
}

// writeRoot writes the newest root of the environment as root.json beside
// keys.json, so that the runtime starts from the exact root the app was
// built with and follows rotations from there (SEC-051). The environment's
// roots come oldest first. An environment with no root has none, and a file
// left by an earlier pull is removed.
func writeRoot(dir string, roots [][]byte) error {
	path := filepath.Join(dir, "root.json")
	if len(roots) == 0 {
		if err := os.Remove(path); err != nil && !errors.Is(err, os.ErrNotExist) {
			return fmt.Errorf("remove %s: %w", path, err)
		}
		return nil
	}
	return cliio.WriteFile(path, roots[len(roots)-1]) //nolint:wrapcheck // the shared helper names the file
}

// channelSequence is the release a channel points at, 0 for none.
func channelSequence(ctx context.Context, cl *clients, envID, channel string) (int64, error) {
	ch, err := findChannel(ctx, cl, envID, channel)
	return ch.GetReleaseSequence(), err
}

// findChannel is an environment's channel, nil if it has none by that key.
func findChannel(ctx context.Context, cl *clients, envID, channel string) (*pluxv1.Channel, error) {
	chs, err := cl.app.ListChannels(ctx, connect.NewRequest(&pluxv1.ListChannelsRequest{EnvironmentId: envID, Page: &pluxv1.Page{PageSize: 1000}}))
	if err != nil {
		return nil, err //nolint:wrapcheck // reported as is
	}
	for _, ch := range chs.Msg.GetChannels() {
		if ch.GetKey() == channel {
			return ch, nil
		}
	}
	return nil, nil
}

// defaultSignWait is how long a promotion waits for its manifest.
const defaultSignWait = 2 * time.Minute

// waitSigned waits until the newest signed manifest of a channel names
// release seq. The worker signs it after the promotion commits; until
// then devices are still served the previous release and the
// environment of a first promotion has no key, so `plux pull` and
// `plux keys` would fail. It stops early when the channel has moved on
// to another release, and does not wait when limit is zero.
func waitSigned(ctx context.Context, cl *clients, envID, channel string, seq int64, limit time.Duration) error {
	if limit <= 0 {
		return nil
	}
	channel = firstOf(channel, "production")
	ctx, cancel := context.WithTimeout(ctx, limit)
	defer cancel()
	for pause := 50 * time.Millisecond; ; pause = min(2*pause, time.Second) {
		ch, err := findChannel(ctx, cl, envID, channel)
		switch {
		case ctx.Err() != nil:
			return fmt.Errorf("release %d is on %s, but its manifest was not signed within %s; a server with the worker role signs it, so check that one is running and its log", seq, channel, limit)
		case err != nil:
			return err
		case ch == nil || ch.GetReleaseSequence() != seq || ch.GetSignedReleaseSequence() == seq:
			return nil
		}
		select {
		case <-ctx.Done():
		case <-time.After(pause):
		}
	}
}

// writeBundles downloads and writes a release's bundles; the app bundle
// is bundles/_app.pxb, since no plugin key starts with an underscore.
func (cl *clients) writeBundles(ctx context.Context, dir string, versions []*pluxv1.PluginVersion) ([]baselineEntry, [][]byte, error) {
	out := []baselineEntry{}
	var all [][]byte
	for _, v := range versions {
		data, err := cl.download(ctx, v.GetBundleSha256())
		if err != nil {
			return nil, nil, err
		}
		name := firstOf(v.GetPluginKey(), "_app") + ".pxb"
		if err := cliio.WriteFile(filepath.Join(dir, "bundles", name), data); err != nil {
			return nil, nil, err //nolint:wrapcheck // the shared helper names the file
		}
		all = append(all, data)
		out = append(out, baselineEntry{
			Plugin: v.GetPluginKey(), Version: v.GetVersion(), SHA256: v.GetBundleSha256(), File: "bundles/" + name,
			KeyID: v.GetKeyId(), Algorithm: v.GetAlgorithm(), Signature: base64.StdEncoding.EncodeToString(v.GetSignature()),
		})
	}
	return out, all, nil
}

// maxBundleFile bounds one downloaded bundle; a longer one does not match its
// hash.
const maxBundleFile = 64 << 20

// download fetches a bundle by its hash and checks it.
func (cl *clients) download(ctx context.Context, sha string) ([]byte, error) {
	if len(sha) != 64 {
		return nil, fmt.Errorf("the server named an invalid bundle hash %q", sha)
	}
	data, err := cl.object(ctx, "bundles", sha, maxBundleFile)
	if err != nil {
		return nil, err
	}
	// The bundle hash covers the header and the section directory, which
	// holds every section's hash (BND-005); ReadStructure checks both.
	b, err := bundle.ReadStructure(data)
	if err != nil || hex.EncodeToString(b.Hash[:]) != sha {
		return nil, fmt.Errorf("bundle %s does not match its hash", sha)
	}
	return data, nil
}

// moveOptions are what a promotion or a rollback takes besides where it goes.
type moveOptions struct {
	notes string
	wait  time.Duration
	// bg makes a rollback an emergency action (GOV-024).
	bg breakGlassFlags
}

// checkBreakGlass refuses the break-glass flags on anything but a rollback:
// a promotion is not an emergency action, and silently ignoring the flags
// would let someone believe it was made as one.
func checkBreakGlass(sub string, bg breakGlassFlags) error {
	if sub != "rollback" && (bg.on || bg.justification != "") {
		return usageError("--break-glass applies to rollback only")
	}
	return bg.check()
}

// releaseMove promotes a release, or rolls a channel back to one.
func (e env) releaseMove(ctx context.Context, cl *clients, c common, sub, arg, envID, envKey, channel string, o moveOptions) int {
	notes, wait := o.notes, o.wait
	if envID == "" {
		return e.fail("release", usageError("--env is required"))
	}
	seq, err := strconv.ParseInt(arg, 10, 64)
	if err != nil || seq <= 0 {
		return e.fail("release", usageError("the sequence must be a positive number"))
	}
	if sub == "promote" {
		if _, err := cl.release.PromoteRelease(ctx, connect.NewRequest(&pluxv1.PromoteReleaseRequest{AppId: c.app, Sequence: seq, EnvironmentId: envID, ChannelKey: channel})); err != nil {
			return e.fail("release", err)
		}
		if err := waitSigned(ctx, cl, envID, channel, seq, wait); err != nil {
			return e.fail("release", err)
		}
		return e.emit(c.json, map[string]any{"sequence": seq, "environment": envKey, "channel": firstOf(channel, "production")},
			fmt.Sprintf("Release %d is now on %s/%s.", seq, envKey, firstOf(channel, "production")))
	}
	res, err := cl.release.RollbackRelease(ctx, connect.NewRequest(&pluxv1.RollbackReleaseRequest{AppId: c.app, EnvironmentId: envID, ChannelKey: channel, ToSequence: seq, Notes: notes, BreakGlass: o.bg.on, Justification: o.bg.justification}))
	if err != nil {
		return e.fail("release", err)
	}
	n := res.Msg.GetRelease().GetSequence()
	if err := waitSigned(ctx, cl, envID, channel, n, wait); err != nil {
		return e.fail("release", err)
	}
	return e.emit(c.json, map[string]any{"sequence": n, "rollbackOf": seq}, fmt.Sprintf("Release %d, with the content of %d, is now on %s/%s.", n, seq, envKey, firstOf(channel, "production")))
}

// releaseReport fetches a report of a release (A11Y-008) and writes it to
// a file, or to standard output.
func (e env) releaseReport(ctx context.Context, cl *clients, c common, arg, kind, format, out, envID string) int {
	seq, err := strconv.ParseInt(arg, 10, 64)
	if err != nil || seq <= 0 {
		return e.fail("release", usageError("the sequence must be a positive number"))
	}
	req := &pluxv1.GetReportRequest{AppId: c.app, Sequence: seq}
	switch kind {
	case "accessibility":
		req.Kind = pluxv1.ReportKind_REPORT_KIND_ACCESSIBILITY
	case "localisation":
		req.Kind = pluxv1.ReportKind_REPORT_KIND_LOCALISATION
	case "text-pack":
		if envID == "" || out == "" {
			return e.fail("release", usageError("a text pack needs --env, whose key signed it, and --out"))
		}
		req.Kind, req.EnvironmentId = pluxv1.ReportKind_REPORT_KIND_TEXT_PACK, envID
	default:
		return e.fail("release", usageError("--kind is accessibility, localisation or text-pack"))
	}
	switch format {
	case "json":
		req.Format = pluxv1.ReportFormat_REPORT_FORMAT_JSON
	case "html":
		req.Format = pluxv1.ReportFormat_REPORT_FORMAT_HTML
	default:
		return e.fail("release", usageError("--format is json or html"))
	}
	res, err := cl.release.GetReport(ctx, connect.NewRequest(req))
	if err != nil {
		return e.fail("release", err)
	}
	if out == "" {
		_, _ = e.stdout.Write(res.Msg.GetContent())
		return exitOK
	}
	if err := os.WriteFile(out, res.Msg.GetContent(), 0o644); err != nil { //nolint:gosec // G306: a report is meant to be shared.
		return e.fail("release", fmt.Errorf("write %s: %w", out, err))
	}
	if signature := res.Msg.GetSignature(); len(signature) > 0 {
		if err := os.WriteFile(out+".sig", signature, 0o644); err != nil { //nolint:gosec // G306: a signature is public.
			return e.fail("release", fmt.Errorf("write %s.sig: %w", out, err))
		}
	}
	return e.emit(c.json, map[string]any{"sequence": seq, "kind": kind, "format": format, "file": out},
		fmt.Sprintf("Wrote the %s report of release %d to %s.", kind, seq, out))
}

// releaseList lists releases, newest first.
func (e env) releaseList(ctx context.Context, cl *clients, c common, envID string) int {
	res, err := cl.release.ListReleases(ctx, connect.NewRequest(&pluxv1.ListReleasesRequest{AppId: c.app, EnvironmentId: envID, Page: &pluxv1.Page{PageSize: 100}}))
	if err != nil {
		return e.fail("release", err)
	}
	type item struct {
		Sequence   int64  `json:"sequence"`
		RollbackOf int64  `json:"rollbackOf,omitempty"`
		Notes      string `json:"notes"`
		AppBundle  string `json:"appBundleSha256"`
		CreatedBy  string `json:"createdBy"`
	}
	items := []item{}
	var text strings.Builder
	for _, r := range res.Msg.GetReleases() {
		items = append(items, item{r.GetSequence(), r.GetRollbackOf(), r.GetNotes(), r.GetAppBundleSha256(), r.GetCreatedBy().GetDisplay()})
		fmt.Fprintf(&text, "%5d  %-20s %s\n", r.GetSequence(), r.GetCreatedBy().GetDisplay(), r.GetNotes())
	}
	return e.emit(c.json, map[string]any{"releases": items}, text.String())
}

// keys prints an environment's public keys.
func (e env) keys(args []string) int {
	var c common
	set := flag.NewFlagSet("keys", flag.ContinueOnError)
	c.register(set, true)
	envKey := set.String("env", "production", "the environment `key`")
	if _, code, ok := parse(set, args, e.stderr, "Usage: plux keys [-C dir] [--env key] [--json]\n\nLists the public keys an environment's manifests and bundles are signed with.", 0); !ok {
		return code
	}
	if err := c.resolve(); err != nil {
		return e.fail("keys", err)
	}
	if err := needApp(c); err != nil {
		return e.fail("keys", err)
	}
	cl, err := e.connect(c, true)
	if err != nil {
		return e.fail("keys", err)
	}
	res, err := cl.manifest.GetRootKeys(context.Background(), connect.NewRequest(&pluxv1.GetRootKeysRequest{AppId: c.app, Environment: *envKey}))
	if err != nil {
		return e.fail("keys", err)
	}
	if len(res.Msg.GetKeys()) == 0 {
		// An environment's key is recorded when its first manifest is
		// signed, just after its first promotion.
		return e.fail("keys", fmt.Errorf("environment %s has signed nothing yet: promote a release to it, then try again", *envKey))
	}
	keys := []baselineKey{}
	var text strings.Builder
	for _, k := range res.Msg.GetKeys() {
		bk := baselineKey{KeyID: k.GetKeyId(), Algorithm: k.GetAlgorithm(), Role: k.GetRole(), PublicKey: hex.EncodeToString(k.GetPublicKey())}
		keys = append(keys, bk)
		fmt.Fprintf(&text, "%s  %s  %s  %s\n", bk.KeyID, bk.Algorithm, bk.Role, bk.PublicKey)
	}
	return e.emit(c.json, map[string]any{"keys": keys}, text.String())
}

// releaseFlags are the flags of the release subcommands.
type releaseFlags struct {
	env, channel, notes, kind, format, out string
	wait                                   time.Duration
	bg                                     breakGlassFlags
}

// register declares on set the flags of a release subcommand, so its help
// lists no other's. A promotion keeps the break-glass flags, which
// checkBreakGlass refuses with the reason.
func (r *releaseFlags) register(set *flag.FlagSet, sub string) {
	if sub == "report" {
		set.StringVar(&r.kind, "kind", "accessibility", "the report: accessibility, localisation or text-pack")
		set.StringVar(&r.env, "env", "", "the environment `key` whose key signed a text pack")
		set.StringVar(&r.format, "format", "json", "the report format: json or html")
		set.StringVar(&r.out, "out", "", "write the report to this `file` instead of standard output")
		return
	}
	set.StringVar(&r.env, "env", "", "the environment `key`")
	if sub == "list" {
		return
	}
	set.StringVar(&r.channel, "channel", "", "the channel `key` (default production)")
	set.DurationVar(&r.wait, "wait", defaultSignWait, "how long to wait for the signed manifest; 0 does not wait")
	r.bg.register(set)
	if sub == "rollback" {
		set.StringVar(&r.notes, "notes", "", "notes for a rollback")
	}
}

// releaseUsage returns the usage line and the positional count of a release
// subcommand; ok is false for an unknown subcommand.
func releaseUsage(sub string) (usage string, positional int, ok bool) {
	switch sub {
	case "list":
		return "Usage: plux release list [-C dir] [--env key] [--json]", 0, true
	case "promote":
		return "Usage: plux release promote --env key [--channel key] [--wait duration] [-C dir] [--json] <sequence>", 1, true
	case "rollback":
		return "Usage: plux release rollback --env key [--channel key] [--notes text] [--break-glass --justification text] [--wait duration] [-C dir] [--json] <to-sequence>", 1, true
	case "report":
		return "Usage: plux release report [--kind accessibility|localisation] [--format json|html] [--out file] [-C dir] <sequence>", 1, true
	default:
		return "", 0, false
	}
}

// release lists, promotes and rolls back releases.
func (e env) release(args []string) int {
	if len(args) == 0 {
		_, _ = fmt.Fprint(e.stderr, "Usage: plux release list|promote|rollback|report [flags]\n")
		return exitUsage
	}
	usage, positional, known := releaseUsage(args[0])
	if !known {
		_, _ = fmt.Fprintf(e.stderr, "%s release: unknown subcommand %q\n", name, args[0])
		return exitUsage
	}
	var c common
	var rf releaseFlags
	set := flag.NewFlagSet("release "+args[0], flag.ContinueOnError)
	c.register(set, true)
	rf.register(set, args[0])
	rest, code, ok := parse(set, args[1:], e.stderr, usage, positional)
	if !ok {
		return code
	}
	if err := releasePrepare(&c, args[0], rf.bg); err != nil {
		return e.fail("release", err)
	}
	cl, err := e.connect(c, true)
	if err != nil {
		return e.fail("release", err)
	}
	ctx := context.Background()
	var envID string
	if rf.env != "" {
		if envID, err = environmentID(ctx, cl, c.app, rf.env); err != nil {
			return e.fail("release", err)
		}
	}
	switch args[0] {
	case "list":
		return e.releaseList(ctx, cl, c, envID)
	case "report":
		return e.releaseReport(ctx, cl, c, rest[0], rf.kind, rf.format, rf.out, envID)
	}
	return e.releaseMove(ctx, cl, c, args[0], rest[0], envID, rf.env, rf.channel, moveOptions{notes: rf.notes, wait: rf.wait, bg: rf.bg})
}

// releasePrepare resolves the shared flags and checks the break-glass flags
// against the subcommand.
func releasePrepare(c *common, sub string, bg breakGlassFlags) error {
	if err := c.resolve(); err != nil {
		return err
	}
	if err := needApp(*c); err != nil {
		return err
	}
	return checkBreakGlass(sub, bg)
}
