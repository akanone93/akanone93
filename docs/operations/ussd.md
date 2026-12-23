# Running USSD

This page is for the people who run a Plux installation. It says how to switch the `ussd` role on,
enrol it, and keep its data inside one country. Operator contracts are in the
[operator onboarding guide](../guides/ussd-operator-onboarding.md).

## What this build does not do yet

Read this first. The role, its configuration, its database user and its deployment exist. These
parts do not yet work together:

- The role loads no gateway connection and runs no session. A connection you configure is stored,
  but no operator traffic is answered.
- The role does not write its enrolment request to its log.
- The `api` role does not yet serve the role's release calls on its internal listener, nor the
  `gateway` calls.
- A process with only the `ussd` role cannot be given a function runner.

Do not put operator traffic on the role until these are gone from this list.

## Switching it on

The role is one value of `server.roles` of `plux-server`. It is off unless you ask for it.

### Docker Compose (local runs)

```sh
make compose-up
cd deploy/compose && docker compose --profile ussd up -d
```

The role listens on <https://localhost:8447>. Its settings are in
[`plux-ussd.yaml`](../../deploy/compose/plux-ussd.yaml). Local runs may configure a connection to
the simulator (`ussd.allowSimulator`). Whoever reaches such a connection can pose as any caller.
A production installation refuses the setting.

A PostgreSQL volume made before this role existed has no `plux_ussd` user. Create it, using the
password in `.secrets/postgres.env` (`PLUX_USSD_PASSWORD`), then grant its rights:

```sql
CREATE ROLE plux_ussd LOGIN PASSWORD '<password>';  -- as the administrator
SELECT plux_ussd_grants();                          -- as the owner of the tables
```

### Helm

Set at least:

```yaml
ussd:
  enabled: true
  tls:
    existingSecret: plux-ussd-tls    # tls.crt and tls.key for the listener
  ingress:
    enabled: true
    className: nginx
    hosts:
      - host: ussd.example.com
```

The chart makes a deployment, service account, service, disruption budget and network policy of
their own. The ingress routes only `/ussd/v1/gateways`. It is apart from the API's ingress. The
listener speaks TLS, so set your ingress class to use HTTPS to the backend, or to pass TLS through.

**The operator's source address.** A connection may list the networks its operator calls from. The
role compares the address of the TCP peer. Behind an HTTP proxy that is the proxy's address. To
keep the operator's address, use `ussd.service.type: LoadBalancer` with
`externalTrafficPolicy: Local`, and list the operators' networks in
`networkPolicy.ussdIngressFrom`. A client certificate from the operator also needs TLS passthrough
to the role.

**Database.** With the chart's PostgreSQL (CloudNativePG), the chart creates `plux_ussd` and keeps
its password. On a cluster that already exists, the migrations ran before the user did. Grant its
rights once, as the owner of the tables: `SELECT plux_ussd_grants();`. With an external
PostgreSQL, an administrator creates the user as above, and you give its connection URL in a
Secret: `ussd.database.existingSecret`.

**Outbound.** The network policy lets the role reach PostgreSQL, Valkey, the `api` role and the
function runner. List each operator's SMPP host in `ussd.smpp` (address range and port). Any
other destination, such as your auth delegate, goes into `networkPolicy.extraEgress.ussd`.

## Settings

The server reads them from the `ussd` section. `plux-server config validate -config <file>`
checks a file without starting.

| Setting | Meaning |
|---|---|
| `listen` | Address of the gateways' listener |
| `tls.certFile`, `tls.keyFile` | Required in production |
| `tls.clientCAFile` | Authorities of the operators' client certificates |
| `internalTLS` | The role's identity towards the other roles |
| `apiURL`, `gatewayURL` | `https://` addresses of those roles |
| `runtimeID` | The enrolled server runtime |
| `databaseURL` | Its own database user; use `PLUX_USSD_DATABASE_URL` |
| `trustedRoots`, `requireTrustedRoots` | Pin the first root of each environment |
| `dataResidencyRegion` | Country the data is kept in, such as `ET` |
| `allowSimulator` | Never in production |
| `drainTimeout` | Time to finish running requests on stop |

Pin the roots in production. `sha256sum 1.root.json` prints the value for `trustedRoots`.

Sizes, rates and time budgets are limits of the registry (`ussd.*`, `sms.*`), not settings.

## Keys

The role is a **server runtime**. It has two keys: one signs its calls (`plux-runtime-proof`), one
opens the content keys of confidential bundles (`plux-runtime-agreement`). The names are
`signing.keys.runtimeProof` and `signing.keys.runtimeAgreement`. No private key is put in a
Kubernetes Secret with Vault or PKCS#11.

| Backend | Use | Notes |
|---|---|---|
| File | Development only | Never for a production environment. In the chart the keys are lost with the pod |
| Vault | Production | The proof key is a Transit key. The agreement key is kept wrapped, because Transit cannot agree on keys. Give the role its own token, limited to these keys: `ussd.vaultTokenSecret` |
| PKCS#11 | Production | Run `plux-pkcs11-helper` beside the role with `--agreement-key plux-runtime-agreement`. The token's agreement key needs `CKA_DERIVE` |

The chart does not ship the PKCS#11 helper. Add it with `ussd.extraContainers`,
`ussd.extraVolumes` and `ussd.extraVolumeMounts`, and point `ussd.config.signing.backend: pkcs11`
and `ussd.config.signing.pkcs11.socket` at its socket.

## Enrolling a runtime

You need to be an installation administrator who holds `ussd.runtimes.manage`, with a step-up.
The calls are `plux.v1.ServerRuntimeService`.

1. Get the role's enrolment request. It holds public data only. (This build does not write it
   yet.)
2. Call `EnrolServerRuntime` with the request, a name (1 to 64 lower-case letters, digits and
   hyphens), and the scopes: the organisations and apps it may serve. Name a workload identity
   from the request's certificate if a renewed certificate must not need a rotation.
3. Put the returned ID in `ussd.runtimeID` and restart the role.
4. Check it with `ListServerRuntimes`.

`SetServerRuntimeScopes` changes what it serves. `RotateServerRuntime` takes a new request; the
old keys work until the new ones are used, or 24 hours. `RevokeServerRuntime` ends it for good.
See [revoking a runtime](../runbooks/ussd-runtime-revocation.md). An environment may refuse keys
of a backend (`PLX-6309`).

## Keeping data in Ethiopia

Plux does not decide what your law requires. Ask your legal adviser. To keep USSD data inside the
country, place all of these there:

1. The `ussd` role, the `api` role and the other Plux roles.
2. PostgreSQL, its replicas, its WAL archive and its backups. Backups include user data.
3. Valkey. It holds live sessions.
4. Object storage, and Vault or the hardware security module.
5. Logs, metrics and traces (`server.otlpEndpoint`).
6. Your auth delegate and, if you use one, your storage delegate.
7. The operators' connections. Declare each connection's `region`.

Then set `ussd.dataResidencyRegion: ET` for the `ussd` and `api` roles (the chart sets both). Studio
and the API then warn about a connection declared outside `ET`. A warning is not a block. The
setting does not move data and does not check where a server stands.

## Scaling

Sessions live in Valkey, so any instance can take the next key press. Add replicas, or enable
`ussd.autoscaling`. Keep at least two, so a rollout does not end sessions. On stop, the role
refuses new sessions, finishes running requests within `drainTimeout`, then closes. Raise
`server.shutdownGrace` with it. SMPP operators limit binds; each instance binds as the
connection's `connections` value says.

`/readyz` is ready when the adapters are loaded and, if there are any, at least one is connected.
Metrics: `plux_ussd_requests_total`, `plux_ussd_release_updates_total`,
`plux_ussd_releases_cached`.

## What fails closed

| Failure | What happens |
|---|---|
| Valkey is down | No session is kept or continued (`PLX-4501`). No memory fallback |
| The release cannot be verified or fetched | The session ends (`PLX-4502` or `PLX-4501`) |
| The runtime is revoked | Calls are refused (`PLX-6309`) |
| The SIM-swap answer is unknown | The setting `ussdSimSwapUnknown` decides |
| A connection does not authenticate the caller | The request is refused |

## Push, SMS and SIM swap

These follow the [plan](../plans/pre-12-full-ussd.md) and are not all built. Push is off until a
sub-feature is switched on; it needs consent, respects quiet hours and has a per-number daily
limit. SMS uses declared templates and has limits per number and per app. A SIM-swap query goes to
the adapter before a sensitive action.

## Runbooks

[Provider outage](../runbooks/ussd-provider-outage.md),
[SMPP bind](../runbooks/ussd-smpp-bind.md), [Valkey](../runbooks/ussd-valkey-outage.md),
[key backend](../runbooks/ussd-key-backend.md),
[runtime revocation](../runbooks/ussd-runtime-revocation.md),
[SIM-swap feed](../runbooks/ussd-sim-swap-outage.md),
[SMS cost](../runbooks/ussd-sms-cost-spike.md), [push abuse](../runbooks/ussd-push-abuse.md).
