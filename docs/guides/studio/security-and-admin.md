<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# Administration and Security

This guide covers the screens for devices, approvals, people and access, the audit log, and the
installation. The concepts are in [Governance](../governance.md), [Device trust](../device-trust.md),
[Sessions and step-up](../sessions-and-step-up.md) and [SSO and SCIM](../sso-and-scim.md). Every
page and action needs the matching permission; Studio says so when you lack it.

## Pair a device

1. **Connect your phone once:** under **Profile › Phones** choose **Connect a phone**. Studio asks
   for your security key, then shows a QR code that works once, for a minute. Scan it with the
   Plux Dev app: Studio then shows a two-digit number and the phone offers three; pick Studio's.
   The phone stays signed in, bound to a key in its keystore, until you sign it out there or it
   goes unused for 30 days ([ADR-0104](../../adr/0104-dev-app-phone-sign-in.md)).
2. **Open the app:** with the app open in Studio — its app canvas or any of its plugins — tap
   the app in the Dev app. The first time in your Studio session, a card shows a number and the
   phone asks you to pick it: on the app canvas above the connection pill at the bottom, in a
   plugin above the console; **Deny** refuses the phone. After a wrong pick the phone stays out
   until you choose **Let it try again**. The app opens at its entry screen, and the pill turns
   **Live**. The connection belongs to the app, not to a plugin: moving between the app canvas
   and its plugins keeps it, and reloading Studio keeps the same session, so the phone stays in
   it. On the phone, the pill at the top of the screen says the same and opens the dev sheet: the
   link's state, **Reconnect** (**Join again** once the session is over) and **Leave**, then the
   diagnostics in tabs — **Connection**, **Sync** (with **Sync now**), **Release** and
   **Problems**. When the session ends (Studio was closed or reloaded into a new session, or it
   expired), the phone joins again by itself: at once, every 15 seconds while Studio is not open,
   and when the app comes back to the foreground, showing the number to pick when Studio asks for
   one.
3. Any other device — a host app in a debug build, or a phone without the Dev app's sign-in —
   pairs with **Pair a device** in a plugin's top bar: a QR code, the pairing link and a **Short
   code**, with the time left (**New code** replaces an expired one). Scan the code, or paste the
   link or type the code ([run it locally](../run-locally.md) §4 step 6).
4. **Send to device** opens a screen with a **Screen route**, **Language**, **Theme** and **Text
   scale**. **Highlight selection on device** and **Capture screenshot** work on the paired device.
5. The **Developer console** under the plugin canvas has its tabs in a rail down its side:
   **Problems**, **Logs**, **Process flow**, **State**, **Network**, **Functions**, **Sync**,
   **Performance** and **Console**, then **Device** (open a screen with a language, theme and text
   scale) and, once one is captured, **Screenshot**. Each tab scrolls on its own. Above a device
   tab's rows, filter by device and level, search, **Pause**, and **Export trace**. When a
   phone joins, it first sends the problems its runtime already reported, so the console shows
   what the Dev app's debug panel shows. The pairing token is single-use: show it only to the device you are pairing.
   The console's state, a pill beside its name, says where it is: **Connecting…** and **Reconnecting…** in amber
   (after the server restarted, for example; it carries on by itself), **No device connected** in grey, or
   **Live** in green with the number of connected devices. A network that holds a streamed response back
   until it ends (some proxies and security scanners do) shows **Reconnecting…** for a few seconds; Studio
   then reads the events in short polls instead, a second or two behind.
   The device list marks each device *connected* or *offline*, and the **Logs** tab shows a line when a device
   connects or drops, with the reason. A device that pairs, or whose app restarted, is sent the current draft at
   once; a device that dropped resumes where it stopped and receives the edits it missed.

## Devices and security profile

**Devices**, **Security profile** and **Signing keys** are about one environment: choose it under
**Environment** at the top right. The address keeps the choice.

- **Devices** (under *Security*) lists registered devices with platform, app build, assurance and
  last attestation. Open one for its installed release, key storage, key thumbprint, attestation provider and, once
  revoked, the time, and
  choose **Revoke device**: it loses access at once and the reason is kept in the audit log
  ([Device revocation](../../runbooks/device-revocation.md)).
- **Security profile** shows the profile (*Standard*, *Strict* or *Maximum*) and every setting in
  force. **Change profile** first asks for a security-key check (step-up); the environment's overrides stay
  as they were.
  See the [configuration guide](../configuration.md).
- **Signing keys** and **Certificate pins** are read-only: they change in the offline key ceremony
  ([Key ceremony](../../runbooks/key-ceremony.md)). **Capability grants** lists the device APIs, network domains and functions the app
  approves for its plugins; **Edit grants** changes them, one entry per line.
- **Plugin requests** is what one plugin asks for, chosen at the top: the deployed functions it may call, each
  with an optional alias, the device APIs, and the network domains, one per line. Nothing is granted that is not
  listed. **Apply** writes it into the plugin's draft, after the same check as any other edit: what the app does not
  approve under **Capability grants** is refused with the reason, and a release is published only when every plugin
  requests a subset.

## Gateway

The **Gateway** area of an app holds, for the environment chosen at the top right, what its gateway
needs; reading it needs *app.read*, and every change needs *gateway.manage* and asks for your security
key (step-up).

- **Upstreams** lists the APIs the gateway may call for the environment's devices: each one's name (which
  data sources refer to), base URL, how the gateway signs in (none, an API key in a header, OAuth client
  credentials or a client certificate), the HTTP methods it forwards and its named operations. **Add
  upstream** and **Edit** open one form: credentials are named after the environment's secrets, never
  typed here; **Allow private and loopback addresses** is off by default and warns when turned on, because
  the gateway could then reach the server's own network. **Add operation** adds a row with a name, path,
  methods, assurance level, plugins and, for a payment, the transaction's fields; with no operation, any
  path is allowed. A change the server refuses leaves the form open with the reason and what you typed.
- **Configuration values** lists the values the gateway binds into requests (*Gateway, server-bound*) or
  devices read (*Devices, live*), with their type and version. A sensitive value is sealed when saved and
  only ever shown as *Sealed*; to change it, type it again. A change is refused when someone changed the
  value since you opened it.
- **User sign-in** is the identity provider whose user tokens the environment's devices may exchange: its
  issuer, its JWKS address (HTTPS), the audiences accepted and the claims passed on to upstreams.

## Approvals

**Approvals** has an **Inbox** of requests waiting for a decision, **History**, **Break-glass
reviews** and **Policies**. The **App** filter's **All apps** shows the organisation's own requests
and those of every app you can read, newest first. Open a request for its summary, the policies that apply, its risk, the
changes (for a promotion, each page, action or translation added, removed or changed; for a release
request, each part with its version, bundle hash and acknowledged warnings), the reports, the golden-image differences and the audit records, then **Approve** or
**Reject** with a comment. For an app on USSD the page also shows **Screens on USSD**: the screens reached
from the home menu, page by page, as they are **Now** and in **This release**, with what changed marked. You need the permission to decide approvals, and nobody decides a change
they asked for or made: Studio says so on your own requests, which **Requested by me** lists. A **Policy** names the resources, environments, actions and approvers and
lets you try it against a sample change before saving. **Break-glass reviews** list emergency
actions taken without prior approval, each with its justification and review due date; review them
before they become overdue ([Approval deadlock and break-glass](../../runbooks/approval-deadlock-and-break-glass.md)).
Reviewing needs both `audit.read` and `approvals.decide` — an Admin or Owner, or a person granted
both, such as a Release manager who also holds the Auditor role — and nobody reviews their own
action.

## Administration

**Administration** (in the organisation menu) has:

| Page | Use it to |
|---|---|
| Settings, Members, Teams | Rename the organisation, invite people: you choose the role, an address that is already a member changes nothing, and the invitation link to send to them is shown once, with a button to copy it, group them |
| Roles, Restrictions | Define roles; add restrictions that remove permissions whatever the grants (the last owner always keeps the ability to manage members and policies) |
| Explain access | Choose a person, a permission and, optionally, an app and one of its environments, and see why the person holds or lacks the permission: the grants it rests on (role, where, and the team it comes through) and the restrictions that remove it (patterns, where, reason) |
| SSO and SCIM | Identity providers and SCIM tokens |
| Environments and secrets | The environments of an app and their secrets, whose values are never shown again. The page opens on the app in use; the address keeps the app and environment you choose, and the sidebar follows |
| AI | Whether the organisation uses AI and with which providers; add a provider and its models, which are tested at once; choose a model per task, and a second one for when the first cannot be reached; see what each person, model and task used ([AI setup](../ai-setup.md)). Needs `ai.manage` |
| Tokens, Sessions | API and CI tokens, workload identities, and active sessions you can revoke |
| Audit log | Search by date, actor, action and resource; **Export CSV** saves every entry the filters match, not only the rows shown. One search and one export read at most 200 pages of the log, newest first, and the page says when that was not enough; export destinations, and **Add destination** to export the log to a SIEM: syslog (RFC 5424) always, CEF, OTLP logs and signed webhooks with a licence that includes them. A client key or signing secret is sent once and never shown again; a private or local address is refused unless allowed, which is for development |
| Compliance, Retention | Signed reports of changes in a period; how long each data class is kept |
| Licence, Limits | The enterprise licence (verified offline) and the organisation's limits and usage |

When the server refuses a page, the page says why and how to get past it, with the error code for
support:

- **Confirm it's you**: the page shows sensitive settings (SSO and SCIM, AI, Sessions); choose
  **Confirm with passkey**, and the page opens for the next five minutes.
- **A second factor is required**: the session was signed in with a password only; sign out and
  sign in with a passkey or your second factor.
- **Not included in your licence**: the feature (SCIM, compliance reports) belongs to the enterprise
  edition; **View licence** opens the licence page. Pages whose forms need a licence say so before
  anything is typed: without custom roles in the licence, **Roles** offers no **New role** and a
  custom role opens read-only; without compliance reports, **Compliance** offers no report form, and
  reports made earlier can still be downloaded. Change freezes are set with the CLI (`plux freeze`).
- **You don't have access**: ask an administrator for the permission.

Installation administrators also have **Installation**: health, organisations, storage use, job
queues, backups, trusted CI issuers, the AI providers that organisations share, and the audit chain.
**Storage use** shows the size of the
database only; the object store is not measured, so check it with your storage provider's tools.
**Job queues** counts per queue the jobs
**Waiting**, **Retrying after a failure** and **Discarded** (failed on the last attempt; the server
log says why).

## Notifications and your profile

The bell shows unread notifications by type; you can mute types. Notifications are kept for a
limited time; the audit log is the permanent record. **Profile** sets your theme (*Match system*,
*Light*, *Dark* or *High contrast*), language and density.
