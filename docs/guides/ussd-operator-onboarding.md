# Onboarding a USSD operator

This guide is for the person who asks a mobile operator for access and brings it to production. It
covers Ethio Telecom and Safaricom Ethiopia. Running the server is in
[Running USSD](../operations/ussd.md).

**We have not received the operators' real specifications.** The profiles
`ethio-telecom-http`, `ethio-telecom-smpp`, `safaricom-et-http` and `safaricom-et-smpp` are
templates. They are not verified against the operators. Treat every value in them as an assumption
until the operator confirms it in writing.

## 1. What to request

Ask each operator for:

- [ ] The interface they offer (HTTP or SMPP) and its full specification
- [ ] A sandbox, and test numbers
- [ ] Their source IP ranges, and yours to give them
- [ ] Server and client certificates, or the signing method
- [ ] Bind credentials (SMPP) or API credentials (HTTP)
- [ ] Response and session timeouts
- [ ] Character limits for GSM and Unicode (Amharic is Unicode) screens
- [ ] Session ID, message types and how a session ends
- [ ] Throughput and number of binds allowed
- [ ] Whether they support push, SMS, delivery reports and a SIM-swap query
- [ ] The short code, and how they prove who owns it
- [ ] An outage and escalation contact

## 2. Assumed values

| Value | Assumption in the profile |
|---|---|
| SMPP | Version 3.4 defaults; bind as transceiver, one connection, window 10, enquiry every 30 s, reply wait 10 s, UDH segmentation |
| SMPP capabilities | Push, SMS and delivery reports |
| HTTP | Nothing: every field name and marker comes from the operator |
| HTTP capabilities | None |
| SIM swap | Not offered |
| Screen size | The installation's limits (182 GSM, 80 Unicode characters) |

## 3. Filling in a profile

A connection is made with `plux.v1.UssdAdapterService.CreateUssdAdapter` by a member who holds
`ussd.adapters.manage`. `ListGatewayProfiles` shows each field, its type and whether it is
required. Give the profile ID, the `values`, the `secrets`, the `allowed_networks` and the
`region` (`ET`). Secrets are stored sealed and never returned.

- **SMPP**: `host`, `port`, `systemId`, `password` are required. Set `tls` and `tlsCa` when the
  operator offers TLS. Check `addrTon`, `addrNpi`, `dataCodingGsm`, `dataCodingUcs2`,
  `segmentation`, `packedGsm` and the `op*` operation codes against the specification. List the
  host in `ussd.smpp` of the chart.
- **HTTP**: fill `requestFormat`, `sessionField`, `msisdnField`, `textField`, `textMode` and
  `replyFormat`, then the fields the operator's messages need. Set up authentication:
  `clientCertFingerprint` or `clientCertSubject`, `hmacSecret`, `bearerToken`, or `basicUser` and
  `basicPassword`. The call returns the `callback_path` once. Its last part is a secret. Give the
  operator your host name followed by that path.

Set `charsGsm`, `charsUcs2`, `responseMs` and `sessionMs` to the operator's limits. They can only
lower the installation's limits.

Other ready profiles: `africastalking` (written from public documents, not verified),
`http-generic`, and `simulator` for tests.

## 4. Short code

Register the code (`RegisterShortCode`), prove you hold it (`StartShortCodeProof`), and let an
installation administrator approve it (`DecideShortCode`). Then set its routes
(`SetShortCodeRoutes`). A code has one active connection. Another may stand by; switching it
(`SwitchShortCodeAdapter`) is approved where the environment asks for it, and audited.

## 5. Acceptance tests

Run these on the operator's sandbox with their test numbers, and keep the evidence.

1. A dial opens the first screen within the operator's timeout.
2. A menu path of several steps ends with the expected screen.
3. Amharic text shows correctly and is not cut.
4. A long screen is split into pages.
5. A session the caller drops, and one that times out, end cleanly.
6. A repeated request does not repeat an action.
7. A request from another address or with wrong authentication is refused.
8. A lost bind comes back by itself (SMPP).
9. Delivery reports arrive, if offered.
10. A push arrives, if offered and you use it.

A command that runs a scripted acceptance test (`plux ussd adapters test`) is planned and not yet
there. Until then, run the steps by hand.

## 6. Security review

- [ ] The operator is authenticated on every request
- [ ] Traffic is encrypted, or the private link is documented
- [ ] Credentials are stored as secrets and have an owner and a rotation date
- [ ] Source address ranges are listed and the server sees them
- [ ] The PIN is visible to the operator and aggregator on this channel; the institution accepts
      this in writing
- [ ] No number or PIN appears in logs at either side that you control

## 7. Going live

1. The operator confirms every assumed value.
2. All acceptance tests pass on the sandbox.
3. The security review is signed.
4. A production connection is created with production credentials, separate from the sandbox.
5. The production short code is proven and approved.
6. The switch to the production connection is approved and audited.
7. Test one call from a real handset, then open the code.

Keep the sandbox connection for later changes. If the operator changes their specification, run the
acceptance tests again.
