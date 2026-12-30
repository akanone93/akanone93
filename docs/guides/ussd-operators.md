# Onboarding a USSD operator

This guide is for the person who asks a mobile operator for access and brings it to production. It
covers Ethio Telecom and Safaricom Ethiopia, Africa's Talking and a generic HTTP gateway. Running the server is in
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

A connection is made with `plux.v1.UssdAdapterService.CreateUssdAdapter`, or `plux ussd adapters
create`, by a member who holds `ussd.adapters.manage`. `ListGatewayProfiles` (`plux ussd adapters
profiles`) shows each field, its type and whether it is required. A connection file holds
`{"values":{},"secrets":{},"networks":[]}`. Secrets can also come from `--secrets-file` or stdin;
they are stored sealed and never returned. Give the `region` (`ET`) of the connection.

| Profile | Fill in | Operator must give |
|---|---|---|
| `ethio-telecom-smpp` | `host`, `port`, `systemId`, `password`; `tls` and `tlsCa` if offered. Check `addrTon`, `addrNpi`, `dataCodingGsm`, `dataCodingUcs2`, `segmentation`, `packedGsm` and the `op*` operation codes | All of them; the defaults are those of SMPP 3.4 |
| `ethio-telecom-http` | `requestFormat`, `sessionField`, `msisdnField`, `textField`, `textMode`, `replyFormat`, then the event and reply fields their messages need, and an authentication | Every field name and marker |
| `africastalking` | `pathSecret`; `username` and `apiKey` for SMS; `baseUrl` to reach their sandbox | Credentials and source addresses |
| `http-generic` | Only what differs from its defaults (`requestFormat` `json`, `sessionField` `sessionId`, `msisdnField` `msisdn`, `textField` `text`, `replyFormat` `json`, and so on), and an authentication | The fields they send and expect |

For Africa's Talking, a [nightly job](../../.github/workflows/ussd-sandbox.yml) sends one SMS to their sandbox when its secrets are set; test USSD by hand in their web simulator with `plux ussd adapters test`.

There is **no generic SMPP profile**. For an SMPP operator that has none, start from
`ethio-telecom-smpp` or `safaricom-et-smpp` and check every value against their specification.
The `safaricom-et-*` profiles are filled like the Ethio Telecom ones.

- **SMPP**: list the host in `ussd.smpp` of the chart, or the network policy blocks the bind.
- **HTTP authentication**: `clientCertFingerprint` or `clientCertSubject`, `hmacSecret`,
  `bearerToken`, or `basicUser` and `basicPassword`. Africa's Talking does not sign its calls: it
  is authenticated by the network list and the secret last path segment (`pathSecret`, long and
  random). Creating a connection returns the `callback_path` once; its last part is a secret. Give
  the operator your host name followed by that path.

Set `charsGsm`, `charsUcs2`, `responseMs` and `sessionMs` to the operator's limits. They can only
lower the installation's limits.

The `simulator` profile is for tests only.

### Testing a profile

Run the contract suite from a machine the operator's sandbox can reach, before you create the
connection:

```sh
plux ussd adapters test --profile ethio-telecom-smpp --config connection.json \
  --secrets-file - --msisdn <test number> --code '<short code>' --report report.json
```

SMPP binds from that machine. For HTTP, the operator must reach `--listen` (default
`127.0.0.1:8087`), usually through a tunnel; add the tunnel's and the operator's source addresses
to `networks`, and for Africa's Talking end the callback address with the `pathSecret`. You play
the person on the sandbox simulator or a test phone, as the command says. `--send` also makes the
declared push, SMS and SIM-swap calls to the test number. The command exits 1 when a case fails;
keep the report. `--profile simulator` plays itself and checks your setup without an operator.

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

First run `plux ussd adapters test` (section 3) and keep its report. It does not cover every item
above, so run the rest by hand. `plux ussd simulate` plays your own project without any operator
([USSD simulator](ussd-simulator.md)).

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

## 8. Switching provider

A second connection for the same code can stand by. Test it as in section 3, then switch it with
`plux ussd adapters switch` (`SwitchShortCodeAdapter`). Running sessions on the old connection end.
See [provider outage and switch](../runbooks/ussd-provider-outage.md).

Before going live, also read what the server build cannot yet do, in
[Running USSD](../operations/ussd.md#what-this-build-does-not-do-yet).
