# Running USSD

This page is for the people who run a Plux installation. It says how to switch the `ussd` role on,
enrol it, and where to keep its data. Operator contracts are in the
[operator onboarding guide](../guides/ussd-operators.md).

## What this build does not do yet

- No session can ask for an approval in the registered app. A transaction that needs one is refused.
- A push names a person by their number. Plux keeps only a hash of it, so a push cannot name an
  end-user ID.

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
other destination, such as your auth delegate, goes into `networkPolicy.extraEgress.ussd`. An auth
or storage delegate that is a Plux Function needs no entry: the role asks the `api` role, which
runs it. That role then has to reach a function runner.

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

An environment needs its signing root on the server before a runtime can serve it (`plux-server metadata upload-root`, see the [key-compromise runbook](../runbooks/key-compromise.md)); until then callers hear that the service is not available. Pin the roots in production. `sha256sum 1.root.json` prints the value for `trustedRoots`.

Sizes, rates and time budgets are limits of the registry (`ussd.*`, `sms.*`), not settings.
A lower value that an administrator sets for an organisation or an app is in force on USSD within
two minutes. Two kinds stay the installation's: the rate per short code
(`ussd.requestsPerSecondPerCode`), and the sizes of a bundle (`bundle.*`), which are checked when a
release is made; a published release goes on being served.

## Keys

The role is a **server runtime**. It has two keys: one signs its calls (`plux-runtime-proof`), one
opens the content keys of confidential bundles (`plux-runtime-agreement`). The names are
`signing.keys.runtimeProof` and `signing.keys.runtimeAgreement`. No private key is put in a
Kubernetes Secret with Vault or PKCS#11.

| Backend | Use | Notes |
|---|---|---|
| File | Development only | Never for a production environment. In the chart the keys are lost with the pod |
| Vault | Production | The proof key is a Transit key. The agreement key is kept wrapped in `signing.directory`, because Transit cannot agree on keys; all replicas must share that directory. Give the role its own token, limited to these keys: `ussd.vaultTokenSecret` |
| PKCS#11 | Production | Run `plux-pkcs11-helper` beside the role with `--agreement-key plux-runtime-agreement`. The token's agreement key needs `CKA_DERIVE` |

The chart does not ship the PKCS#11 helper. Add it with `ussd.extraContainers`,
`ussd.extraVolumes` and `ussd.extraVolumeMounts`, and point `ussd.config.signing.backend: pkcs11`
and `ussd.config.signing.pkcs11.socket` at its socket.

## Enrolling a runtime

You need to be an installation administrator who holds `ussd.runtimes.manage`, with a step-up.
The calls are `plux.v1.ServerRuntimeService`. The server takes them only from a browser session, never from a token: use
Studio's page **Server runtimes**. `plux ussd runtimes` is refused for now (`CLI-012`).

1. Start the role without `ussd.runtimeID` and take its enrolment request from the log: the
   attribute `enrolmentRequest`. It holds public data only. A role whose runtime is not accepted,
   for example after its keys changed, writes the request again.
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

See [data residency](data-residency.md).

## Scaling

Sessions live in Valkey, so any instance can take the next key press. Add replicas, or enable
`ussd.autoscaling`. Keep at least two, so a rollout does not end sessions. On stop, the role
refuses new sessions, finishes running requests within `drainTimeout`, then closes. Raise
`server.shutdownGrace` with it. SMPP operators limit binds; each instance binds as the
connection's `connections` value says.

`/readyz` is ready when the adapters are loaded and, if there are any, at least one is connected,
and when the runtime is enrolled (`ussdRuntime`). A process that also runs the `api` role leaves
the second check out: the administrator enrols the runtime through that very process.

Metrics: `plux_ussd_events_total` (by adapter, short code and outcome),
`plux_ussd_events_running`, `plux_ussd_answer_duration_seconds`, `plux_ussd_requests_total`,
`plux_ussd_release_updates_total`, `plux_ussd_releases_cached` and
`plux_ussd_telemetry_dropped_total` (events lost to a full buffer or a failed write).

## Telemetry and metering

The role writes the events of the sessions to the analytics, with `ussd` as their channel. Of a
person who has not agreed it records only that a session began and ended, errors by their code and
the remote control it met, without the hash of their number. Sessions, screens, pushes and SMS
segments are metered per app and day; a process that crashes loses at most ten seconds of counts.
The sessions of a test number go to the dev tools as well (`plux ussd debug`).

## What fails closed

| Failure | What happens |
|---|---|
| Valkey is down | No session is kept or continued (`PLX-4501`). No memory fallback |
| The release cannot be verified or fetched | The session ends (`PLX-4502` or `PLX-4501`) |
| The runtime is revoked | Calls are refused (`PLX-6309`) |
| The SIM-swap answer is unknown | The setting `ussdSimSwapUnknown` decides |
| A connection does not authenticate the caller | The request is refused |

## Push, SMS and SIM swap

Push is off until a sub-feature is switched on. It respects quiet hours and has a daily limit per
number. It reaches only people who agreed on the channel to the use of their data, so the app must
ask (`channels.ussd.consent`), and it does not end a session the person is in. A push asks for a
PIN only shortly after the person did something in a session they dialled.

A push is asked for by a server of the institution, which calls
`UssdPushService.SendUssdPrompt` with a workload identity that has `ussd.push.manage`. The field
`use` says what it is for:

- `USSD_PUSH_USE_SERVER_PROMPT`, or no use: the server starts something, such as a payment request.
- `USSD_PUSH_USE_CONFIRMATION`: the person confirms what they have just started, such as a transfer
  that the bank's core system has checked in the meantime. The `ussd` role must have seen the person
  act in a session they dialled, in the same app and environment, in the last five minutes. Otherwise
  the call is refused with `PLX-6308` and the reason `noRecentAction`. The caller cannot claim an
  action. This does not depend on `ussdPushPinWindowSeconds`, which is only about the PIN.

Both name a page of the live release and its parameters. A push that is queued in time leaves within
five minutes or expires.

SMS uses declared templates and has limits per number and per app. A SIM-swap query goes to the
adapter before a sensitive action.

## Runbooks

[Provider outage](../runbooks/ussd-provider-outage.md),
[SMPP bind](../runbooks/ussd-smpp-bind.md), [Valkey](../runbooks/ussd-valkey-outage.md),
[key backend](../runbooks/ussd-key-backend.md),
[runtime revocation](../runbooks/ussd-runtime-revocation.md),
[SIM-swap feed](../runbooks/ussd-sim-swap-outage.md),
[SMS cost](../runbooks/ussd-sms-cost-spike.md), [push abuse](../runbooks/ussd-push-abuse.md).
