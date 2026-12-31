<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# The institution's own USSD gateway

`plux-ussd-gateway` is a small program that an institution runs in its own network. It ends the
operator's line, takes a typed PIN, seals it for the institution's application and forgets it. The
role `ussd` of Plux then holds no digit of a PIN, in memory or anywhere else (`USSD-021`,
[ADR-0146](../adr/0146-ussd-gateway-of-an-institution.md)). It is optional: without it the role
seals the PIN itself. Messages and formats: [the reference](../reference/ussd-gateway.md).

It has no database, no cache and no way in except the operators and one health port. It is one static
binary, in the release archives and as the image `plux-ussd-gateway`, under AGPL-3.0-only.

## What you need

| Thing | From whom | For |
|---|---|---|
| A TLS certificate and key for the listener | Your authority | The operators call it. Name `tls.clientCAFile` when they have certificates too |
| A client certificate and key, and the root of the `ussd` role's certificate | Yours; the root from whoever runs Plux | The link to the role: TLS 1.3 with a certificate on both sides |
| The application's public key (P-256, PEM `PUBLIC KEY`) and its ID | Your application | Every secret is sealed to it |
| A private key of the gateway (P-256, PKCS #8 PEM) and its ID | You: `openssl genpkey -algorithm EC -pkeyopt ec_paramgen_curve:P-256` | The signed statements. It signs nothing else |
| The key that signs your releases (Ed25519, base64) and its ID | Plux: `keyid` in the `.sig` file; compare the key by a second way | The text packs |

Keep the private keys readable for the program's user only.

## 1. Give the app its words

The gateway writes the page of a secret itself, so the app must hold the words as translations:
`confirm-text.secrets`, `confirm-text.ask.view`, `confirm-text.more`, and for each act that a data
source confirms `confirm-text.act.<act>`, `confirm-text.ask.<act>` and `confirm-text.row.<key>`
([§1 of the reference](../reference/ussd-gateway.md)). With `confirm-text.secrets` present, the
compiler refuses a release that lacks one in any language, or whose page is too long (`PLX-1616`).

## 2. Create the connection in Plux

In Studio, under USSD, add an adapter with the profile `plux-ussd-gateway`:

| Field | Value |
|---|---|
| `clientCertSHA256` | SHA-256 of the gateway's client certificate in DER, in hexadecimal: `openssl x509 -in role.crt -outform DER \| sha256sum` |
| `country` | Of numbers that an operator sends without one, such as `ET` |
| `confirmationPurpose`, `confirmationApplication` | Purpose and application of the challenge, as your application computes it; both or neither |
| Networks | The addresses the gateway calls from |

Copy the address that Studio shows once. Its last part is a secret.

## 3. Write the configuration

Paths are relative to the file. An unknown member is an error.

```yaml
listen: ":8443"          # the operators
health: "127.0.0.1:9090" # /livez, /readyz and /metrics; reachable for you only
tls: {certFile: tls/server.crt, keyFile: tls/server.key}
role:
  url: https://ussd.example.com/ussd/v1/gateways/01f0…/THE-SECRET
  certFile: tls/role.crt
  keyFile: tls/role.key
  caFile: tls/role-ca.crt
application: {name: bank, keyId: bank-2026, keyFile: keys/bank.pub}
statement:
  keyId: gateway-2026
  keyFile: keys/gateway.key
  issuer: ussd-gateway.bank.example
  audience: [bank]
packs:
  directory: packs
  keys: {"THE-KEYID": "BASE64-OF-32-BYTES"}
operators:
  - id: ethio
    profile: http-generic
    networks: ["192.0.2.0/24"]
    values: {country: ET}
    secretFiles: {hmacSecret: keys/ethio.hmac}
```

| Member | Default | Meaning |
|---|---|---|
| `secret.shortest`, `secret.longest` | 4, 12 | The digits of a secret; nothing else is taken for one |
| `sessions.lifetime` | 5m | When a session is forgotten |
| `sessions.most` | `ussd.gatewaySessions` | How many run at once; one more is refused |
| `role.timeout` | 8s | How long an answer may take. The operator's own limit must be longer |
| `failureText` | An English sentence | What a person reads when a session cannot go on. No page of the app is shown then |
| `statement.type`, `statement.members` | `plux-ussd-input`, none | What your application expects beside the fixed members |

The operators are set up as in the [operator guide](ussd-operators.md), by the same profiles and
fields. Their address is `https://<gateway>/ussd/v1/gateways/<id>`.

## 4. Approve a release

A text pack in the folder is an approval: read it, then put it there. Without it the gateway shows
no page for a secret of that release.

```bash
plux release report 42 --kind text-pack --env production --out packs/release-42.json
```

The command writes `release-42.json` and `release-42.json.sig`. The gateway reads the folder every
30 seconds and takes both or neither. Keep the pack of the running release until its last session
has ended; a rollback has the pack of the release it goes back to.

## 5. Check and start

```bash
plux-ussd-gateway -config gateway.yaml -check
```

It reads the configuration, the keys and the packs, and stops. Without `-check` it serves until it
gets `SIGTERM`, and then lets running answers finish.

```bash
docker run --read-only --cap-drop ALL -p 8443:8443 -v "$PWD:/etc/plux:ro" ghcr.io/nightcode42/plux-ussd-gateway:VERSION
```

The image reads `/etc/plux/gateway.yaml`. Turn off core dumps and swap on the machine: the program
overwrites a secret as soon as it is sealed, but cannot protect memory that the system copies.

## When it does not work

| What you see | Look at |
|---|---|
| Every session ends with `failureText` at once | The link to the role: the certificate's hash and the network in Studio, the role's root in `role.caFile` |
| Ordinary pages work, a page with a PIN ends the session | No pack for this release, or a page of the app that is not what its words give. The log gives the reason and never the page |
| An ordinary page ends the session | It asks for a secret outside the page made for it: it holds a word of `confirm-text.secrets` |
| Your application refuses the envelope | It computes `bound` from other bytes. Compare with `schema/testdata/ussd/secret-envelope/vectors.json` |

Neither log nor metrics hold a number, a page or a digit.
