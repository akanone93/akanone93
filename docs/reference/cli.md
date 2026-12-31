# CLI Reference

`plux` is the command-line interface for developers and CI (spec §22.1). It is one Go binary, `backend/cmd/plux`, with a second one beside it, `plux-ussd`, which `plux ussd simulate` and `plux ussd adapters test` start; that one is under the AGPL because it runs server code ([ADR-0022](../adr/0022-open-core-licensing.md)). This page documents the commands that exist; later phases add the commands `CLI-003` names for them.

## Install

Every `backend/v*` release ships `plux` for Linux, macOS and Windows on amd64 and arm64, built reproducibly, with a `SHA256SUMS` file signed by the release workflow and SLSA provenance (`CLI-001`, `CI-004`).

| Method | Command |
|---|---|
| Install script (Linux, macOS) | `curl -fsSL https://raw.githubusercontent.com/nightCode42/plux3/main/scripts/install.sh \| sh` — checks the archive against `SHA256SUMS` and the signature with cosign; `PLUX_VERSION`, `PLUX_INSTALL_DIR` (default `~/.local/bin`) adjust it |
| Homebrew, Scoop | The release carries `plux.rb` and `plux.json`; the maintainer publishes them to the tap and bucket |
| Container | `docker run ghcr.io/nightcode42/plux:<version>` — distroless, signed with cosign, SBOM and provenance attached |
| From source | `go install github.com/nightCode42/plux3/backend/cmd/plux@v<version>`, and the same with `cmd/plux-ussd` for USSD sessions (Go maps `v<version>` to the `backend/v<version>` tag) |

To verify a download by hand:

```bash
cosign verify-blob --bundle SHA256SUMS.sigstore.json \
  --certificate-identity "https://github.com/nightCode42/plux3/.github/workflows/release.yml@refs/tags/backend/v<version>" \
  --certificate-oidc-issuer https://token.actions.githubusercontent.com SHA256SUMS
sha256sum --check --ignore-missing SHA256SUMS
```

## Commands

| Command | Does |
|---|---|
| `plux login [--server url]` | Signs in with the OAuth 2.0 device authorization grant: prints a code and a URL, waits (`--timeout`, default 10 minutes) until someone approves the code in Studio, and stores the token (below) (`CLI-002`). The URL is Studio's **Approve a command-line sign-in** page (`<studio>/device`, `server.studioBaseURL` or else the public URL): it never approves on arrival, asks the person to confirm they started the sign-in and that the code matches, and needs a session that presented a security key. |
| `plux logout [--server url]` | Forgets the stored token for the server. |
| `plux whoami` | Shows the signed-in user and their organisations; with `--org`, their permissions there. |
| `plux init --server url --org id --app id-or-key [-C dir] [--env key] [--packages names] [--project dir]` | In a Plux project, or an empty directory a project export will fill: writes `plux.json`, naming the server, organisation, app and the environment publishes go to (default `development`). It holds no secret and is meant to be committed. Run it again with other values to point the project at another server, organisation or app: with another server it takes the organisation and app from its flags only (the old ones are the old server's), so `--app` is needed, and it says what `plux.json` named before. In a Flutter app — a `pubspec.yaml` on the Flutter SDK and no `app.json` — sets the app up as a Plux host (`HST-032`, below). A directory holding both is a usage error. |
| `plux doctor [-C dir]` | Checks, in order, the project (`plux.json`, and that it compiles), the configuration, the server's `/readyz`, the credential, the sign-in and the app. |
| `plux validate [--json] <project-dir>` | Compiles a project in the [Git layout](document-model.md#1-project-layout) and reports every diagnostic, without a server. |
| `plux build [--dev] [--json] -o <out-dir> <project-dir>` | Compiles the project and writes its bundles, without a server (below). |
| `plux codegen [--host dir] [-o file] <project-dir>` | Compiles the project, without a server, and writes its typed Dart API into the host app (`--host`, default `.`) as `lib/plux/plux.g.dart` (`-o`, relative to the host) (`HST-030`): `PluxScreens` (a builder per routed page, with typed parameters and its typed result: `push`, `view`, `page`), `PluxComponents` (a view builder per exported component, with typed props), a class per host event and `PluxHostEvents` streams, `PluxAppState` (a typed handle per exposed state entry) and `PluxFlags`, plus a class per declared type. Misuse is a compile error in the host. The output is deterministic; an unchanged API leaves the file untouched. It reads a local project; reading a pulled release instead is planned with the quick start (P10). |
| `plux diff [-C dir]` | Lists the files the local project adds, changes or lacks against the server's drafts; JSON documents compare by their canonical form. Exits 1 when there are differences. |
| `plux publish [-C dir] [--env key] [--release] [--promote env[/channel]] [--wait duration] [--notes text] [--acknowledge-warnings] [--no-import]` | Uploads the project as the app's drafts (unless `--no-import`), publishes the app bundle and every plugin to the environment, waits for each job and prints its diagnostics; with `--release` or `--promote` it creates a release of exactly the versions just published and promotes it. A promotion then waits, up to `--wait` (default `2m`; `0` does not wait), until the worker has signed the channel's manifest for it, so devices are served the release and `pull` and `keys` see it at once; it fails if the manifest is not signed in time (a server with the worker role signs it). Exits 1 when a publish fails. |
| `plux pull [-C dir] [--env key] [--channel key] [-o dir]` | Downloads the release a channel points at (default `production/production`) into the host app as its baseline (`CLI-004`, `SYN-007`): `<dir>/bundles/<plugin>.pxb` (the app bundle is `_app.pxb`), `<dir>/keys.json` with the environment's root public keys, and `<dir>/baseline.json`, which lists every bundle with its plugin key, version, bundle hash and the signature publish made over that hash (`keyId`, `algorithm`, `signature` in base64), so the runtime verifies the baseline before loading it (ADR-0029). A confidential release (`SEC-053`) is delivered sealed: `pull` writes its keys alone, never its bundles, and `plux create` reads the shell from them but embeds the keys alone; the app syncs the release on first launch. `<dir>/assets/<sha256>` holds the asset files the release uses. `-o` defaults to `assets/plux`, relative to the working directory: run it from the host app, and list `assets/plux/`, `assets/plux/bundles/` and `assets/plux/assets/` under `flutter: assets:` in its `pubspec.yaml` (Flutter's asset directories are not recursive; [apps/starter](../../apps/starter/pubspec.yaml) shows it). Every bundle is checked against its bundle hash before it is written. Before the channel's first release it writes only the environment's keys (`keys.json`, and `root.json` when the environment has a root), so a host app's debug build can verify the first release it syncs (`DEV-040`); `plux create` still needs a release. |
| `plux release list [-C dir] [--env key]` | Lists releases, newest first. |
| `plux release promote --env key [--channel key] [--wait duration] <sequence>` | Points a channel (default `production`) at a release and waits, as `publish --promote` does, for its signed manifest. |
| `plux release rollback --env key [--channel key] [--notes text] [--wait duration] <to-sequence>` | Creates a new release with the content of an earlier one, points the channel at it (`REL-006`) and waits for its signed manifest. |
| `plux export [-C dir] [-o dir]` | Writes the server's drafts in the Git layout. |
| `plux import [-C dir] [--prune]` | Replaces the server's drafts with the local project, on the server and app `plux.json` names (or `--server`, `--app`). A plugin the app has and the project does not — such as the starter plugin of an app made in Studio — is left as it is and named; `--prune` moves each such plugin (archived ones aside) to the trash, where it stays restorable for 30 days. |
| `plux import openapi <file> [-o out]` | Reads an OpenAPI 3.x document offline and writes a data-source fragment — `dataSources`, `types`, variables and base URLs, as canonical JSON — for `app.json` or a plugin (`DAT-002`). A construct with no Plux type is reported with its location, and its operation is left out. |
| `plux import graphql <schema.graphql> <operations.graphql>... [-o out]` | The same from a GraphQL schema and the operations a plugin uses. |
| `plux mock <openapi-file> [--addr 127.0.0.1:0] [--seed n]` | Serves every operation of an OpenAPI document from its examples, or from values generated from its schemas with a fixed seed, on the loopback interface unless `--addr` names another (`TST-004`). |
| `plux test [-C dir] [--junit file] [--flutter path] [--report --app id]` | Runs the project's test scenarios (`tests/**/*.scenario.yaml` or `.json`, or the `tests` glob of `plux.yaml`) headlessly with Flutter's test harness and the real runtime, signed with a key made for the run; `--junit` writes JUnit XML; `--report` also records the run on the server with the caller's credential (needs `plugin.edit`; `--label`, `--source`, `--report-key`), where Studio lists it (`TST-001`, `TST-002`; [testing guide](../guides/testing.md)). Exit codes: 0 every scenario passed, 1 a scenario failed or has errors, 2 usage error, 3 not signed in or refused and 4 server unreachable (with `--report`). |
| `plux keys [-C dir] [--env key]` | Lists the public keys an environment's manifests and bundles are signed with. |
| `plux security config show\|set\|diff [--env key] [-C dir] [--app id] [--json]` | Reads and sets an environment's security configuration (`SEC-180`, `SEC-182`): `show` prints the profile, the version, the hash of the device configuration and every setting with its source (profile or override); `diff` lists only the overrides; `set --profile name --expected-version n [--set key=value]... [--file overrides.json]` replaces the profile and the overrides, and fails with a revision conflict if the version moved. An override that loosens the profile is refused (`PLX-6041`), as is one outside a setting's bounds (`PLX-6042`). See the [configuration guide](../guides/configuration.md). |
| `plux config set <key> --tier server-bound\|live [--type string\|integer\|decimal\|boolean] (--value v \| --value-stdin) [--sensitive] [--strict] [--expected-version n] [--env key]` | Creates or changes a server-held configuration value of an environment (`DAT-090`, [ADR-0061](../adr/0061-server-held-configuration.md)); needs `app.manage`. A sensitive value is read from standard input, so it stays out of the process list, and is sealed at rest and never printed again. `--expected-version` makes the change fail if someone else changed the value since you read it. |
| `plux config get <key>`, `list`, `delete <key>` `[--env key] [--json]` | Shows a value (a sensitive one without its content), lists an environment's values with their tier, type, version and the epoch, or removes a value. |
| `plux native scan [--host dir] [-o file] [--build id]` | Writes the host app's native catalogue, `plux.catalogue.json`, by static analysis, with no change to its code (`CLI-006`, [ADR-0041](../adr/0041-native-catalogue-and-host-builds.md)): it runs `dart run plux_native_scan` in the host project (`--host`, default `.`), which needs `plux_native_scan` as a dev dependency, with the slot classes `plux.yaml` lists and the host build (below). The scanner's problems, such as a type with no document type, are printed with their locations; its exit code is the command's. |
| `plux native sync [--build id] [--host dir] [--catalogue file] [-C dir]` | Uploads the catalogue of one host build (`NativeCatalogueService`). A build's catalogue never changes: the same content again changes nothing, and other content is refused (`PLX-8032`), so a new build needs its own identifier. Needs the `release.publish` permission. |
| `plux create <app> --out dir \| --zip file \| --git remote [--branch name] [--env key] [--channel key] [--name text] [--application-id id] [--bundle-id id] [--version x.y.z+n] [--icon file.png] [--splash #RRGGBB] [--router none\|go_router\|auto_route] [--plux-path dir]` | Generates the ready-to-build Flutter project of a no-code app (`GEN-001`, [ADR-0024](../adr/0024-no-code-generated-projects.md), below), written into a new or empty directory, as one zip, or committed and pushed to a Git remote and branch (default `main`) with your own `git` and credentials (`GEN-003`); a remote that starts with `-` or holds spaces, or a branch name git would refuse, is rejected before anything runs. |
| `plux fn new <name> [--placement server\|device] [--sdk dir] [-C dir]` | Creates `functions/<name>/` with a Rust crate on the `plux-fn` SDK, a typed handler and `function.json` with a test case ([functions guide](../guides/functions.md)). |
| `plux fn build <name> [--verify] [--sdk dir] [-C dir] [--json]` | Fetches the dependencies' published archives from Cargo's cache (as `fn deploy`) and builds the module with the local toolchain, without a sandbox, for development only: the server rebuilds in its sandbox on deploy. Writes the module, the schemas and the provenance to `functions/<name>/target/plux/`, which `validate`, `build` and `codegen` read offline (`CLI-005`); `--verify` builds twice and compares (`FN-019`). |
| `plux fn test <name> [--skip-native] [--sdk dir] [-C dir] [--json]` | Runs `cargo test` in `functions/.target`, the build directory every function of the project shares, builds the module and runs every stored case of `function.json` on the function host; a device function also runs on `wazero`'s interpreter, the stand-in for the device engine (`FN-030`, `FN-031`). |
| `plux fn invoke <name> --input json\|@file [--claims json\|@file] [-C dir] [--json]` | Runs the module `plux fn build` wrote on the function host, locally, under the limits and capabilities `function.json` declares. |
| `plux fn deploy <name> [--env key] [--alias name] [--sdk dir] [-C dir] [--app id] [--json]` | Resolves `plux-fn` to the pinned SDK (`--sdk`, `$PLUX_SDK`, or the copy next to `plux`), uploads the crate and the published archives of its dependencies that the server does not hold yet, waits for the server's sandboxed build and stored tests, and deploys the next version, numbered per app (`FN-006`); a production environment needs `function.deploy.production` with step-up (`FN-007`) and passing tests (`FN-031`). |
| `plux fn promote <name>@<version> --from <env> --to <env> [--alias name] [-C dir] [--app id] [--json]` | Copies a version to another environment without rebuilding it: the same number, module and signature (`FN-006`). A release promotion is refused until every function version it pins has been promoted to its environment. |
| `plux fn alias <name> <alias> <version> [--env key] [-C dir] [--app id] [--json]` | Points an alias at an existing version of the environment. |
| `plux fn versions <name> [--env key] [-C dir] [--app id] [--json]` | Lists the versions of a function in an environment, newest first, with their aliases. |
| `plux fn logs <name> [--version n] [--since 15m] [-n lines] [--follow] [--env key] [-C dir] [--app id] [--json]` | Shows the lines a function logged, oldest first (`FN-032`). |
| `plux fn triggers list\|hook-list [-C dir] [--app id] [--json]` | Lists an app's schedules, or its inbound webhooks (`FN-025`). |
| `plux fn triggers create --function name --alias name --cron expr [--env key] [--tz zone] [--input json] [-C dir] [--app id] [--json]` | Runs a function alias on a schedule: five cron fields or a macro such as `@daily`, in an IANA time zone (UTC by default), with a fixed input; the function must be able to run at AL0 without a device (`PLX-6002`). The app and environment default from `plux.json`, as for every `plux fn` command; the environment is named by key (or id) and must be the app's. |
| `plux fn triggers hook-create --function name --alias name [--env key] [--verifier name] [--secret-env VAR] [-C dir] [--app id] [--json]` | Opens `/hooks/<app>/<function>` to signed inbound webhooks; a provider's signing secret is read from the environment variable `--secret-env` names, never from a flag, and a generated one is printed once. |
| `plux fn triggers delete\|hook-delete <id>`, `plux fn triggers hook-rotate [--overlap 24h] <id>` | Removes a schedule or closes a webhook; issues a new webhook secret, the old one staying valid for the overlap. |
| `plux dev [--app id] [--env key] [--dir path]` | Opens a dev session for a non-production environment, prints the pairing link, watches the project directory and pushes every saved JSON document to the paired devices; Ctrl-C ends the session (`DEV-041`, below). |
| `plux dev logs [--session id] [--device id] [--filter kind\|text] [--since seq] [--json]` | Watches the session's events, one line each (`DEV-021`). |
| `plux dev trace export --out file [--session id] [--device id]`, `plux dev trace show [--filter kind\|text] [--json] <file>` | Saves the retained events as a redacted trace file; reads one offline. A file that cannot be read fails with `PLX-9233`. |
| `plux dev open <route> [--param k=v]... [--locale tag] [--theme light\|dark\|system] [--text-scale n] [--mock source=state]... [--device id]` | Opens a screen on the device (`DEV-011`). |
| `plux dev set <scope> <path> <json>`, `mock <source> <state>`, `clock set\|advance\|reset [value]`, `lifecycle <event>`, `network <profile>`, `security-detect <kind>` | Drive the device's state, mocks, clock, lifecycle, network and security detections (`DEV-031`). |
| `plux dev pxl <expression>`, `screenshot --out file.png`, `inspect <node-path>`, `overlay <name> on\|off` | Evaluate PXL on the live state, capture the screen, highlight a node, switch a debugging overlay (`DEV-032` to `DEV-034`). |
| `plux roles list\|show <key>\|create <key>\|update <key>\|delete <key> [--name text] [--description text] [--permissions a,b] [--json]` | Lists the ten predefined roles and the organisation's custom roles, shows one with its permissions, and creates, changes or deletes a custom role (`GOV-002`, [permissions](permissions.md)). A custom role holds only permissions its creator holds; a permission may be limited to an environment as `<permission>:<environment>` (`GOV-003`). Creating and changing custom roles is an enterprise feature: without a licence that lists `custom-roles` the server refuses it (`PLX-8600`), while roles that exist keep working. Needs `roles.manage`. |
| `plux grants list [--user id] [--team id] [--app id]`, `create --role key (--user id \| --team id) [--scope organization\|app\|environment] [--app id] [--environment id]`, `update --role key <id>`, `delete <id>` `[--json]` | Lists, creates, changes and revokes role grants: a role held by a person or a team on the organisation, one app or one environment of an app (`GOV-003`). Needs `members.manage`. An organisation always keeps an owner (`PLX-8103`). |
| `plux restrictions create --patterns a,b [--subject-kind organization\|team\|user] [--subject id] [--app id] [--environment key] [--reason text]`, `list [--subject id] [--app id]`, `delete <id>` `[--json]` | Creates, lists and deletes restrictions: ceilings that remove permissions (names or the wildcards `*`, `area.*`, `area.feature.*`) from an organisation, a team or a person, whatever their grants say (`GOV-006`). Needs `restrictions.manage` with a step-up; one on the whole organisation needs an Owner. |
| `plux access explain --permission name [--user id] [--app id] [--environment key] [--grant-role key [--grant-team id] \| --restrict a,b [--restrict-kind kind] [--restrict-subject id]]` `[--json]` | Says why a person can or cannot use a permission in a scope, naming the grants that allow it and the restrictions that remove it (`GOV-007`). With `--grant-role` or `--restrict` it evaluates that change and saves nothing. Explaining your own access needs no permission; another person's needs `members.manage`. Rate-limited. |
| `plux teams list`, `create --name text <key>`, `delete <id>`, `add --team id <email>`, `remove --team id <user-id>` `[--json]` | Manages the organisation's teams and their members; grant a team its roles with `plux grants`. Adding someone without an account creates it and prints its invitation, once. |
| `plux license inspect [--public-key base64]... [--json] <file>` | Verifies a licence file offline and prints its organisation, expiry, grace period, features and limits (`GOV-030`, [ADR-0084](../adr/0084-enterprise-edition-and-licence-files.md)). |
| `plux admin license [--json]` | Shows the installation's licence state as the server reports it: absent, valid, grace, expired or invalid, with what it enables. Needs `organization.manage`. |
| `plux completion bash\|zsh\|fish\|powershell` | Prints a shell completion script (`CLI-008`), e.g. `source <(plux completion bash)`. |
| `plux version` | Prints the version, commit, commit date, Go version and platform of the binary. |
| `plux help` | Lists the commands. `plux <command> -h` (or `--help`, or `plux help <command>`) prints a command's flags, or a group's subcommands; a group also answers `plux <group> help`. Help is printed on standard output with exit code 0, and never runs the command. |

Flags come before positional arguments. Every server command accepts `--server`, `--org` and `--json`; those that act on an app also accept `--app` and `-C <project-dir>` (default `.`).

**Dev sessions (`plux dev`).** `plux dev` calls `CreateSession` for the app and the environment (`--env`, else `plux.json`, else `development`; a production environment is refused with `PLX-9203`), prints the session, the pairing link `plux-dev://pair?server=…&token=…` and when it expires, and then watches `--dir` (default `-C`, then `.`). The link carries the single-use pairing token: show it only to the person who is pairing. The CLI prints no QR code; open the link on the device, or have the host app's scanner read a code made from it. While no device is paired, the CLI asks for a fresh token 10 seconds before the old one expires and prints the new link.

The watcher scans every 50 ms with the standard library only. It looks at `*.json` files, ignores dot-files and directories whose name starts with a dot, and the build outputs `build`, `dist`, `out`, `target`, `node_modules` and `vendor`. A document that is saved with changed content is sent with `PushPatch` as one patch that replaces the whole document (`replace` at the root path), tagged with its plugin key; a file that is not valid JSON yet is skipped until the next save. The output lists the documents, the bundle hash, the round trip of the call, and for each device what it did (`applied`, `applied with reset`, `refused` with the error code, `offline`), then the diagnostics. The device's own apply time arrives as a `hot_apply` event, which the session prints as it comes. A patch the server refuses (`PLX-9207`) is printed and the watcher goes on. Ctrl-C calls `EndSession`; the session id is kept in `.plux/dev-session` of the project while the session lives, so that the commands below need no `--session`.

`plux dev logs` prints `<sequence> <time> <device> <kind> <summary>` per event, until interrupted. An action run (`action_trace`) is followed by its steps, indented one level more off the main branch, with timings and the node path; a function call (`function_call`) by the server log lines merged into it. `--filter` keeps the events of one payload kind (`log`, `action_trace`, `state_diff`, `network_call`, `function_call`, `sync`, `frame_timing`, `error`, `security_detection`, `command_result`, `hot_apply`, `screenshot`, `inspect`, `drop`, `connection`, `join_request`) or whose line contains the text, in any case; `--since` resumes after a sequence number; `--json` prints each event as one compact line of proto3 JSON. `plux dev trace show` prints the header of a trace file and its events the same way, without a server. The server writes a `connection` event when a device's socket opens (`connected`) or closes (`disconnected: <reason>`), and a `join_request` event when a signed-in phone asks to join the session and when that request ends (`phone "<name>" asks to join: waiting`, `joined`, `failed`, `denied`); the number to pick is shown in Studio only. A device cannot send either.

Every command that drives a device sends one `SendCommand`, prints `command <id> sent to <devices>`, and waits at most 10 seconds for the matching answer of each device, printing `<device>: <status> [result] [error]`. The exit code is 1 when a device does not answer `ok`, or does not answer in time. Without `--device`, the command goes to every device of the session. `clock set` takes an RFC 3339 time or Unix microseconds; `clock advance` a duration such as `90m` or microseconds. `lifecycle` takes `pause`, `resume`, `inactive`, `detached` or `memory-pressure`; `network` one of the profiles of `schema/devtools/network-profiles.json` (`good_wifi`, `offline`, `2g`, `3g`, `high_latency`, `packet_loss`); `security-detect` one of `root`, `hooking`, `debugger`, `emulator`, `repackaging`, `untrusted-installer`, `screen-capture`, `overlay`, `accessibility`; `overlay` one of `frame-chart`, `rebuild-counters`, `touch-targets`, `contrast`. The device refuses a `set` of a sensitive path (`PLX-9206`). `screenshot` also waits for the image and writes the PNG to `--out` (for several devices, with the device before the extension). The commands need `devsession.create`, `logs` and `trace export` need `devsession.observe`; the server decides.

**Setting up a host app (`plux init` in a Flutter app).** It fetches the environment's
root public keys (`--env`, as `plux keys`), then:

1. adds `plux_flutter` to `pubspec.yaml`'s dependencies, `plux_go_router` or
   `plux_auto_route` when the app depends on `go_router` or `auto_route`, and the optional
   packages the app uses: those `--packages` names (comma-separated: `plux_charts`,
   `plux_components`, `plux_db_drift`, `plux_location`, `plux_lottie`, `plux_maps`,
   `plux_markdown`, `plux_media`, `plux_player`, `plux_rive`, `plux_scanner`) and those the
   device actions and widgets of the Plux project at `--project <dir>` need (`RT-060`);
2. writes `plux.yaml` when the app has none, with the Android `applicationId` as `appId`
   when it finds one;
3. writes `lib/plux/plux_options.g.dart`: `PluxOptions` with the app, server and
   environment, the root keys embedded (`SEC-051`), and `PluxOptions.config()`, which
   registers the optional packages (`devicePackages`, `widgetPackages`, `nativeSlots`, `databaseAdapter`);
   with `plux_scanner`, which opens a page of its own, `PluxOptions.rootNavigatorKey` is
   the navigator it uses when `config()` gets none — give it to the app's `MaterialApp`;
4. calls `Plux.initialize(PluxOptions.config())` in `lib/main.dart` and wraps the app in
   a `PluxScope`, when `main` does nothing but `runApp(…)`; otherwise it prints the exact
   lines to add and leaves `main.dart` as it is;
5. runs the server checks of `plux doctor`.

Each step leaves what it already finished as it is, so a second run changes nothing. An
environment that has signed nothing yet has no key to embed: promote a release to it and
run `plux init` again. Until `plux_flutter` and the adapters are published, point the
added dependencies at this repository with `dependency_overrides`.

**Generating a no-code app (`plux create`).** It pulls the channel's release (default
`production/production`) as `plux pull` does, and reads the shell from it: the app's
name and entry route, push and deep links from the app bundle, and the device APIs the
plugins request. Flags give what a release does not hold: the identifiers (default
`com.example.<package>`; set your own before publishing), the version (default
`1.0.0+1`), the icon (a square PNG of 1024 to 4096 pixels; default a disc on the splash
colour) and the splash colour (default `#FFFFFF`). The project holds:

- the Android and iOS projects of the pinned Flutter, with the icons and launch screens,
  the permissions and usage descriptions the device APIs need, push (iOS entitlement and
  background mode, Android notification permission) and deep links (intent filters,
  associated domains, URL schemes);
- `lib/main.dart`, which starts Plux and shows the entry page — in debug builds under the
  Plux debug overlay, which pairs with a Studio dev session (`DEV-040`; a release build
  contains no dev tooling, `DEV-050`) — and `lib/plux/plux_options.g.dart` with the
  environment's root keys and, as `devRootKeys`, the `development` environment's, which
  alone verify a dev session's bundles (none when the app has no development key yet, which
  `plux create` says; a production environment's keys are never used for it);
- the release embedded under `assets/plux/`, `plux.yaml` and `plux.shell.json`, the
  shell settings it was generated from;
- `integration_test/app_test.dart`, which waits for the entry page on a device;
- `scripts/build_android.sh` and `scripts/build_ios.sh`, and GitHub Actions and GitLab
  CI templates for signed release builds, which read their secrets by name and hold none.

`--router` (default `none`) runs the navigation on `plux_go_router` or `plux_auto_route`,
with `go_router` or `auto_route` in the pubspec: `lib/main.dart` then wires the router as
the adapter's example does, with the entry page at `/` and the Plux pages at
`/plux/<route-name>` (`HST-034`). The adapters are not published yet, so a router flavour
resolves its adapter only with `--plux-path`, which reads each adapter from the directory
beside `plux_flutter`'s. The pubspec then overrides `plux_flutter` with the same path, because the adapters require a released version of it.

The same input gives the same files and the same zip bytes. Until `plux_flutter` is
published, `--plux-path` points the project at a checkout of it.

**Host builds and `plux.yaml`.** The host build is the string the host's devices report as
`PluxConfig.hostBuild`: `--build`, else `plux.yaml`'s `hostBuild`, else the `version` of
the host's `pubspec.yaml`, such as `1.4.0+52`; pass the same string to `PluxConfig`.
`plux.yaml`, at the host project's root, is read without a YAML library, so it keeps to
top-level `key: value` lines and lists of names:

```yaml
slots:            # the widget classes plugins may place as native slots (WGT-030)
  - MapCard
hostBuild: 1.4.0+52   # optional
appId: com.example.shop   # optional: the catalogue's host.appId
catalogueId: 01f0c450-6c00-7000-8000-000000000003   # optional: keeps the catalogue's ID
```

The catalogue keeps the ID of the file it replaces, so scanning unchanged code writes the
same bytes.

`validate` and `build` work fully offline against a local directory, so CI can check a change without a server (`CLI-005`). They run the compiler described in [compiler.md](compiler.md) with the registry's default limits and record the binary's version in every bundle.

`build` writes the app bundle to `<out-dir>/app/<key>.pxb` and one bundle per plugin to `<out-dir>/plugins/<key>.pxb`. A release build also writes each bundle's source map beside it as `<key>.sourcemap` (`CMP-041`); `--dev` builds development bundles, which embed their source maps instead. Files are written through a temporary file and a rename, so a reader never sees a partial bundle. Nothing is written when the project has errors.
| `plux ussd codes list\|register\|prove\|confirm\|release` | The organisation's short codes: list, register (`--country`, `--description`), print the number that proves ownership, or record the operator's written confirmation (`--reference`) (`CLI-010`). |
| `plux ussd codes routes show\|set` | What a short code opens. `set` reads the file `show --json` printed and names the version that was read, so a change in between is refused (`PLX-1030`). |
| `plux ussd adapters profiles\|list\|create\|update\|delete\|switch` | Connections to operators. `--file` holds `{"values":{},"secrets":{},"networks":[]}`; secrets can come from `--secrets-file` or stdin (`-`), never from an argument, and are never printed. |
| `plux ussd adapters test --profile id --config file` | Runs the adapter contract suite against a sandbox or live provider from this machine; you play the person at the prompts. `--report file` writes the result; exit 1 when a case fails (`CLI-011`). |
| `plux ussd runtimes list\|show\|enrol\|scopes\|rotate\|revoke` | Server runtimes. Changes need a step-up, which the command runs (`CLI-012`). |
| `plux ussd simulate` | Plays the project, or an app of the server with `--app`, on a simulated operator; see the [USSD simulator guide](../guides/ussd-simulator.md) (`CLI-009`). |
| `plux sms templates [--json] [dir]` | Lists and checks the SMS templates of a local project: parameters with types, languages present and missing, encoding (GSM-7 or UCS-2), and segments with empty and with typical parameters. Exit 1 on a compiler problem (`CLI-014`). |

### Delivery, governance and operations

`plux <command> -h` lists the flags of each. A command that needs a step-up prints the page on which to confirm it with a security key, and waits.

| Command | Does |
|---|---|
| `plux l10n pull\|push\|export\|import\|status\|extract\|pseudo` | Moves an app's translations between the project, the server and translators' files, reports their completeness, extracts literal text into keys and writes a pseudo-locale ([guide](../guides/localisation.md)). |
| `plux golden run\|approve\|status` | Runs an app's golden (visual regression) tests, approves new baselines and shows where they stand ([guide](../guides/testing.md)). |
| `plux render-worker serve` | Serves the visual-diff renders of release requests; the render worker image runs it. |
| `plux release report [--kind accessibility\|localisation] [--format json\|html] [--out file] <sequence>` | Writes a release's accessibility or localisation report. |
| `plux rollout create\|show\|pause\|resume\|abort\|list` | Schedules a release on a channel in stages with health gates, and controls it. |
| `plux control get\|kill\|unkill\|mandatory\|rollback` | Reads a channel's control document, switches a plugin, page, action graph, data source or function off and on, makes a release mandatory, and forces devices back to an earlier release. |
| `plux flags list\|get\|set\|delete --env key` | Manages an environment's feature flags. |
| `plux experiment create\|list\|get\|delete\|start\|stop\|results\|holdout\|promote` | Runs experiments: from a document to its results, and makes a variant the app. |
| `plux policies list\|show\|put\|delete\|export` | Manages approval policies. |
| `plux approvals list\|show\|approve\|reject` | Lists and decides requests for approval; nobody decides a change they asked for or made (`GOV-021`). |
| `plux breakglass list\|review` | Lists emergency actions and completes their reviews. |
| `plux freeze list\|put\|delete` | Manages change-freeze windows (enterprise). |
| `plux compliance report\|verify` | Produces a signed compliance report, and verifies one offline. |
| `plux sessions list\|revoke` | Lists the sessions and tokens of the organisation's members, and ends one. |
| `plux tokens revoke <id>` | Revokes an access token at once. |
| `plux notifications inbox\|read\|read-all\|types\|subscribe\|unsubscribe\|subscriptions\|channels\|channel-add\|channel-delete\|channel-test\|deliveries` | Reads the inbox, and manages subscriptions and channels ([guide](../guides/notifications.md)). |
| `plux webhooks list\|create\|delete\|rotate\|deliveries` | Manages outbound webhooks ([guide](../guides/notifications.md)). |
| `plux analytics query\|retention\|export\|files\|alerts\|errors` | Queries the rollups, shows and changes retention, and manages exports and alerts. |
| `plux dsr export\|erase\|status\|map` | Runs data subject requests, and maps where personal data is stored. |
| `plux audit reconstruct\|reconstructions` | Reconstructs what a user saw as a signed, read-only release. |
| `plux ai page [--plugin key \| --document path] [--detach] <prompt>`, `plugin [--plugin key]`, `graph [--plugin key \| --document path]`, `mock --document path` | Asks a model for a new page, the pages of a plugin with the way from one to the next, a new action graph, or mock data for the data sources of a document; `--document` names the page or the graph to change instead of making a new one (`AI-010`). Tells the progress on standard error and shows the proposal with its numbered changes (`AI-005`). A prompt of `-` is read from standard input. Nothing is in the draft until `accept`. A request that fails exits 1; an interrupt leaves it running. |
| `plux ai refine <proposal> <prompt>`, `list`, `show <proposal>`, `cancel <proposal>` | Asks for a change of a proposal, lists your own, shows one (`--json`: with the values before and after), stops a request that is still running. |
| `plux ai accept <proposal> [--changes numbers \| --skip-security]`, `reject <proposal>` | Writes the changes to the draft as one step, or closes the proposal. Changes that touch security are accepted by number only (`AI-042`): without either flag, a proposal that has some is a usage error that lists them. |
| `plux ai status`, `usage [--from day] [--to day]` | What you can use in an app, why not the rest, and what is left of your limits; what was used, by person, task and model (`AI-041`). |
| `plux ai provider list\|add\|set\|remove`, `plux ai model add\|set\|test\|use\|remove`, `plux ai policy [off\|local\|any]` | Sets up the providers, their models, the model of each task and what the organisation allows ([setup guide](../guides/ai-setup.md)). `--installation` works on the installation's providers; a credential comes from standard input with `--credential-stdin`. |
| `plux search [--kind kinds] <query>` | Searches apps, plugins, pages, components, templates, translation keys and functions. |
| `plux git export configure\|status\|run` | Pushes an app's source to a Git repository after each publish. |
| `plux git import <dir\|url>` | Reads an app's source from a Git repository. |

## Server, organisation and app

Each is taken from its flag, then an environment variable, then `plux.json` in the project directory:

| Value | Flag | Variable | `plux.json` |
|---|---|---|---|
| Server URL | `--server` | `PLUX_SERVER` | `server` |
| Organisation | `--org` | `PLUX_ORGANIZATION` | `organization` |
| App | `--app` | — | `app` |

When you reach the server by another address than its public base URL (a port-forward, an internal service), set `PLUX_PUBLIC_URL` to the public one: the DPoP proofs of a step-up name it in their `htu` claim, which the server compares with its configured `server.publicBaseURL` (`SEC-022`, `SEC-103`).

## Credentials

Following [ADR-0028](../adr/0028-cli-credential-storage.md):

- `PLUX_TOKEN`, when set, is used and nothing is stored. CI sets it to a scoped personal access token or to a token exchanged from the CI provider's workload identity (`SRV-064`).
- Otherwise `plux login` stores the token in the OS credential store — macOS Keychain, Windows Credential Manager or the Linux Secret Service — under the service `plux`, with the server URL as the account.
- Where no credential store is reachable, typically headless Linux without a keyring daemon, the token goes to `<user config dir>/plux/credentials.json`, readable only by its owner (mode 0600), and `plux login` says so.

No command ever prompts: `login` prints its code and waits for approval elsewhere, so every command can run unattended (`CLI-007`).

## Output and exit codes

Without `--json`, results go to standard output and errors and diagnostics to standard error. Diagnostics are printed one per line as `file#pointer[start:end]: severity PLX-nnnn message`, followed by a count; `build` prints each written bundle's hash (`BND-005`), path and size.

With `--json`, standard output carries one JSON object and nothing else. For `validate` and `build`:

| Field | Content |
|---|---|
| `ok` | `true` when no error was reported |
| `errors`, `warnings` | Counts |
| `bundles` | `build` only: `role` (`app` or `plugin`), `key`, `id`, `development`, `file`, `sourceMap` (release builds), `size`, `hash` (hex), `features` (required features, sorted) |
| `diagnostics` | Every diagnostic in the form of [ADR-0018](../adr/0018-unified-error-model.md): `code`, `reason`, `severity`, `file`, `path`, `range`, `message`, `cause`, `fix`, `docURL` |

The server commands print what they did as one object: `publish` gives `ok`, one entry per publish (`plugin`, `state`, `version`, `diagnostics`) and `release` when one was made; `pull` gives the baseline (`app`, `environment`, `channel`, `releaseSequence`, `bundles`, `keys`); `diff` gives `changes` with `path` and `change`; `doctor` gives `ok` and `checks`.

| Exit code | Meaning |
|---|---|
| 0 | Success; warnings do not fail a command |
| 1 | The command ran and failed: the project has errors, a publish failed, `diff` found differences, a bundle did not match its hash, or the output could not be written |
| 2 | Usage error: an unknown command or flag, a missing argument or setting, or a project path that is not a directory |
| 3 | Not signed in, or the server refused the credential; the message says where the server came from — `--server`, `$PLUX_SERVER` or the `plux.json` that names it |
| 4 | The server could not be reached |
