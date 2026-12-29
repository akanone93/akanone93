// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package main

import (
	"fmt"
	"io"
	"os"
	"path/filepath"

	"github.com/nightCode42/plux3/backend/internal/buildinfo"
)

// name is the binary name used in output and usage text.
const name = "plux"

// usage lists the commands this binary accepts.
const usage = `Usage: plux <command> [flags]

Commands:
  login       Sign in to a Plux Server (device authorization grant)
  logout      Forget the stored token
  whoami      Show the signed-in user
  init        Record the project's server, organisation and app in plux.json
  doctor      Check the project, server, credential and app
  validate    Validate a project directory offline
  build       Compile a project directory into bundles offline
  codegen     Write a project's typed Dart API into the host app
  test        Run the project's test scenarios headlessly with Flutter
  diff        Compare the project with the server's drafts
  publish     Upload, publish and optionally release and promote
  pull        Download a channel's release and keys as the host's baseline
  release     list | promote | rollback releases
  export      Write the server's drafts into the project
  import      Replace the server's drafts with the project, or import openapi | graphql
  mock        Serve an OpenAPI document as a mock API
  keys        List an environment's public keys
  native      scan | sync the host app's native catalogue
  fn          new | build | test | invoke | deploy | promote | alias | versions | logs | triggers of Plux Functions
  dev         pair a device, push saved changes to it, drive it and watch its logs and traces
  security    config show | set | diff an environment's security configuration
  l10n        pull | push | export | import | status | extract | pseudo of an app's translations
  golden      run | approve | status of golden (visual regression) tests
  render-worker  serve the visual-diff renders of release requests (the render worker image)
  config      set | get | list | delete an environment's server-held configuration values
  license     inspect a licence file and its signature
  admin       license: show the installation's enterprise licence state
  roles       list, show, create, update and delete roles
  policies    list, show, put, delete and export approval policies
  approvals   list, show, approve and reject requests for approval
  breakglass  list emergency actions and complete their post-hoc reviews
  freeze      list, put and delete change-freeze windows
  compliance  produce a signed compliance report and verify one offline
  grants      grant roles to people and teams on the organisation, an app or an environment
  restrictions  create, list and delete restrictions that remove permissions whatever the grants
  access      explain why a person can or cannot use a permission, or simulate a change
  teams       list, create and delete teams; add and remove their members
  sessions    list the sessions and tokens of the organisation's members, and end one
  tokens      revoke an access token
  notifications  inbox, subscriptions and channels for events
  webhooks    outbound webhooks (Standard Webhooks)
  ussd        codes, adapters, simulate, debug and more of the USSD channel
  sms         list and check the SMS templates of a project
  rollout     create | show | pause | resume | abort | list staged rollouts with health gates
  flags       list | get | set | delete an environment's feature flags
  experiment  create | start | stop | results | holdout | promote experiments
  dsr         export | erase | status of data subject requests; map of where personal data is stored
  audit       reconstruct what a user saw (a signed, read-only reconstruction release); list reconstructions
  ai          page | refine | list | show | accept | reject | cancel | status | usage | provider | model | policy: ask a model for a change and review it
  search      full-text search over the apps, plugins, pages, components, templates, translation keys and functions
  git         export | import an app's source through a Git repository
  analytics   query rollups; show and change retention; set the OTLP export
  control     kill switches, mandatory update and forced rollback of a channel
  create      Generate the Flutter project of a no-code app
  completion  Print a shell completion script (bash, zsh, fish, powershell)
  version     Print version information
  help        Show this help

Run 'plux <command> -h' (or 'plux help <command>') for the flags or subcommands of a command.
`

// Exit codes: 0 success, 1 the command ran and failed (a project with
// errors, output that cannot be written, a failed publish), 2 usage
// error, 3 not signed in or refused, 4 server unreachable (CLI-007).
const (
	exitOK     = 0
	exitFailed = 1
	exitUsage  = 2
)

// main delegates to run so that the command logic is testable without
// terminating the test process.
func main() {
	os.Exit(run(os.Args[1:], os.Stdout, os.Stderr))
}

// run executes the command given by args and returns the process exit code.
func run(args []string, stdout, stderr io.Writer) int {
	if last := len(args) - 1; last > 0 && (args[last] == "-h" || args[last] == "--help") {
		// The usage a command is asked for is its answer, not an error: it goes
		// to standard output, as plux help <command> prints it.
		stderr = stdout
	}
	if len(args) > 0 {
		switch args[0] {
		case "validate":
			return validate(args[1:], stdout, stderr)
		case "build":
			return build(args[1:], stdout, stderr)
		case "codegen":
			return codegenCmd(args[1:], stdout, stderr)
		case "test":
			return newEnv(stdout, stderr).testCmd(args[1:])
		case "version", "--version":
			return version(args[1:], stdout, stderr)
		}
		e := newEnv(stdout, stderr)
		if len(args) == 2 && args[0] == "help" {
			return e.help(args[1])
		}
		if len(args) == 2 && groups[args[0]] && isHelp(args[1]) {
			return e.help(args[0])
		}
		if cmd, ok := e.commands()[args[0]]; ok {
			return cmd(args[1:])
		}
	}
	if len(args) != 1 {
		_, _ = fmt.Fprint(stderr, usage)
		return exitUsage
	}
	switch args[0] {
	case "help", "-h", "--help":
		_, _ = fmt.Fprint(stdout, usage)
		return exitOK
	default:
		_, _ = fmt.Fprintf(stderr, "%s: unknown command %q\n\n%s", name, args[0], usage)
		return exitUsage
	}
}

const versionUsage = "Usage: plux version\n\nPrints the version, commit, commit date, Go version and platform of the binary.\n"

// version prints the binary's build information.
func version(args []string, stdout, stderr io.Writer) int {
	switch {
	case len(args) == 0:
		_, _ = fmt.Fprintln(stdout, name, buildinfo.Get())
		return exitOK
	case len(args) == 1 && isHelp(args[0]):
		_, _ = fmt.Fprint(stdout, versionUsage)
		return exitOK
	default:
		_, _ = fmt.Fprint(stderr, versionUsage)
		return exitUsage
	}
}

// groups are the commands whose first argument names a subcommand. Asked for
// help, a group prints the usage it prints when called without a subcommand;
// it is listed here, not found by trying, so that help never runs a command
// that acts without arguments (login, whoami, doctor).
var groups = map[string]bool{
	"access": true, "admin": true, "ai": true, "analytics": true, "approvals": true, "audit": true, "breakglass": true,
	"completion": true, "compliance": true, "config": true, "control": true, "dsr": true, "experiment": true,
	"flags": true, "freeze": true, "git": true, "golden": true, "grants": true, "l10n": true, "license": true,
	"native": true, "notifications": true, "policies": true, "release": true, "render-worker": true,
	"restrictions": true, "roles": true, "rollout": true, "security": true, "sessions": true, "sms": true, "teams": true,
	"tokens": true, "ussd": true, "webhooks": true,
}

// isHelp reports whether a group's first argument asks for its usage.
func isHelp(arg string) bool {
	return arg == "-h" || arg == "--help" || arg == "help"
}

// help prints a command's usage on standard output and exits 0: a group's
// usage, or the flags of any other command. An unknown command is a usage
// error.
func (e env) help(cmd string) int {
	switch cmd {
	case "validate", "build", "codegen", "test", "version":
		return run([]string{cmd, "-h"}, e.stdout, e.stdout)
	}
	// Both streams go to standard output: the usage is the answer asked for.
	impl, ok := newEnv(e.stdout, e.stdout).commands()[cmd]
	switch {
	case !ok:
		_, _ = fmt.Fprintf(e.stderr, "%s: unknown command %q\n\n%s", name, cmd, usage)
		return exitUsage
	case !groups[cmd]:
		return impl([]string{"-h"})
	case impl(nil) == exitUsage:
		return exitOK
	default:
		return exitFailed
	}
}

// shownPath is a path as a message shows it: absolute, so that "." or a
// relative name is not read as part of the sentence (build log #77). A path
// that cannot be made absolute is shown as given. The sentence does not end
// with a full stop after it.
func shownPath(p string) string {
	if abs, err := filepath.Abs(p); err == nil {
		return abs
	}
	return p
}

// commands maps the server commands to their implementations.
func (e env) commands() map[string]func([]string) int {
	return map[string]func([]string) int{
		"login": e.login, "logout": e.logout, "whoami": e.whoami, "init": e.initProject, "doctor": e.doctor,
		"diff": e.diff, "publish": e.publish, "pull": e.pull, "release": e.release, "export": e.export,
		"import": e.importCmd, "mock": e.mockCmd, "keys": e.keys, "native": e.native, "security": e.security, "config": e.config, "create": e.create, "completion": e.completion, "fn": e.fn, "l10n": e.l10n, "golden": e.golden, "render-worker": e.renderWorker, "license": e.license, "admin": e.admin, "roles": e.roles, "policies": e.policies, "approvals": e.approvals, "breakglass": e.breakglass, "freeze": e.freeze, "compliance": e.compliance, "grants": e.grants, "restrictions": e.restrictions, "access": e.access, "teams": e.teams, "sessions": e.sessions, "tokens": e.tokens, "notifications": e.notifications, "webhooks": e.webhooks, "dsr": e.dsr, "rollout": e.rollout, "audit": e.audit, "flags": e.flags, "experiment": e.experiment, "dev": e.dev,
		"ai": e.ai, "search": e.search, "git": e.git, "analytics": e.analytics, "control": e.control, "ussd": e.ussd, "sms": e.sms,
	}
}
