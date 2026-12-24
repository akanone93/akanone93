# Compose stack

A complete single-node Plux installation (`DEP-002`): `plux-server` running the `api` and
`worker` roles, with PostgreSQL, SeaweedFS (the S3 store), Valkey, the OpenTelemetry
Collector, Prometheus and Grafana beside it. The roles that run tenant code are separate
containers that hold no database, storage or signing credential (`FN-013`, `FN-016`):
`plux-fnrunner` and `plux-egress` always, `plux-builder` under the `functions` profile (see
[Function roles](#function-roles)), and `plux-render-worker` under the `visual-diff` profile (see
[Render worker](#render-worker)). The `ai` role is a container of its own under the `ai` profile (see
[AI role](#ai-role)). Every image is pinned by digest. Studio joins the stack
in P11.

## Use

| Command | What it does |
|---|---|
| `make compose-up` | Generates credentials on first run, builds the server image and starts the stack; `COMPOSE_PROFILES=functions make compose-up` also builds and starts the function builder, `COMPOSE_PROFILES=visual-diff make compose-up` the render worker of visual diffs, which `make dev` always starts |
| `make dev` | The same with hot reload of the server (`compose watch`); on first run seeds an administrator and the loan calculator promoted to `staging` |
| `make compose-seed` | Starts the stack and seeds it once, without watching |
| `make compose-test` | Runs the Go integration and end-to-end tests against the stack's PostgreSQL, SeaweedFS and Valkey (`QA-005`) |
| `make compose-down` | Stops the stack; volumes are kept (`docker compose … down -v` deletes them) |

Addresses, all bound to `127.0.0.1`: server <https://localhost:8080> (TLS 1.3, see [Development TLS](#development-tls)), Studio <http://localhost:8081> (the BFF, which proxies the server; `DEP-002`), Grafana
<http://localhost:3000>, Prometheus <http://localhost:9090>. The optional profiles
`keycloak` (an OpenID Connect provider on port 8180), `ai` (AI generation), `ollama` (a local
model for it), `functions` (the function builder) and `visual-diff` (the render worker) start
with `docker compose --profile <name> …`.

The `default` network has a fixed subnet, `10.218.81.0/24`, and Studio's BFF the fixed
address `10.218.81.81`, outside the range the other containers are given: the server trusts
that address alone (`server.trustedProxies`) for the `X-Forwarded-For` the BFF sets to the
browser's address, so Studio's users are limited and audited by their own addresses (build log
row 194). A stack created before this needs `make compose-down` once for Docker to make the
network again.

## Secrets

`init-secrets.sh` writes random credentials into `.secrets/` (mode 0600, ignored by Git)
the first time it runs and never overwrites them. The seed step adds `.secrets/dev.env`
with the administrator's password, a CLI token and the IDs of the seeded organisation and
app — use them with `PLUX_TOKEN=… plux …`. Delete `.secrets/` together with the volumes to
start again from nothing.

PostgreSQL's own `postgres` user is the administrator. `postgres-init.sh` creates the role
`plux-server` connects as when the volume is first created: it owns the schema but is
neither a superuser nor `BYPASSRLS`, so row-level security binds it, and the server refuses
to start as a role that it would not bind (`SRV-022`). A stack created before this change
connects as a superuser and no longer starts: delete `.secrets/` and the volumes
(`docker compose -f deploy/compose/compose.yaml down -v`) and run `make compose-up` again.

## Function roles

Server functions (`FN-020`) run on three more roles of the same binary, each in its own
container so that a compromise of tenant code or of a compiler reaches nothing worth
stealing (`ADR-0063`, `ADR-0064`). None has a database URL, an object-store key, a keys
volume or the Vault token; each mounts only its own configuration and its own certificate.

| Service | Role | Listens on | Image | Reaches |
|---|---|---|---|---|
| `plux-fnrunner` | `fnrunner`: runs function modules on wazero (`FN-009` to `FN-013`) | `:8445`, mutual TLS | `plux-server:local` | `plux-server:8443` (modules and key-value store), `plux-egress:8444` |
| `plux-egress` | `egress`: CONNECT-only proxy with the per-function domain allowlist and the SSRF rules (`FN-017`) | `:8444`, mutual TLS | `plux-server:local` | the internet, ports 443 and 80 |
| `plux-builder` | `builder`: compiles uploaded Rust sources (`FN-016`); profile `functions` | `:8446`, mutual TLS | `plux-builder:local` | nothing |

`plux-server` calls the runner at `functions.runnerURL` and the builder at `builder.address`
(`plux-server.yaml`) and serves `FunctionHostService` to the runner on `server.internalListen`
(`:8443`). Without the `functions` profile the builder is absent: everything else works and
builds fail as unavailable.

Networks: `functions` is an `internal` Docker network, which has no route out of the host.
`plux-fnrunner` and `plux-builder` are on it alone; `plux-server` is on it and on `default`;
only `plux-egress` is also on `outbound`, a normal network. The function runner therefore
reaches the internet through the egress proxy and nothing else, and cannot reach PostgreSQL,
SeaweedFS or Valkey. Each role's configuration is a file beside this one
(`plux-egress.yaml`, `plux-builder.yaml`, `plux-fnrunner.yaml`); the runner's is completed in
`.secrets/` with its trusted key (below). The roles log JSON to standard output; they export
no telemetry in this stack.

### Internal TLS

The roles talk over mutual TLS 1.3 (`SEC-043`): every listener demands a client certificate
and every client trusts only the internal CA. `init-secrets.sh` creates, idempotently and
like the development TLS certificate (renewed within 30 days of expiry, keys kept):

| File | What |
|---|---|
| `.secrets/ca/internal-ca.crt`, `internal-ca.key` | The internal CA, ECDSA P-256, valid 1 year. It is not the development CA above, which people install in their operating system: trusting that one must never vouch for a role. Its name constraints allow only `plux-server`, `plux-fnrunner`, `plux-egress`, `plux-builder`, `plux-render-worker` and `plux-ai`; a CA made before the ai role existed is replaced on the next run (the roles' keys are kept, their certificates are issued again), so restart the roles afterwards. The key is mounted nowhere. |
| `.secrets/internal/<service>/tls.crt`, `tls.key`, `ca.crt` | One identity per service, valid 90 days, with the service name as its only name and both `serverAuth` and `clientAuth` (every role is a server and a client). A service mounts its own directory at `/etc/plux/internal`, so it cannot read another's key. |

After a renewal restart the service (`docker compose -f deploy/compose/compose.yaml restart
plux-fnrunner`). When the CA expires, delete `.secrets/ca/internal-ca.*` and
`.secrets/internal` and run `make compose-up`; nothing needs trusting on the host.

### The function-artifact key

Only artifacts that the builder produced and the worker signed with the function-artifact
key are deployable, and `fnrunner` checks the signature against public keys from its own
configuration, never from the api role (`FN-009`). The file signing backend would create
that key inside the `plux-keys` volume on first use, so its public half could not be in
`fnrunner`'s configuration beforehand. `init-secrets.sh` therefore makes the key itself:

- `.secrets/function-artifact.ed25519` is the private key in the backend's file format (the
  32-byte seed followed by the public key). `plux-server` mounts it read-only as
  `/var/lib/plux/keys/function-artifact.ed25519`, where the backend finds it.
- `.secrets/plux-fnrunner.yaml` is `plux-fnrunner.yaml` plus `fnrunner.artifactKeys` with
  the public key and its identifier (the first 16 bytes of its SHA-256, hexadecimal), and is
  rewritten by every run of the script.

The file backend never signs for an environment marked production (`SEC-056`); a production
installation signs through Vault Transit or an HSM and lists that key's public half in
`fnrunner.artifactKeys`.

### Function builder

`plux-builder` runs every build in new user, network, mount and PID namespaces
(`builder.sandbox: namespaces`, `backend/internal/builder/sandbox_linux.go`). Each build's
first process is the sandbox helper (the builder's own executable), which gives the build a
private view of the filesystem — the system directories and the toolchain read-only, the
build's own scratch directory writable, a `/proc` of its own PID namespace, nothing else —
restricts it to the same with Landlock, drops every capability and starts the tool
([ADR-0106](../../docs/adr/0106-builds-isolated-by-a-private-view-and-landlock.md)). Where the
kernel or the container refuses any of this, the builder refuses to build, and the unsandboxed
`none` setting is not used here. It starts with the hardened defaults of the other services
(`read_only`, `cap_drop: [ALL]`, `no-new-privileges`, user `65532`, no credential, the
`functions` network only) and has exactly these additions:

| Addition | Why it is needed |
|---|---|
| `seccomp=./seccomp-builder.json` | The sandbox starts each build with `clone(2)` and `CLONE_NEWUSER`, `CLONE_NEWNET`, `CLONE_NEWNS` and `CLONE_NEWPID`, and its helper builds the view with `mount(2)`, `umount2(2)` and `pivot_root(2)` inside those namespaces. Docker's default profile allows `clone` only without a namespace flag, and the three others not at all, unless the container has `CAP_SYS_ADMIN`, so the calls fail with `EPERM` and the builder refuses to build. The profile is Docker's default (`moby/profiles`, `seccomp/default.json`, SHA-256 `6416b47770785a41ac59073cdc77d9fe98517df2799dc83ef207e622de3053f6`) plus four rules: `clone` when `CLONE_NEWIPC`, `CLONE_NEWUTS` and `CLONE_NEWCGROUP` are clear, so those three stay denied; `mount` with only the flags the helper uses (`MS_RDONLY`, `MS_NOSUID`, `MS_NODEV`, `MS_NOEXEC`, `MS_REMOUNT`, `MS_NOATIME`, `MS_NODIRATIME`, `MS_BIND`, `MS_REC`, `MS_PRIVATE`, `MS_RELATIME`); `umount2` with `MNT_DETACH` only; and `pivot_root`. No capability is added: creating a user namespace needs none, the root-like capabilities a process holds inside it apply to that namespace only, and outside its own namespaces a mount still fails. The build tools cannot use the mount calls: Landlock refuses every mount of a restricted process and its children before any filesystem code runs, and `unshare` and `setns` stay denied. |
| `systempaths=unconfined` | The helper mounts a `/proc` of the build's own PID namespace, so a build sees only its own processes. The kernel allows that inside a user namespace only where the container's `/proc` is not partly hidden, and Docker hides parts of it by default (`/proc/kcore`, `/proc/keys`, `/proc/timer_list` and others), so the mount fails and the builder refuses to build. With this setting the builder container's `/proc` and `/sys` are not masked; the build's view hides the same `/proc` files again (`maskedProc` in `sandbox_view_linux.go`), has no `/sys`, and gives the tools nothing to write in `/proc`. The builder itself runs as user `65532` with no capability, so the masked files Docker protects with root-only permissions stay closed to it. |
| `tmpfs` `/var/lib/plux/build` and `/var/cache/plux/build` with `exec` | Each build unpacks into a scratch directory under `builder.workDir`, and cargo runs build scripts and procedural macros (compiled for the build host) from there; `builder.cacheDir` keeps one cache of compiled crates.io dependencies per organisation, which only that organisation's builds can see ([ADR-0107](../../docs/adr/0107-per-organisation-build-caches.md)). Docker mounts a `tmpfs` `noexec` by default. Both mounts are memory-backed, `nosuid`, `nodev`, mode `0700`, owned by the builder's user, limited to 2 GiB and 3 GiB (the caches keep to `builder.cacheBytes`, 2.5 GiB), and gone with the container. |

Not granted: `privileged`, `cap_add`, `seccomp=unconfined`, `apparmor=unconfined`, the host's
PID, network or IPC namespace, the Docker socket, any volume with data, and any network but
`functions`, which has no route out. The sandbox gives builds no network inside the
container either (and, where the kernel has Landlock network rules, no TCP at all), and cargo
runs offline on vendored crates.

**AppArmor.** On a host with AppArmor (Ubuntu, for example) Docker applies its default
AppArmor profile, which denies every mount, so the helper cannot build the view and the
builder refuses to build. Load the builder's profile, `apparmor-plux-builder` — Docker's
default with `mount` and `pivot_root` allowed and nothing else changed — and name it:

```bash
sudo apparmor_parser -r -W deploy/compose/apparmor-plux-builder
```

then add `"apparmor=plux-builder"` to the `security_opt` of `plux-builder` (compose.yaml says
where). With AppArmor 4 and `kernel.apparmor_restrict_unprivileged_userns=1` (Ubuntu 24.04),
the profile also needs a `userns,` rule, or the sysctl relaxed as described below.

The host kernel must allow unprivileged user namespaces for the container's user
(`user.max_user_namespaces` above 0; on Debian `kernel.unprivileged_userns_clone=1`). Some
distributions restrict them further, for example Ubuntu 24.04 with
`kernel.apparmor_restrict_unprivileged_userns=1`; then the builder logs that its sandbox is
unavailable and refuses every build. Allow it for the container's AppArmor profile or relax
the sysctl on a development machine; do not switch the sandbox off. The kernel must also
offer Landlock (Linux 5.13 or later, with `landlock` among its active security modules:
`cat /sys/kernel/security/lsm`); without it the builder refuses every build.

The image (`backend/Dockerfile`, target `builder`) pins Rust 1.97.0 with `wasm32-wasip1`,
Bun 1.3.11 running the npm package `binaryen@132.0.0`, and the SDK crate `sdk/fn/plux-fn`
at `/opt/plux/sdk/plux-fn`, the same pins as `plux fn build` and `sdk/fn/rust-toolchain.toml`.

## USSD role

`plux-ussd` runs under the `ussd` profile: `docker compose --profile ussd up -d`. It listens on
<https://localhost:8447> under the development certificate, apart from the API's port, and
connects to PostgreSQL as `plux_ussd`. A `postgres` volume made before this role existed needs
the role created by hand. [docs/operations/ussd.md](../../docs/operations/ussd.md) says how, and
what the role does not do yet.

## Render worker

`plux-render-worker` renders the visual diffs of release requests (`STU-100`, `O-9`,
[ADR-0097](../../docs/adr/0097-release-requests-and-visual-diffs.md)): the worker role of
`plux-server` sends it the projects before and after a request over mutual TLS
(`renderWorker.address` in `plux-server.yaml`), and it compiles them against the function
catalogue of the request's environment, draws their pages on the standard devices with the
golden harness and returns the screens that changed. `make dev` starts it; without the
`visual-diff` profile it is absent: everything else works, and a requested diff fails after its
attempts, so a release request cannot pass its visual-diffs step.

| | |
|---|---|
| Image | `plux-render-worker:local`, built from `deploy/render-worker/Dockerfile` with the Flutter SDK of the Makefile's `FLUTTER_VERSION`, checked against its SHA-256 (the build arguments in `compose.yaml` change together with `release.yml`). Large; `COMPOSE_PROFILES=visual-diff make compose-up` builds it. |
| Listens on | `:8443`, mutual TLS, identity `plux-render-worker` (`.secrets/internal/plux-render-worker`) |
| Network | `render`, an `internal` network shared with `plux-server` alone: no route out of the host, and no other service can reach it |
| Credentials | none: no database URL, object-store key, keys volume or Vault token (`L-4`); the projects arrive in the request and the images leave in the response |
| Hardening | `cap_drop: [ALL]`, `no-new-privileges`, user `65532`, the default seccomp profile. **Not `read_only`:** the Flutter tool writes its lock and stamp files below its SDK, which the image owns for that user. `/var/lib/plux/render` (renders) is a 4 GiB `tmpfs`, executable because the test runner runs from it. |

The image has not been built or run by CI yet (it needs Docker): the first run of the
`visual-diff` profile is its check.

## AI role

`plux-ai` asks models on behalf of people who are authoring (`AI-001`,
[ADR-0134](../../docs/adr/0134-the-ai-role-and-the-way-to-providers.md)). It runs under the `ai`
profile; `COMPOSE_PROFILES=ai,ollama make compose-up` starts it with a local model server. AI stays
off for every organisation until an administrator adds a provider and chooses a policy: the
[setup guide](../../docs/guides/ai-setup.md) has the steps. Without the profile, requests wait.

| | |
|---|---|
| Listens on | nothing; it takes its work from the database |
| Networks | `default` (PostgreSQL, Valkey) and `functions` (`plux-egress:8444`). It calls a model through `plux-egress` only, which knows it by its certificate, `plux-ai` |
| Credentials | the database URL (`.secrets/plux-ai.env`) and, read-only, the keys volume, to open the credentials of providers. The file backend keeps every key in that one directory; the role has no code that signs, and with Vault its token would allow only `decrypt` |
| Ollama | on the `outbound` network beside `plux-egress`, so that nothing else in the stack reaches its API, which has no sign-in. Download a model with `docker compose -f deploy/compose/compose.yaml exec ollama ollama pull <model>` |

A `.secrets/` made before this role existed gets a new internal CA and new certificates from the
next `make compose-up`; restart the other services once to load them.

## Development TLS

The API terminates TLS itself, as a production installation with `server.tls` does
(`SEC-040`): TLS 1.3 only, with `Strict-Transport-Security`, on <https://localhost:8080>
(still bound to `127.0.0.1`). `init-secrets.sh` needs `openssl` and, on every run, makes
sure these exist:

| File | What |
|---|---|
| `.secrets/ca/ca.crt`, `ca.key` | A development CA, valid 1 year. Its name constraints allow only `localhost`, `plux-server`, `127.0.0.1`, `::1` and `10.0.2.2`, so trusting it cannot vouch for any other site. The key never leaves `.secrets/ca`. |
| `.secrets/tls/server.crt`, `server.key` | The server certificate for those names, ECDSA P-256, valid 90 days. Mounted read-only into `plux-server`. The key is kept when the certificate is renewed. |
| `.secrets/tls/server-names.crt` | A second certificate for the same key naming only `localhost` and `plux-server`, served to a client that sends a server name (`server.tls.nameCertFile`). Bun, which runs Studio's BFF, refuses a CA's IP name constraints in a chain whose certificate names IP addresses; a phone or emulator that reaches the server by its address still gets `server.crt` (build log row 179). |
| `.secrets/tls/ca.crt` | A copy of the CA certificate for clients and Prometheus (which scrapes `/metrics` over HTTPS with it). |

A certificate within 30 days of expiry is re-issued by the next `make compose-up`; restart
the server (`docker compose -f deploy/compose/compose.yaml restart plux-server`) to load
it. When the CA itself expires, delete `.secrets/ca` and run `make compose-up`, then trust
the new CA. The script refuses to run when `plux-server.yaml` sets `production: true`: the
self-signed certificate is for development only, and production configures its own.

The stack's HSTS policy lasts 10 minutes and has no `includeSubDomains`. Browsers apply HSTS
to a host on every port, so the production default (two years) would make them force HTTPS
on <http://localhost:3000> (Grafana) and <http://localhost:9090> too.

### Trusting the CA

Command-line checks need only the file: `curl --cacert deploy/compose/.secrets/tls/ca.crt
-v https://localhost:8080/readyz`. `make` runs the `plux` CLI with `SSL_CERT_FILE`, which Go
honours on Linux; on macOS and Windows trust the CA as below first. Browsers and apps need it
in the operating system's store:

- **macOS:** `sudo security add-trusted-cert -d -r trustRoot -k /Library/Keychains/System.keychain deploy/compose/.secrets/tls/ca.crt`
- **Windows:** `certutil -user -addstore Root deploy\compose\.secrets\tls\ca.crt` (the current user's store,
  which Chrome and Edge read; `certutil -user -delstore Root "Plux development CA"` removes it). WSL is Linux
  and uses `SSL_CERT_FILE` as above.
- **Debian, Ubuntu:** `sudo cp deploy/compose/.secrets/tls/ca.crt /usr/local/share/ca-certificates/plux-dev-ca.crt && sudo update-ca-certificates`
- **Fedora, RHEL:** copy it to `/etc/pki/ca-trust/source/anchors/` and run `sudo update-ca-trust`
- **iOS simulator:** `xcrun simctl keychain booted add-root-cert deploy/compose/.secrets/tls/ca.crt`
- **Android emulator:** `adb push deploy/compose/.secrets/tls/ca.crt /sdcard/` and install it under Settings,
  Security, Encryption and credentials, Install a certificate, CA certificate. The starter app's debug
  build trusts user-installed CAs (its `network_security_config.xml`); release and profile builds do not.
  `make dev-app` runs `adb reverse`, so `https://localhost:8080` works; `10.0.2.2` is in the certificate too.

Remove the CA again with the platform's reverse of the command above when you delete `.secrets/`.

### The runtime's pins

Debug builds with an `https` endpoint may leave `pins` empty (`SEC-041`), which is what the dev
app does: the platform's trust in the CA above is the check. To exercise pinning, pin the
server key, which survives certificate renewals:

```sh
openssl x509 -in deploy/compose/.secrets/tls/server.crt -pubkey -noout |
  openssl pkey -pubin -outform DER | openssl dgst -sha256 -binary | openssl base64
```

The runtime wants at least two distinct pins; make the second from a spare key with
`openssl ecparam -name prime256v1 -genkey -noout | openssl pkey -pubout -outform DER | openssl dgst -sha256 -binary | openssl base64`.

## Files

| File | Purpose |
|---|---|
| `compose.yaml` | The stack |
| `plux-server.yaml` | The server's configuration inside the stack, including `server.tls`, the internal listener and the routes to the function roles |
| `plux-ai.yaml` | The configuration of the ai role |
| `plux-fnrunner.yaml`, `plux-egress.yaml`, `plux-builder.yaml` | The configuration of the function roles; the first is completed in `.secrets/`. The render worker takes its settings as flags (`deploy/render-worker/Dockerfile`) and has no file |
| `seccomp-builder.json` | The builder's seccomp profile: Docker's default plus the rules of the build sandbox (`clone` with namespaces, and the mounts of each build's view) |
| `apparmor-plux-builder` | The builder's AppArmor profile, for hosts with AppArmor: Docker's default with the mounts of each build's view allowed |
| `init-secrets.sh` | Generates the credentials, the development CA and certificate, the internal CA and identities, and the function-artifact key |
| `compose.dev.yaml` | Overlay for `make dev`: rebuilds and restarts the server on source changes |
| `compose.test.yaml` | Overlay for `make compose-test`: publishes the stores on high local ports |
| `compose.load.yaml`, `plux-server.load.yaml` | Overlay for the load test (`NFR-020`): trusts Docker's private ranges as proxies so the generator can name each device's address. **Never use it outside a load test.** |
| `otel-collector.yaml`, `prometheus.yml`, `grafana/` | Telemetry pipeline |

## Production

The stack signs with the file backend, which refuses to sign for an environment marked
production (`SEC-056`). A production installation configures Vault Transit in
`plux-server.yaml`, a managed PostgreSQL and S3 store, and its own certificate in `server.tls` (or a TLS 1.3 proxy with `server.behindTLSProxy`);
see the [server runbook](../../docs/runbooks/server.md).
