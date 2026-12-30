# CI, Makefile and Hooks

How the pipeline is built and why. The requirements are spec §29 (`CI-001`–`CI-009`) and §28.

---

## 1. Principles

- **One definition of every check.** CI jobs, git hooks and developers all run the same Makefile targets. A green `make check` locally means a green pipeline.
- **Fast feedback, complete coverage.** On a pull request, each job runs only when the change can affect it (§3.1, [ADR-0043](../adr/0043-affected-only-ci.md)); every job runs on pushes to `main` and in the merge queue except the iOS and Android 26 device flows and the codec rebuild, and every job runs on the daily run and on manual runs, unless a manual run asks for one job (§2). Repository-wide checks always run. No gate is removed: a job that a pull request skips still runs every night, and on `main` unless it is one of those three ([ADR-0043, Revision 2026-10-16](../adr/0043-affected-only-ci.md#revision-2026-10-16-ci-under-the-free-plans-limits)).
- **One required check.** The job **CI OK** depends on every other job and fails if any of them failed or was cancelled, and if any was skipped other than by the selection (or, for the commit and dependency checks, outside a pull request). The `main` ruleset requires only CI OK, so selection never blocks a merge and adding a job never requires a settings change.
- **A failing command fails its step.** Every workflow sets `defaults: run: shell: bash`, which GitHub runs with `-eo pipefail`; without it a gate piped into the job summary (`make go-cover | tee …`) passes whatever `make` returned. A policy test (`tools/internal/policy`, `CI-001`) fails if a workflow lacks the default or overrides it.
- **Least privilege.** Workflows start with `permissions: {}`; each job requests only what it needs. Checkouts never persist credentials. Actions are pinned to full commit SHAs. `actionlint` and `zizmor` check every workflow.
- **Caches save time, never decide a result.** Every cache is restored by every run and saved only by runs that are not pull requests, each by one named job, so a pull request can never write a cache that `main` reads and the repository stays within GitHub's 10 GB, past which it evicts the least recently used: Go's module and build caches, one per OS; Flutter and the pub cache, one each per OS; Gradle's caches and the Android 35 system image; the pinned Go tools and `flatc`, keyed on their pins and the toolchain, not on whole files; the runtime benchmark's package archives. The header of `ci.yml` names the job that saves each. There is no Xcode build cache: a fresh checkout changes every source file's modification time, so it never made an iOS job faster. Go's test-result cache is not used across runs for the same reason ([ADR-0043](../adr/0043-affected-only-ci.md), Revisions).

## 2. Workflows

| Workflow | Trigger | Purpose |
|---|---|---|
| [ci.yml](../../.github/workflows/ci.yml) | Pull requests, pushes to `main`, merge queue, daily, manual | Every quality gate; a manual run with `as-push` selects the jobs a push to `main` runs, and one with `only` (a job of `ci/affected.json`, e.g. `e2e-ios`) and optionally `shard` (one flow of a device job, e.g. `bank`) runs just that beside the repository jobs, to try a fix in minutes; its CI OK fails, so it never stands in for a full run ([ADR-0043, Revision 2026-10-18](../adr/0043-affected-only-ci.md#revision-2026-10-18-a-manual-run-of-one-job)) |
| [fuzz.yml](../../.github/workflows/fuzz.yml) | Nightly, manual (time per target as input) | `make go-fuzz`: every Go fuzz target for 5 minutes; failing inputs are kept as an artifact (`QA-004`, `CMP-052`) |
| [scorecard.yml](../../.github/workflows/scorecard.yml) | Pushes to `main`, weekly, ruleset changes | OpenSSF Scorecard; results in code scanning |
| [load.yml](../../.github/workflows/load.yml) | Nightly, manual (rate as input) | Starts the Compose stack with the load overlay, seeds it and runs `test/load/manifest.js` with k6; results in the job summary (`NFR-020`; the reference numbers are in [p2-backend.md](../benchmarks/p2-backend.md)) |
| [ussd-sandbox.yml](../../.github/workflows/ussd-sandbox.yml) | Nightly, manual; never pull requests | Sends one SMS through the Africa's Talking sandbox with the adapter's code; needs the repository secrets `PLUX_AT_SANDBOX_API_KEY` and `PLUX_AT_SANDBOX_NUMBER`, and without the key ends green with a notice that nothing was run (`USSD-006`) |
| [release.yml](../../.github/workflows/release.yml) | Component tags `<component>/v*` | Verify the signed tag and publish the release (`CI-008`). For `backend/v*` also: `make release-binaries` (reproducible archives of `plux` and `plux-server` for Linux, macOS and Windows on amd64 and arm64, `SHA256SUMS`, a Homebrew formula and a Scoop manifest), a keyless cosign signature of `SHA256SUMS`, SLSA Build Level 3 provenance for the archives, and both images through `image.yml` with their own provenance, plus the render worker image (`deploy/render-worker`, O-9) signed and attested the same way (`DEP-001`, `CLI-001`, `CI-004`). A `studio/v*` tag ships the multi-arch Studio image the same way, built reproducibly (every timestamp is the commit date, `CI-006`); the legal reviews of P11 O-7 stand before either image is published |
| [pages.yml](../../.github/workflows/pages.yml) | Pushes to `main`, release tags, manual | Builds the documentation site (`make docs-site`) and deploys it to GitHub Pages ([ADR-0033](../adr/0033-documentation-site.md), `DX-002`); the deploy job alone has `pages: write` and `id-token: write`, and it restores no cache |
| [image.yml](../../.github/workflows/image.yml) | Called by `release.yml` | Builds one image (a target of `backend/Dockerfile`, `studio/Dockerfile` with the CanvasKit staged from the pinned Flutter SDK, or `deploy/render-worker/Dockerfile`) for linux/amd64 and linux/arm64, pushes it to GHCR, signs it with cosign and attests a CycloneDX SBOM |
| CodeQL | GitHub default setup | Static analysis of Go, Rust, TypeScript, C and C++, and Actions for the Security tab; the same analysis gates merges as the CodeQL job of `ci.yml` (§3) |

## 3. CI jobs

| Job | Runs | Make target | Requirements |
|---|---|---|---|
| Detect changes | always | `tools/cmd/affected` with the rules in `ci/affected.json` (§3.1) | `CI-002` |
| Hygiene | always | `hygiene` | — |
| Secret scan | always | `secrets` (full history) | — |
| Specification and traceability | always | `spec-lint`, `trace` | `QA-070`, `QA-073` |
| Workflow lint | always | `workflows-lint` | — |
| Licensing (REUSE) | always | `reuse-lint` | — |
| Documentation links | always | lychee, offline | — |
| Documentation site | always | `docs-site`: Starlight renders `docs/` in place; a broken internal link fails the build | `DX-002` |
| SBOM | always | CycloneDX via Syft | `CI-001` |
| Commit messages | pull requests | `scripts/check-commit-msg.sh` on title and commits | `CI-009` |
| Dependency review | pull requests | vulnerabilities and licences of new dependencies | `CI-007` |
| CodeQL | always | CodeQL on Go, Rust, TypeScript, C and C++ (the vendored libraries included) and Actions, one job per language; it fails on any finding of high or critical security severity, or at level error, anywhere in the repository, so CI OK is red while CodeQL would be ([ADR-0043, Revision 2026-10-19](../adr/0043-affected-only-ci.md#revision-2026-10-19-codeql-in-ci-ok)) | `CI-001` |
| Go lint | Go code, contracts, generated files | `go-fmt-check go-lint go-tidy-check go-gen-check` (regenerates everything `make gen` writes and fails on any difference), `registry-lock-check` (no permanent ID of the base commit changed or removed) | `CI-001`, `CI-003`, `BND-011` |
| API contract | `proto/` | `proto-check`: `buf lint`, `buf format --diff --exit-code` and `buf breaking` against the last `backend/v*` tag | `CI-001`, `SRV-000`, `SRV-002` |
| Go test (race detector), Go test (coverage) | Go code, and the files Go tests read (schema, workflows, manifests, the specification) | two parallel jobs, `go-test-race` (the race detector) and `go-cover` (coverage floors), against a real PostgreSQL service, with `PLUX_TEST_DATABASE_URL` set so the integration tests run rather than skip; `go-budgets` (compiler timing budgets; `ubuntu-latest` is the reference runner) | `QA-001`, `QA-005`, `CMP-050`, `SCH-042` |
| Go determinism | the compiler and what it imports; on Linux and Windows, and on macOS in the Size (iOS) job | `go-determinism` (the conformance vectors and projects compile to the committed goldens byte for byte) | `CMP-002` |
| Go build | what the binaries import | `go-build go-reproducible` | `CI-006` |
| Go vulnerabilities | Go code and modules; every day | `go-vuln` | `CI-001` |
| Dart and Flutter | Dart packages, the shared vectors | `dart-lock-check dart-fmt-check dart-analyze dart-cover` (three packages at a time, `DART_JOBS`), `widgets-api-check` (the Flutter snapshot matches the pinned SDK) | `CI-001`, `CI-003`, `QA-001`, `WGT-003` |
| Starter app end-to-end | the server's code, the CLI, the generator, the starter, the add-to-app module and the packages they use | `compat`: the starter app's flows under `flutter test` against a server built from source, a project `plux create` generates (`TestGeneratedAppAgainstTheServer`), the add-to-app module's flows (`TestAddToAppAgainstTheServer`), and the compatibility matrix against released runtimes and servers | `QA-006`, `QA-010`, `GEN-002`, `GEN-005`, `GEN-006`, `HST-033` |
| Device end-to-end (Android 26, 35; iOS) | the server's code, the starter, the add-to-app module and the packages they use, and each platform's add-to-app host; Android 26 only on the daily and manual runs and pull requests that change Android-specific files or `pubspec.lock`; iOS on the daily and manual runs and on pull requests only for the starter and the packages it uses, iOS-specific files and the flows' fixture, not for server-only changes (maintainer, 2026-10-01); neither on pushes to `main` (2026-10-16) | `e2e-android`, `e2e-ios`: the same flows on a headless emulator (the runner's SDK tools, KVM) and the newest iOS simulator under XCTest, with the platform key store and HTTP client, then the generated project's launch test and the add-to-app hosts' UI tests (the Kotlin host's UiAutomator tests, the Swift host's XCUITests) on the same device; on Android the driver, the app and the Kotlin host are built while the emulator boots. Each flow runs as its own parallel job (`E2E_SHARD`: `starter`, `generated`, `hosts`, `bank`, `express`, or several joined by `+`; on iOS `express+generated` share a job, within GitHub's five concurrent macOS jobs), restoring Gradle's caches and the API 35 system image, which the Android 35 starter shard saves in a passing run that is not a pull request, scoped by GitHub to its branch; iOS has no build cache (ADR-0043, Revisions) ([test/e2e](../../test/e2e/README.md), [ADR-0035](../adr/0035-device-tests-in-ci.md)) | `QA-006`, `RT-002`, `GEN-002`, `HST-033` |
| Runtime benchmark (three parts) | the benchmark app and the packages it uses, on `ubuntu-24.04` | `bench-runtime-ab`: the runtime benchmark ([test/bench/runtime](../../test/bench/runtime/README.md)) in profile mode on Linux desktop under `xvfb`, this commit's runtime and the base's alternately, ten runs each; fails when a metric is more than 10% slower at 99% confidence. Three parallel jobs measure the parts of a run (start-up with opening the page, the native control with scrolling, the list), each with both runtimes on one runner; a policy test checks that together they measure every part. The base is the pull request's base, the merge queue's, the previous head of `main`, or the merge base with `main` on manual runs; a base that predates the benchmark is not compared with, and the report says so. Results and logs are an artifact | `QA-007` |
| Sync benchmark | the server's code, the benchmark app and the packages it uses | `bench-sync`: the runtime syncs the fifty-plugin benchmark app through the simulated slow network (spec §30.1) against a server built from source; fails when an update of three plugins takes over 3 s at p95 or a phase costs more than 10% over the bytes in `test/bench/runtime/sync-baseline.json`; `bench-fn` then measures the function runner's invocation overhead and fails when a warm call exceeds 1 ms or the first call after deploy exceeds 50 ms at p99 | `QA-007`, `NFR-007`, `NFR-022` |
| Dev-loop benchmark | `backend/internal/devsession`, `backend/internal/compiler/incremental`, the runtime's `devtools_api` | `bench-devloop`: 200 one-page edits of a fifty-page plugin pushed through a dev session to a simulated device over the good Wi-Fi profile; fails when server and transport take over 350 ms at p95. `bench-devapply`: the runtime applies a one-page dev bundle; fails over 150 ms at p95 ([devloop.md](../benchmarks/devloop.md)) | `NFR-030`, `DEV-010` |
| Dev session | `backend/internal/devsession`, the `plux dev` commands | `devloop-session`: the scripted debugging session of `test/devloop` — `plux dev` against an in-process server and a simulated device, then `plux dev logs` and a trace export and show | `DEV-041`, `DEV-021`, `DEV-020`, `FN-036` |
| Quick start | the generator's templates, `plux create`, `docs/guides/quick-start.md` | `quickstart-dry-run`: times the scripted steps of the quick start (create, `pub get`, analyze, validate, build); fails over five minutes | `HST-034`, `DX-001` |
| Size (Android), Release inspect (Android), Size (iOS) | the runtime's shipped code and dependencies; on `ubuntu-latest` and `macos-latest` | `size-android`, `size-ios`: the blank app of [test/size](../../test/size/README.md) built for release with and without `plux_flutter` — the APK and the App Bundle download for arm64-v8a, armeabi-v7a and x86_64, and the iOS IPA for arm64; fails when the runtime adds more than 10 MiB to an APK, 5 MiB to an App Bundle download or 5 MiB to the IPA, or more than 20% over `test/size/baseline.json` ([ADR-0036](../adr/0036-size-budgets-per-build.md)); `release-inspect`, which builds the starter app and Plux Bank for release and fails when a build holds `plux_devtools` code, dev-only Plux diagnostics, source maps or debug artifacts ([test/release](../../test/release/README.md)), runs in its own job on Android, in parallel with the size check, and after it in Size (iOS), which also runs Go determinism on macOS | `RT-061`, `NFR-009`, `QA-007`, `SEC-074`, `DEV-050` |
| Studio | `studio/` | `studio-check` (frozen install, Biome, types, coverage) | `CI-001`, `QA-001` |
| Compose stack | the server's code, `deploy/`, the image | `compose-up` (builds the server image and starts the whole stack), waits for `/readyz`, then `compose-test`: the Go integration and end-to-end tests against the stack's PostgreSQL, SeaweedFS and Valkey; then `image-check` on amd64 (as the arm64 job) | `DEP-002`, `QA-005` |
| OWASP ZAP baseline (API) | the same as the Compose stack, and `test/zap/` | `compose-up`, then `zap-api`: the official ZAP image (pinned by digest) runs `zap-baseline.py` against the stack's API; any alert fails the scan unless `test/zap/api-rules.tsv` ignores it, with the reason; the report is an artifact. Studio's scan is `zap-studio` | `QA-008` |
| Server image (arm64) | the binaries' code and the image; on `ubuntu-24.04-arm` | `image-check`: builds the server image natively, so the arm64 half of the release image (Skia path operations and `plux-svgc`, built per platform) is built and tested before a release; the image's own `plux-svgc` must reproduce `packages/plux_svgc/test/icon.pathops.vec`, the golden made on amd64, byte for byte, and the image must carry its third-party notices under `/usr/share/doc` | `CMP-031`, `CMP-002` |
| Image codecs reproduce | `backend/internal/compiler/media/codecs/**`; daily and manual runs, not pushes | `wasm-codecs-check`: rebuilds `webp.wasm` and `avif.wasm` from their pinned sources with the pinned Ubuntu 24.04 toolchain and compares them with `codecs.lock`, so a committed binary cannot differ from its source; it takes minutes, so it does not run on every push | `CMP-030` |
| Rust SDK and function builds | `sdk/**`, `backend/internal/builder/**`, the Rust end-to-end tests, the committed function modules and their sources, `mk/functions.mk` | `rust-check` (`cargo fmt`, `clippy -D warnings`, `cargo test`), `rust-e2e`: the loan and fee examples built by the sandboxed builder role with the pinned Rust 1.97.0 and Binaryen 132, twice, byte for byte, then signed and deployed (P7 plan §2.6 M4), and `wasm-check`: every committed function module (`.wasm`) rebuilt and compared byte for byte with the commit, so each comes from its source (Scorecard's Binary-Artifacts alerts are dismissed on it) | `FN-001`, `FN-004`, `FN-016`, `FN-019` |
| Vendored WAMR matches upstream | `packages/plux_functions/native/wamr/**`, `mk/functions.mk` | `wamr-check`: re-creates the vendored subset from the upstream `WAMR-2.4.3` archive and fails on any difference, so the exempted loader (M2) cannot drift from its source | `FN-050` |
| CI OK | always | — | `CI-009` |

The traceability report and coverage tables are written to each job's summary; the report and the SBOM are uploaded as artifacts.

### 3.1 Which jobs a pull request runs

`tools/cmd/affected` (standard library only) reads the changed files of the pull request's merge commit and the rules in [`ci/affected.json`](../../ci/affected.json), and writes one decision per job ([ADR-0043](../adr/0043-affected-only-ci.md)). Each job's roots are:

- **path globs**, such as `schema/**` for the jobs whose tests read the shared vectors;
- **Go packages**, whose in-repository imports are followed, with or without their tests' imports (`go` and `goTest`): a change to a library runs exactly the jobs that build it;
- **Dart packages**, whose pub workspace dependencies are followed (`dart`), without the dependencies' tests, examples and Markdown.

Three rules keep the selection on the safe side:

- **`ci.yml` per job.** A change inside one job's block runs that job; a change outside the job blocks (triggers, `env`, `defaults`) runs everything.
- **The Makefile per area.** The root `Makefile` holds the pins and shared variables and includes one fragment per area from `mk/` (`go`, `codecs`, `dart`, `bench`, `studio`, `stack`, `device`, `repo`); a change to a fragment runs its area's jobs, a change to the root `Makefile` runs everything.
- **When in doubt, run.** A changed file that no rule names and that is not in the `noJob` list (documentation, local scripts) runs every job, and the job summary says which file. A change to the rules or the tool itself runs every job.

The job summary of **Detect changes** lists every selected job with the files that selected it. The tool's tests check the rules against `ci.yml` (every job has a rule, every selectable job reads the selection, CI OK waits for every job), check that every tracked file is named by a rule, and replay real past changes with the exact jobs each one must run.

**Studio jobs (approved in P11, O-11).** Each is selected by path through `ci/affected.json` like the others: `studio-conformance` (`make studio-conformance`, with `flutter precache --web`; `STU-005`), `studio-e2e` (`make compose-up`, then `make studio-e2e`; Playwright and axe), `studio-bench` (`make studio-bench-canvas`, in both canvas presentations, `make studio-bench-overlay` and `make studio-bench-lcp`, software rendering; a missed budget of the specification fails, `QA-007`; the initial JavaScript size, `STU-122`, is held by `make studio-size` in the `studio` job), `zap-studio` (`make compose-up`, then `make zap-studio`; ignores only `test/zap/studio-rules.tsv`, `QA-008`) and `studio-image-repro` (`make studio-image-repro`: two builds of `studio/Dockerfile` must give one digest, `CI-006`). The `studio` job also runs `flutter precache --web`, because the text-layout tests need CanvasKit. The Studio image has no Flutter SDK inside: every job that builds it (`studio-image-repro`, `studio-e2e`, `zap-studio`, the stack jobs through `make compose-up`, `load.yml`) installs Bun and the pinned Flutter SDK, runs `flutter precache --web` and stages the CanvasKit with `make studio-image-inputs`, and the build checks each file against its pinned SHA-256. `make studio-build-repro` is the same check without Docker for a developer machine: two `vite build` runs give identical bytes in every file of `dist/`.

Locally, `make check-changed` runs the same selection against the merge base with `origin/main`, including uncommitted and untracked files, and runs the `make` targets of the selected jobs that run locally; it lists the ones only CI's runners run.

## 4. Generated code

`make gen` is the only way generated code changes (`CI-003`): `buf` writes the Go messages, the ConnectRPC handlers and clients and the OpenAPI 3.1 description from `proto/plux/v1/` (`make proto`), `flatc` writes the Go and Dart accessors of the bundle sections from `schema/fbs/` and their binary schemas, `tools/cmd/schemagen` writes the Go, Dart and TypeScript code and reference documents derived from `schema/` (including the bundle verifier's layout tables, from those binary schemas), and `go generate` writes the rest (for example the error catalogue). Every generated file carries the marker `Code generated … DO NOT EDIT.` (flatc's Dart output: `automatically generated by the FlatBuffers compiler, do not modify`). `make gen` needs the pinned `flatc`; `make install-flatc` builds it from source at the commit of its release tag into `~/.cache/plux/` (it needs git, CMake and a C++ compiler: `sudo apt-get install -y git cmake g++` on Debian, Ubuntu and WSL, `brew install cmake` on macOS), and the Go lint job caches that build. The Go lint job regenerates everything and fails on any difference. Generated files are excluded from formatting checks (`dart format`, Biome) and coverage floors, and are checked instead by regeneration, compilation and the tests that use them.

One input of `make gen` needs Flutter and is therefore refreshed separately: `schema/widgets/flutter-api.json`, the snapshot of the pinned Flutter SDK that the widget coverage table is computed from. `make widgets-api` rewrites it (it refuses to run on any other Flutter version) and the Dart job's `widgets-api-check` fails when it is stale, so a Flutter upgrade runs `make widgets-api gen` in the same pull request (`WGT-003`, [ADR-0010](../adr/0010-layered-widget-model.md)).

## 5. Tool versions

| Tool | Where it is pinned |
|---|---|
| Go | `toolchain` line in `backend/go.mod` and `tools/go.mod`; `go.work` |
| Flutter, Bun, golangci-lint, govulncheck, gitleaks, actionlint, pre-commit, zizmor, reuse | Makefile header; `env:` of `ci.yml` (Flutter, Bun, pre-commit, zizmor, reuse), `pages.yml` (Bun), `release.yml` (Flutter; with the SHA-256 of its linux archive for the render worker image, from Flutter's `releases_linux.json`) and `image.yml` and `load.yml` (Flutter, Bun) |
| buf, protoc-gen-go, protoc-gen-connect-go, protoc-gen-connect-openapi | Makefile header; installed by `make install-buf` and built with the project toolchain ([ADR-0005](../adr/0005-connectrpc-and-protobuf.md)) |
| flatc | Makefile header (`FLATC_VERSION` and the tag's commit `FLATC_COMMIT`, checked before building); must match the Go `github.com/google/flatbuffers` and Dart `flat_buffers` versions ([ADR-0002](../adr/0002-flatbuffers-sectioned-bundles.md)) |
| git-cliff | `release.yml` |
| SLSA generators | Tag `v2.1.0` in `release.yml`: the generators verify their own ref and refuse a commit SHA, so this is the one exception to SHA pinning |
| Container images | Tag and digest in `backend/Dockerfile` and `deploy/compose/compose.yaml` |
| GitHub Actions | Full commit SHA with the tag in a comment; updated by Dependabot |

Versions in the Makefile and in workflows are changed **together, in one pull request**. Go-based tools are built with the project toolchain (`make install-*`), because a tool built with an older Go cannot analyse code that needs a newer one.

## 6. Adding a component

1. Add its gates as Makefile targets, in the fragment of its area under `mk/` (or a new fragment listed in `MK_FRAGMENTS`), and include them in `check`.
2. Add a job in `ci.yml` whose `if` reads `fromJSON(needs.changes.outputs.jobs)['<job>']`, a rule for it in `ci/affected.json`, and the job to the `needs` of CI OK; the tests of `tools/internal/affected` fail until all three agree.
3. Add its manifest directory to `.github/dependabot.yml` — the policy test fails otherwise (`CI-007`).
4. Declare its licence in `REUSE.toml`.
5. Add its coverage floors to `coverage.json` if they differ from the defaults.

## 7. Repository settings

These live in GitHub settings, not in the repository, and are recorded here so they can be audited:

- Ruleset on `main`: pull request required; required status check **CI OK**; linear history; block force pushes and deletions; Code Owners review; squash merge only (`CI-009`).
- Dependabot alerts and security updates, secret scanning with push protection, private vulnerability reporting, CodeQL default setup.
- Actions: read-only default token; Actions cannot approve pull requests; approval required for first-time contributors' workflows.
