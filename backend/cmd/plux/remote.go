// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package main

import (
	"context"
	"encoding/json"
	"errors"
	"flag"
	"fmt"
	"io"
	"net/http"
	"net/url"
	"os"
	"path/filepath"
	"strings"
	"time"

	"connectrpc.com/connect"

	"github.com/nightCode42/plux3/backend/internal/pluxv1/pluxv1connect"
	"github.com/nightCode42/plux3/backend/internal/ussd/simulator"
)

// Further exit codes of the server commands (CLI-007).
const (
	// exitAuth: no credential, or the server refused it.
	exitAuth = 3
	// exitUnavailable: the server could not be reached.
	exitUnavailable = 4
)

// Environment variables the server commands read.
const (
	serverEnv = "PLUX_SERVER"
	orgEnv    = "PLUX_ORGANIZATION"
)

// projectFile is where `plux init` records a project's server, organisation
// and app; it holds no secret.
const projectFile = "plux.json"

// projectConfig is the content of plux.json.
type projectConfig struct {
	Server       string `json:"server"`
	Organization string `json:"organization"`
	App          string `json:"app"`
	Environment  string `json:"environment,omitempty"`
}

// env is what every server command stands on.
type env struct {
	stdout, stderr io.Writer
	// stdin is where --value-stdin reads a value; replaceable in tests.
	stdin io.Reader
	creds credentials
	// httpClient is replaceable in tests.
	httpClient *http.Client
	// pollInterval is how long plux fn deploy waits between looking at a
	// build, doubling up to eight times; zero means half a second.
	pollInterval time.Duration
	// ctx ends long-running commands such as plux fn logs --follow; nil
	// means an interrupt ends them.
	ctx context.Context
	// fetch runs `cargo fetch` in a crate dir; nil runs cargo. Replaceable
	// in tests, which must not reach the network.
	fetch func(ctx context.Context, dir string) error
	// cargoHome is Cargo's home, where the crate archives are read from;
	// empty means $CARGO_HOME or ~/.cargo.
	cargoHome string
	// clone fetches a repository into an empty dir for plux git import;
	// nil in tests that must not reach the network.
	clone func(ctx context.Context, url, dir string) error
	// simulator makes what answers plux ussd simulate; tests replace it.
	simulator func(simulator.Project) (simulator.Driver, error)
}

// newEnv returns the environment of a real run.
func newEnv(stdout, stderr io.Writer) env {
	dir, err := os.UserConfigDir()
	if err != nil {
		dir = "."
	}
	return env{stdout: stdout, stderr: stderr, stdin: os.Stdin, creds: credentials{dir: filepath.Join(dir, "plux")}, httpClient: &http.Client{Timeout: 5 * time.Minute}, pollInterval: 500 * time.Millisecond, clone: cloneRepository, simulator: newSimulator}
}

// common are the flags of every server command.
type common struct {
	server, org, app, dir string
	json                  bool
	// serverFrom says where resolve found the server: "--server", "$PLUX_SERVER" or the path of the plux.json that
	// names it, so an error about the server names its source (#280).
	serverFrom string
	// project is the path of the plux.json resolve read; empty when there is none.
	project string
}

func (c *common) register(set *flag.FlagSet, withApp bool) {
	set.StringVar(&c.server, "server", "", "the Plux Server `url` (default $PLUX_SERVER, then plux.json)")
	set.StringVar(&c.org, "org", "", "the organisation `id` (default $PLUX_ORGANIZATION, then plux.json)")
	set.BoolVar(&c.json, "json", false, "print the result as JSON on stdout")
	if withApp {
		set.StringVar(&c.app, "app", "", "the app `id` (default plux.json)")
		set.StringVar(&c.dir, "C", ".", "the project `directory`")
	}
}

// resolve fills unset values from the environment and plux.json.
func (c *common) resolve() error {
	p, err := c.readProject()
	if err != nil {
		return err
	}
	switch {
	case c.server != "":
		c.serverFrom = "--server"
	case os.Getenv(serverEnv) != "":
		c.serverFrom = "$" + serverEnv
	case p.Server != "":
		c.serverFrom = c.project
	}
	c.server = firstOf(c.server, os.Getenv(serverEnv), p.Server)
	c.org = firstOf(c.org, os.Getenv(orgEnv), p.Organization)
	c.app = firstOf(c.app, p.App)
	if c.server == "" {
		return usageError("no server: pass --server, set " + serverEnv + " or point the project at one with plux init" + c.lookedIn())
	}
	u, err := url.Parse(c.server)
	if err != nil || (u.Scheme != "https" && u.Scheme != "http") || u.Host == "" {
		return usageError("the server must be an http(s) URL")
	}
	c.server = strings.TrimSuffix(c.server, "/")
	return nil
}

// readProject reads the plux.json of the project directory, recording its path; none is an empty configuration.
func (c *common) readProject() (projectConfig, error) {
	var p projectConfig
	c.project = ""
	if c.dir == "" {
		return p, nil
	}
	path := filepath.Join(c.dir, projectFile)
	data, err := os.ReadFile(path) //nolint:gosec // G304: the project directory the user named
	if err != nil {
		return p, nil //nolint:nilerr // no plux.json: the flags and the environment are all there is
	}
	if err := json.Unmarshal(data, &p); err != nil {
		return p, fmt.Errorf("read %s: %w", path, err)
	}
	c.project = path
	return p, nil
}

// lookedIn says, for an error about a missing value, which project directory had no plux.json; empty when one was
// read or none was looked for.
func (c common) lookedIn() string {
	if c.project != "" || c.dir == "" {
		return ""
	}
	return " (no " + projectFile + " in " + c.dir + "; pass -C dir to name the project)"
}

// notSignedIn is the error of a command with no credential for the server; it names where the server came from, so a
// sign-in to another server (plux login --server …) is told apart from the project's (#280).
func notSignedIn(c common) error {
	switch {
	case c.serverFrom == "$"+serverEnv:
		return authError("not signed in to " + c.server + " (from $" + serverEnv + "): run plux login or set " + tokenEnv)
	case c.serverFrom != "" && c.serverFrom != "--server":
		return authError("not signed in to " + c.server + " (named by " + c.serverFrom + "): run plux login or set " + tokenEnv +
			", or point the project at another server with plux init --server url --app id")
	default:
		return authError("not signed in to " + c.server + ": run plux login or set " + tokenEnv)
	}
}

func firstOf(vs ...string) string {
	for _, v := range vs {
		if v != "" {
			return v
		}
	}
	return ""
}

// usageError marks a failure as a usage error (exit 2).
type usageError string

func (e usageError) Error() string { return string(e) }

// authError marks a missing credential (exit 3).
type authError string

func (e authError) Error() string { return string(e) }

// clients are the typed API clients of one server.
type clients struct {
	identity pluxv1connect.IdentityServiceClient
	app      pluxv1connect.AppServiceClient
	plugin   pluxv1connect.PluginServiceClient
	document pluxv1connect.DocumentServiceClient
	publish  pluxv1connect.PublishServiceClient
	release  pluxv1connect.ReleaseServiceClient
	manifest pluxv1connect.ManifestServiceClient
	fn       pluxv1connect.FunctionAdminServiceClient
	search   pluxv1connect.SearchServiceClient
	gitExp   pluxv1connect.GitExportServiceClient
	dev      pluxv1connect.DevSessionServiceClient
	http     *http.Client
	server   string
	token    string
	org      string
	// notices is where a download says that it waits; nil says nothing.
	notices io.Writer
	// wait sleeps out a request limit, ending with ctx; nil sleeps.
	// Replaceable in tests.
	wait func(ctx context.Context, d time.Duration) error
}

// connect builds clients for a server; with needToken, a missing token is
// an authError.
func (e env) connect(c common, needToken bool) (*clients, error) {
	token, err := e.creds.load(c.server)
	if err != nil {
		return nil, err
	}
	if needToken && token == "" {
		return nil, notSignedIn(c)
	}
	opts := connect.WithInterceptors(e.headers(c.server, token, c.org))
	return &clients{
		identity: pluxv1connect.NewIdentityServiceClient(e.httpClient, c.server, opts),
		app:      pluxv1connect.NewAppServiceClient(e.httpClient, c.server, opts),
		plugin:   pluxv1connect.NewPluginServiceClient(e.httpClient, c.server, opts),
		document: pluxv1connect.NewDocumentServiceClient(e.httpClient, c.server, opts),
		publish:  pluxv1connect.NewPublishServiceClient(e.httpClient, c.server, opts),
		release:  pluxv1connect.NewReleaseServiceClient(e.httpClient, c.server, opts),
		manifest: pluxv1connect.NewManifestServiceClient(e.httpClient, c.server, opts),
		fn:       pluxv1connect.NewFunctionAdminServiceClient(e.httpClient, c.server, opts),
		search:   pluxv1connect.NewSearchServiceClient(e.httpClient, c.server, opts),
		gitExp:   pluxv1connect.NewGitExportServiceClient(e.httpClient, c.server, opts),
		dev:      pluxv1connect.NewDevSessionServiceClient(e.httpClient, c.server, opts),
		http:     e.httpClient, server: c.server, token: token, org: c.org, notices: e.stderr,
	}, nil
}

// headers adds the credential and organisation to every call.
type headers struct {
	token, org string
	// step, when set, obtains and attaches a step-up grant: a call the
	// server refuses with PLX-6200 or PLX-6201 is repeated once with the
	// grant of a ceremony the person completes in the browser (SEC-103).
	step *stepUpper
}

// headers returns the interceptor that signs a command's calls.
func (e env) headers(server, token, org string) headers {
	h := headers{token: token, org: org}
	if token != "" {
		h.step = e.newStepUpper(server, token)
	}
	return h
}

func (h headers) set(hd http.Header) {
	if h.token != "" {
		hd.Set("Authorization", "Bearer "+h.token)
	}
	if h.org != "" {
		hd.Set("X-Plux-Organization", h.org)
	}
}

func (h headers) WrapUnary(next connect.UnaryFunc) connect.UnaryFunc {
	return func(ctx context.Context, r connect.AnyRequest) (connect.AnyResponse, error) {
		h.set(r.Header())
		if h.step == nil {
			return next(ctx, r)
		}
		return h.withStepUp(ctx, r, next)
	}
}

// withStepUp sends a call with the grant the command holds and, when the
// server refuses it for want of a step-up, runs the ceremony and sends it
// once more.
func (h headers) withStepUp(ctx context.Context, r connect.AnyRequest, next connect.UnaryFunc) (connect.AnyResponse, error) {
	procedure := r.Spec().Procedure
	if err := h.step.attach(r.Header(), procedure); err != nil {
		return nil, err
	}
	res, err := next(ctx, r)
	if !needsStepUp(err) {
		return res, err
	}
	if serr := h.step.obtain(ctx); serr != nil {
		return nil, fmt.Errorf("%w\n%w", err, serr)
	}
	if err := h.step.attach(r.Header(), procedure); err != nil {
		return nil, err
	}
	return next(ctx, r)
}

func (h headers) WrapStreamingClient(next connect.StreamingClientFunc) connect.StreamingClientFunc {
	return func(ctx context.Context, s connect.Spec) connect.StreamingClientConn {
		conn := next(ctx, s)
		h.set(conn.RequestHeader())
		return conn
	}
}

func (headers) WrapStreamingHandler(next connect.StreamingHandlerFunc) connect.StreamingHandlerFunc {
	return next
}

// fail reports an error and returns its exit code.
func (e env) fail(cmd string, err error) int {
	_, _ = fmt.Fprintf(e.stderr, "%s %s: %v\n", name, cmd, err)
	var u usageError
	var a authError
	var ce *connect.Error
	switch {
	case errors.As(err, &u):
		return exitUsage
	case errors.As(err, &a):
		return exitAuth
	case errors.As(err, &ce) && (ce.Code() == connect.CodeUnauthenticated):
		return exitAuth
	case errors.As(err, &ce) && ce.Code() == connect.CodeUnavailable:
		return exitUnavailable
	}
	var ue *url.Error
	if errors.As(err, &ue) {
		return exitUnavailable
	}
	return exitFailed
}

// emit prints v as JSON with --json, else the text.
func (e env) emit(jsonOut bool, v any, text string) int {
	if jsonOut {
		enc := json.NewEncoder(e.stdout)
		enc.SetIndent("", "  ")
		if err := enc.Encode(v); err != nil {
			return e.fail("output", err)
		}
		return exitOK
	}
	if text != "" {
		_, _ = fmt.Fprint(e.stdout, strings.TrimSuffix(text, "\n")+"\n")
	}
	return exitOK
}

// parse parses a command's flags; positional arguments are returned.
func parse(set *flag.FlagSet, args []string, stderr io.Writer, usage string, positional int) ([]string, int, bool) {
	set.SetOutput(stderr)
	set.Usage = func() {
		_, _ = fmt.Fprint(set.Output(), usage+"\n\nFlags:\n")
		set.PrintDefaults()
	}
	if err := set.Parse(args); err != nil {
		if errors.Is(err, flag.ErrHelp) {
			return nil, exitOK, false
		}
		return nil, exitUsage, false
	}
	if positional >= 0 && set.NArg() != positional {
		set.Usage()
		return nil, exitUsage, false
	}
	return set.Args(), exitOK, true
}

// needApp checks that an app is known.
func needApp(c common) error {
	switch {
	case c.app != "":
		return nil
	case c.project != "":
		return usageError("no app in " + c.project + ": pass --app or run plux init")
	default:
		return usageError("no app: pass --app or run plux init" + c.lookedIn())
	}
}
