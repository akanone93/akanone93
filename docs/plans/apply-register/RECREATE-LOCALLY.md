<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# Apply Register — recreate the built app on your machine

This brings the **finished** Apply Register (17 plugins, 212 documents, 13 functions) onto a local Plux stack, so
you can open every plugin in Studio and experiment. Everything a person does in Studio is done in Studio; the
project itself is imported from a `.plux` archive, not rebuilt. Commands are only used where Studio has no page
(noted each time).
To build the app from nothing instead, follow the build sheet, [README.md](README.md).

Time: about an hour, most of it waiting for the first stack start and the function builds.

## 1. What you need

- Docker (Compose v2), Git, OpenSSL; Go (the version on the `toolchain` line of `backend/go.mod`), Bun 1.3.11,
  Flutter 3.47.5, Rust 1.97.0 with `rustup target add wasm32-wasip1`.
- A clone of this repository on the branch you were given, then `make setup` (pinned tools, git hooks).
- The app kit, kept on the branch `claude/handoff-temp` (the project, the assets, the host fonts and the `ar-api`
  test service). From the repository root:

  ```bash
  git fetch origin claude/handoff-temp
  mkdir -p ../ar-kit && git archive origin/claude/handoff-temp handoff/apply-register | tar -x -C ../ar-kit
  ```

  You now have `../ar-kit/handoff/apply-register/` with `project/`, `assets/`, `fonts/`, `ar-api/` and
  `db-inventory.md` (every setting of the original installation, secrets by name only). Below, `KIT` means that
  folder.
- The archive `apply-register.plux`: 4.8 MB, too large for the repository, so the maintainer hands it over as a
  file. Exported on 2026-12-05 from the original installation; SHA-256
  `d5b710a81d93ec44b0d06c2e2902f984d59e20882607913978a5478f9803af17`; 212 documents (`project/` of SCH-006 and
  `plux-archive.json` with the server-side setup the app needs). Its documents are newer than the kit's
  `project/` (experiments, the compact welcome page), so the documents come from the archive. The kit still
  provides what an archive does not carry: the functions' Rust sources, the assets, the fonts and `ar-api`.

## 2. Start the stack

1. `COMPOSE_PROFILES=functions make dev` — the server, Postgres, the object store, the function builder and runner,
   egress, the render worker of visual diffs and Studio. The first start builds the images (10–20 minutes).
2. **Studio reaches the server as it is.** The certificate step this guide used to need is gone (build log #179,
   fixed 2026-11-25): `make dev` issues the server a second certificate naming only `localhost` and `plux-server`,
   served to Studio's backend, which refused the development CA's IP name constraints. If every page still shows
   "Studio can't reach the Plux Server", the stack's secrets predate that fix: run `make compose-secrets` (it issues
   `deploy/compose/.secrets/tls/server-names.crt` when it is missing) and restart `plux-server`. A phone reaches the
   server as `localhost` through `adb reverse` (which `make dev` keeps on), not as `10.0.2.2`.
   On a slow or dropping connection the first build of Studio's image can fail in `bun install` with "Integrity
   check failed for tarball" (large downloads cut short while the other images download too); build it alone,
   `docker compose -f deploy/compose/compose.yaml -f deploy/compose/compose.dev.yaml build studio`, then run
   `make dev` again.
3. **Let the server reach `ar-api` on your machine.** The server reaches it as `host.docker.internal`: Docker
   Desktop provides the name, and on Linux `deploy/compose/compose.dev.yaml` maps it (`extra_hosts`).
4. Start the test service in a second terminal: `cd KIT/ar-api && go run .` (listens on `:8090`; demo sign-in
   `+15555550100`, code `000000`; staff `+15555550101`). Keep the kit outside the checkout, as §1 does: inside it,
   the repository's `go.work` takes over and `go run .` fails (run `GOWORK=off go run .` there).
5. Open Studio at <http://localhost:8081>. Sign in as `dev@plux.localhost`; the password is
   `PLUX_DEV_PASSWORD` in `deploy/compose/.secrets/dev.env` (open the file; do not paste it anywhere).

## 3. In Studio: you, the organisation, the team

1. **Profile › Security keys › Add security key.** Secrets, the gateway, restrictions, roles and publishing ask
   for it ("Confirm it's you").
2. **New organisation** (organisation menu): name `Apply Register`, key `apply-register`. The seeded `acme`
   works too; the original lived there.
3. **Administration › Teams:** `platform` (Platform), `orgs` (Orgs), `qa` (QA).
4. **Administration › Members:** invite the people who will work with you (the invitation is shown once; send it
   to them directly). Roles of the original: `release-manager`, `translator`, `auditor`.
5. **Administration › Restrictions:** subject team **Orgs**, permissions `release.publish, release.promote`,
   **In app** Apply Register, **In environment** production, reason "Designers may not publish to production".

## 4. In Studio: the app and its settings

1. **Apps › New app › From a .plux archive:** pick `apply-register.plux`; keep the name `Apply Register` and the
   key `apply-register`. Studio writes the 212 documents (locales, description and plugins come with them),
   creates the environments `development`, `staging` and `production`, and lists what is **Still to set up on this
   server**: the secrets, configuration values, upstreams, variables, functions and identity providers that the
   rest of this guide creates. The app canvas then shows 17 plugins and the native screens `licenses` and
   `sign-in`, all **Valid**.
   The archive predates spec 1.29.1 (build log row 360): a static source's data is now its `config.value`, so its
   four static sources (`categories` in `app.json`, `race` in `cityrun`, `tickets` in `devconf`, `liveStatic` in
   `maintainers`) report PLX-1170 until each source's `config` is `{"value": <its mock>}`. Edit each in the source's
   page (Data › the source › Configuration), or run the walk's `steps/static-migrate.mjs` (`write` to apply; it
   takes and releases each plugin's editing lock).
2. **Administration › Environments and secrets**, for each environment: `AR_GATEWAY_KEY` (any value; `ar-api`
   does not check it), the key the gateway upstreams of §6 send. `AR_PARTNER_KEY` does not go here — nothing reads
   it from this page: the functions read their `secrets` from the sensitive server-bound configuration values of §6.
3. **App canvas › Assets:** upload every file of `KIT/assets/` and `KIT/fonts/` (52 files; GIF, SVG, WebP, Lottie,
   Rive and fonts are all accepted).
4. **Design › Typography** (the app's areas in the side menu; also **Settings › Host fonts**), section **Host app
   fonts:** Inter (`fonts/inter-variable.ttf`), Noto Naskh Arabic, Noto Sans
   Ethiopic, IBM Plex Sans, Source Serif 4, JetBrains Mono — each with its uploaded file.

## 5. The CLI, for §6 and §7

The documents are already imported (§4.1). §6 and §7 need the CLI, run from `KIT/project` (the folder with the
functions' sources):

```bash
cd backend && go build -o ~/bin/plux ./cmd/plux && cd ..
export SSL_CERT_FILE="$PWD/deploy/compose/.secrets/ca/ca.crt" PLUX_SDK="$PWD/sdk/fn/plux-fn"
plux login --server https://localhost:8080      # approve the code in Studio with your security key
```

On Studio's approval page, set **Organisation** to Apply Register's (it starts on your first organisation, the
seeded `acme`, whose token cannot reach this app), tick that you started the sign-in, and **Approve**.

Edit `KIT/project/plux.json`: `server` `https://localhost:8080`, `organization` and `app` the IDs in Studio's
address bar (`/o/<organization>/apps/<app>`), `environment` `development`. Do not run `plux import` from the kit:
its documents are older than the archive's and would replace them.

## 6. What Studio has no page for yet

**Configuration values** (CLI). Each command asks for its own step-up: `plux login` does not count as one, and
the grant belongs to the one command that asked for it, so the six values are six confirmations per environment.
The command prints `This action needs a step-up. Open https://localhost:8080/stepup?request=…`; open that link in
the browser where Studio is signed in — the browser must trust the development CA
([deploy/compose/README.md](../../../deploy/compose/README.md), "Trusting the CA") — and press **Use my security key**;
the command goes on by itself. From `KIT/project`, for `--env development`, then `staging` and `production`. The
archive's setup list names all six values in all three environments; for staging and production local stand-ins
are enough (the two sensitive ones too) unless the values' owners give you theirs:

```bash
plux config set feeTable --tier live --value '{"standard":{"base":"2.50","perPage":"0.10"},"premium":{"base":"5.00","perPage":"0.05"}}' --env development
plux config set supportPhone --tier live --value '+1 555 555 0199' --env development
plux config set ratesEURUSD --tier live --type decimal --strict --value 1.0825 --env development
plux config set payeeIbanRelief --tier server-bound --value DE89370400440532013000 --env development
printf 'dev-partner-key' | plux config set AR_PARTNER_KEY --tier server-bound --sensitive --value-stdin --env development
openssl rand -base64 32 | tr -d '\n' | plux config set PASS_SIGNING_KEY --tier server-bound --sensitive --value-stdin --env development
```

Functions read their `secrets` (`AR_PARTNER_KEY`, `PASS_SIGNING_KEY`) from these sensitive server-bound values.

**Gateway upstreams, environment variables and the user identity provider** have neither a page nor a command
(build log #199). Paste this into the browser console of a Studio tab inside the organisation (any page under
`/o/…`); it asks for your security key once, then creates the 34 upstreams in each environment (one per gateway data source of the project), the three
development variables and the identity provider of staging and production, and prints a summary:

```js
(async () => {
  const org = location.pathname.split("/")[2];
  let csrf = "";
  const call = async (m, b) => {
    const r = await fetch(`/api/plux.v1.${m}`, { method: "POST", credentials: "same-origin", body: JSON.stringify(b),
      headers: { "Content-Type": "application/json", "Connect-Protocol-Version": "1", "x-plux-organization": org, ...(csrf && { "x-csrf-token": csrf }) } });
    const j = await r.json();
    if (!r.ok) throw new Error(`${m}: ${j.message}`);
    return j;
  };
  csrf = (await call("IdentityService/GetCurrentUser", {})).csrfToken;
  const stepUp = async () => {
    const b = await call("IdentityService/BeginStepUp", {});
    const c = await navigator.credentials.get({ publicKey: PublicKeyCredential.parseRequestOptionsFromJSON(JSON.parse(b.optionsJson)) });
    const b64 = (x) => btoa(String.fromCharCode(...new Uint8Array(x)));
    await call("IdentityService/CompleteStepUp", { requestId: b.requestId, credentialId: b64(c.rawId),
      clientDataJson: b64(c.response.clientDataJSON), authenticatorData: b64(c.response.authenticatorData), signature: b64(c.response.signature) });
  };
  const app = (await call("AppService/ListApps", { organizationId: org })).apps.find((a) => a.key === "apply-register");
  const envs = Object.fromEntries((await call("AppService/ListEnvironments", { appId: app.id })).environments.map((e) => [e.key, e.id]));
  const all = ["GET", "POST", "PATCH", "DELETE"];
  const rest = ["accounts", "api", "cacheFirst", "cacheNF", "cacheNet", "cacheSWR", "campaign", "catOrgs", "donations",
    "eligibility", "featured", "listings", "me", "org", "orgs", "partner", "products", "remote", "stats", "status", "sub",
    "subs", "verify"];
  const ops = {
    payments: [{ name: "charge", methods: ["POST"], pathPrefix: "/payments", transaction: { payee: "/payee", amount: "/amount", currency: "/currency" } }],
    transfers: [{ name: "deposit", methods: ["POST"], pathPrefix: "/transfers", transaction: { payee: "/to/iban", amount: "/amount", summary: "/reference", currency: "/currency" } }],
    reliefTransfer: [{ name: "donate", methods: ["POST"], pathPrefix: "/transfers/relief", transaction: { payee: "/payee", amount: "/amount", summary: "/reference", currency: "/currency" },
      bindings: [{ key: "payeeIbanRelief", jsonPointer: "/payee", display: true, label: "Recipient" }] }],
  };
  const upstreams = [...rest.map((n) => [n, "/v1", all, n === "accounts" ? "AL2" : "AL0"]), ["payments", "/v1", all, "AL2"],
    ["transfers", "/v1", all, "AL2"], ["reliefTransfer", "/v1", all, "AL2"], ["agenda", "", ["POST"], "AL0"],
    ["speakers", "", ["POST"], "AL0"], ["workshops", "", ["POST"], "AL0"], ["programmes", "", ["POST"], "AL0"],
    ["programme", "", ["POST"], "AL0"], ["queue", "", ["GET"], "AL0"], ["regLive", "", ["GET"], "AL0"], ["runner", "", ["GET"], "AL0"]];
  await stepUp();
  let n = 0;
  for (const [env, base, priv] of [["development", "http://host.docker.internal:8090", true],
    ["staging", "https://api.apply-register.example", false], ["production", "https://api.apply-register.example", false]]) {
    for (const [name, path, methods, assurance] of upstreams) {
      if (++n % 20 === 0) await stepUp();
      await call("SecurityAdminService/CreateUpstream", { upstream: { appId: app.id, environmentId: envs[env], name, baseUrl: base + path,
        apiKey: { header: "X-AR-Gateway", secretRef: "AR_GATEWAY_KEY" }, allowPrivateAddresses: priv, allowedMethods: methods,
        requiresAssurance: assurance, operations: ops[name] ?? [] } });
      await new Promise((r) => setTimeout(r, 250));
    }
  }
  await stepUp();
  const vars = { AR_BASE: "https://api.dev.applyregister.app/v1", PROMO_EARLY_CLOSES: "1803855600",
    FEE_TABLE: '{"campus":{"bachelor":"45.00","master":"60.00","phd":"0.00"},"cityrun":{"5k":"25.00","10k":"35.00","half":"49.00","full":"69.00"},"devconf":{"standard":"199.00","student":"49.00","vip":"399.00","workshop":"79.00"},"arena":{"standing":"39.00","seated":"59.00"}}' };
  for (const [key, value] of Object.entries(vars)) await call("AppService/SetVariable", { environmentId: envs.development, key, value });
  for (const env of ["staging", "production"]) {
    await call("SecurityAdminService/SetUserIdentityProvider", { provider: { appId: app.id, environmentId: envs[env],
      issuer: "https://api.apply-register.example/auth", jwksUrl: "https://api.apply-register.example/auth/.well-known/jwks.json",
      audiences: ["apply-register"], forwardClaims: ["role", "org", "region", "segment"] } });
  }
  console.log(`done: ${n} upstreams, ${Object.keys(vars).length} variables, 2 identity providers`);
})();
```

## 7. Functions (CLI; Studio shows and tests them, deploying is the CLI's)

From `KIT/project`, with `PLUX_SDK` set as in §5 and the builder running (`COMPOSE_PROFILES=functions`):

```bash
for f in $(ls functions); do plux fn deploy "$f" --env development --alias stable; done
plux fn triggers create --function reminders.daily --alias stable --cron @daily --tz Europe/Berlin --input '{"limit": 100}'
```

Each deploy builds in the sandboxed builder (8–20 s once Cargo's cache is warm) and runs the stored tests. The
13 module hashes equal those in `db-inventory.md`. The development deploys are what the Dev app needs: until the
functions exist, Studio cannot compile the app's draft (PLX-7031, "function … is unknown to the app's function
catalogue", in the session's console) and sends the phone nothing. The archive's setup list also names the 13
functions in staging and production: repeat the loop with `--env staging` and `--env production` (production asks
for a fresh `plux login`) to leave nothing on it.

## 8. Check, then experiment

- The app canvas: 17 plugins, all **Valid**; a plugin canvas opens with its screens; Problems shows notes only.
- **Functions** lists 13 functions with alias `stable`; **Tests** › Run on one passes.
- **Still to set up on this server:** Studio shows that list once, when the import finishes; it keeps no copy.
  Tick its items off by hand: the secret (§4.2), the configuration values (§6), the upstreams, variables and
  identity providers (§6's script prints 102, 3 and 2), the functions (§7).
- **Administration › Tokens:** create a CI token if you script the CLI (shown once).
- Publishing (§J1 of the sheet) works up to the release; see the open rows below first.

## 9. Open problems you may meet (build log)

| # | What you see | What to do |
|---|---|---|
| 194 | Pages fail with `PLX-8040` when you click through many pages quickly | Wait a minute: every Studio user shares the backend's address and one allowance of 300 calls a minute |
| 190 | After a reload, the publish build step shows only **Freeze and build** | Press it: it re-attaches to the builds; **Freeze again** then rebuilds |
| 197 | Reports: the app bundle's size is "not reported" | Harmless |
| 178 | An imported `.plux` archive brings the documents only, not the settings of §3–§7 | Recreate them as here; Studio lists them as **Still to set up on this server** |
| 352 | The Dev app lists another organisation's apps (`Developer · acme`) | Connect the phone from a page of Apply Register's organisation ([RUN-IN-DEV-APP.md](RUN-IN-DEV-APP.md) §4) |

`partner.submit` and `reminders.daily` call `AR_BASE` (`api.dev.applyregister.app`), which does not exist locally:
their calls fail on your machine by design, and their stored tests do not need it.
