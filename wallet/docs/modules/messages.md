# Messages (`MSG`)

One place turns events into messages for people and keeps what was said. It chooses the channels, fills the texts of the approved text pack in the language of the person, delivers through providers, watches delivery, holds the inbox with documents and secure letters, and runs bulk notices. No other module contacts a person directly.

| | |
|---|---|
| Module | `messages` · prefix `MSG` · risk Medium |
| Depends on | `parties`, `consent`, `connectors`, `configuration` |
| Used by | every module that informs a person |
| Package and schema | `wallet/backend/modules/messages`, package `message`, schema `message` in `core` |
| Errors | `WLT-2250` to `WLT-2299` |

## 1. Scope

**In:** rules from events to messages, check of the message texts in a text pack, channels push, SMS, email, voice and app inbox, delivery and receipts, preferences, push addresses, confirmation of email addresses, documents and secure letters, one-time code delivery, bulk notices and campaigns.
**Out:** writing, translating and releasing the texts (translations of the plugin `inbox`, [reach](reach.md) §4), creating and checking codes (`identity`, `onboarding`), creating statements and receipts (`account`), consent records (`consent`), phone numbers and email addresses (`party`), provider connections (`connector`), chat and complaints (`support`).

## 2. Data

The schema holds party IDs, never a name, phone number or email address.

### 2.1 `message`

| Field | Type | Notes |
|---|---|---|
| `id` | `msg_` ID | |
| `party_id` | `pty_` ID | |
| `event_id` | `evt_` ID or empty | Source; unique with `party_id` and `template_key` |
| `subject_id` | ID | Entity the message is about; order is kept per party and subject |
| `template_key`, `release` | text, digest | The key of the text, and the plugin release whose text pack was used |
| `topic` | `security`, `money`, `service`, `offers` | |
| `category` | code | `account`, `payment`, `card`, `loan`, `savings`, `support`, `system`, `offer` |
| `language` | BCP 47 | Used for rendering |
| `values` | typed list | `personal`, encrypted; party names are stored as party IDs only |
| `rendered_hash` | SHA-256 per channel | Proof of what was sent |
| `document_refs` | list | Files in object storage |
| `channels` | list | Planned order |
| `state` | code | §3.1 |
| `created_at`, `expires_at`, `read_at` | instants | |

### 2.2 `delivery`

| Field | Type | Notes |
|---|---|---|
| `message_id`, `channel`, `attempt` | | |
| `provider`, `provider_ref` | text | |
| `state` | `queued`, `handed_over`, `delivered`, `failed`, `expired`, `skipped` | |
| `reason` | code | |
| `parts`, `cost` | integer, `Money` | SMS parts and estimated cost |
| `handed_over_at`, `delivered_at` | instants | |

### 2.3 Other tables

| Field | Type | Notes |
|---|---|---|
| `preference.party_id`, `topic`, `channels`, `marketing_on`, `lock_screen_detail`, `quiet_from`, `quiet_to` | | One row per party and topic; the quiet hours stand once per party |
| `push_address.party_id`, `device_id`, `token`, `platform`, `failures` | | `token` is `secret` |
| `email_state.party_id`, `address_hash`, `confirmed_at`, `code_hash`, `code_expires_at`, `tries` | | Keyed hash of the address; `secret` code hash |
| `code_counter.destination_hash`, `window`, `count` | | Keyed hash of a number; no number |
| `personal_part.request_id`, `party_id`, `reference`, `stored`, `removed` | | The part of a copy of a person's data (CNS-045): written before the object store is called; made only for a copy, and a deletion is answered as failed; the file is deleted when the request has ended, and an ended request takes no later file |
| `letter.message_id`, `document_ref`, `document_hash`, `valid_from`, `valid_until`, `opened_at`, `confirmed_at`, `device_id` | | Proof of reading |
| `campaign.id`, `template_key`, `criteria` (list of field, operation, value), `start_at`, `estimate`, `cost_estimate`, `rate`, `state`, `sent`, `delivered`, `failed`, `skipped`, `created_by`, `approved_by` | | |

## 3. States

### 3.1 Message

```mermaid
stateDiagram-v2
  [*] --> created
  created --> queued
  queued --> sent
  queued --> failed
  queued --> expired
  sent --> delivered
  sent --> failed
  sent --> expired
  sent --> read
  delivered --> read
  failed --> read
  expired --> read
  read --> [*]
```

| State | Meaning |
|---|---|
| `created` | Stored; the inbox copy exists |
| `queued` | Waiting for a channel, for quiet hours or for a turn |
| `sent` | Handed to a provider |
| `delivered` | One outside channel confirmed delivery, or the inbox is the only channel |
| `failed` | Every channel failed |
| `expired` | No delivery within the time of the topic |
| `read` | The person opened it in the app |

`read` is final. `delivered`, `failed` and `expired` are final for delivery; the inbox copy stays until retention ends.

| From | To | When |
|---|---|---|
| — | `created` | A rule or `message.Send` produced it |
| `created` | `queued` | Channels are planned, in the same transaction |
| `queued` | `sent` | A provider accepted it |
| `queued` | `failed` | No channel is possible or all refused |
| `queued`, `sent` | `expired` | `expires_at` passed without delivery |
| `sent` | `delivered` | A receipt or the app confirmed |
| `sent` | `failed` | Final failure of every channel |
| `sent`, `delivered`, `failed`, `expired` | `read` | The person opened it |

### 3.2 Campaign

| From | To | When |
|---|---|---|
| — | `draft` | Created |
| `draft` | `estimated` | Audience and cost were calculated |
| `estimated` | `trial` | A trial to 1% was started |
| `trial` | `approved` | A second person approved after the trial |
| `approved` | `running` | The start time is reached |
| `running` | `paused` | Staff paused, or the budget or failure share stopped it |
| `paused` | `running` | Staff resumed |
| `draft`, `estimated`, `trial`, `approved`, `running`, `paused` | `stopped` | Staff pressed stop |
| `running` | `finished` | Every recipient has a result |

`stopped` and `finished` are final.

### 3.3 Email address

| From | To | When |
|---|---|---|
| — | `unconfirmed` | An address was added or changed |
| `unconfirmed` | `confirmed` | The right code was entered |
| `confirmed` | `unconfirmed` | The address changed |
| `unconfirmed`, `confirmed` | `removed` | Address removed or repeatedly rejected by the provider |

`removed` is final for that address.

## 4. How a message travels

A rule maps an event to a template key, a topic and channels in order (§15). The rules are the document `message_rules` of [configuration](configuration.md) §15.

A **template** is the text of a message for one channel and language. The templates are translations of the plugin `inbox` under the keys `message.<template key>.<channel>`; the module reads them from the text pack of the approved release ([platform integration](../platform-integration.md) §9). In the app the plugin itself shows the message from its key and values.

The inbox copy is written first and is always the reference copy. Then the outside channels follow.

```mermaid
sequenceDiagram
  participant E as event
  participant M as message
  participant P as push provider
  participant S as SMS provider
  E->>M: movement.completed
  M->>M: inbox copy (created, queued)
  M->>P: push (sent)
  alt app reports shown within message.pushWait
    P-->>M: delivered
  else no report and topic security or money
    M->>S: SMS
    S-->>M: DeliveryReported
  end
```

## 5. Requirements

### 5.1 Creating

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `MSG-001` | When an event of a rule arrives, the module **MUST** create one message per person named by the rule, with template key, topic and channels of the active `message_rules` version. | U, I | Medium | WIP |
| `MSG-002` | If the same event, or a repeat of `message.Send`, arrives again, then the module **MUST NOT** create a second message for the same event, person and template. | P, I, F | Medium | WIP |
| `MSG-003` | The message and its planned deliveries **MUST** be stored before any provider is called; after a crash the module **MUST** continue without a second hand-over where the provider accepts a repeated key. | F | Medium | WIP |
| `MSG-004` | The inbox **MUST** hold a copy of every message to a party, whatever happens on other channels. | I | Medium | WIP |
| `MSG-005` | If a template is unknown or a required value is missing or of the wrong type, then the module **MUST** refuse with `WLT-2250` or `WLT-2251`, park the event as failed delivery and alert staff. It **MUST NOT** send a text with an empty place. | U, F | Medium | WIP |
| `MSG-006` | If the party is `closed`, the module **MUST** send only `security` and `money` messages about that closure; for `deceased` and `erased` it **MUST** send nothing and record why. | U, I | High | WIP |
| `MSG-007` | `message.SendAgain` **MUST** send a stored message again only to the present verified address of its owner, with the same text and marked as sent again, at most `message.resendLimit`. It **MUST** refuse a message with a code, a closed or erased party and an offer with `WLT-2264`, and the repeat **MUST** be a new delivery of the same message. | I, S | Medium | WIP |

### 5.2 Channels and delivery

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `MSG-010` | For topics `security` and `money`, if push is not reported as shown within `message.pushWait`, then the module **MUST** send an SMS. | I, F | High | WIP |
| `MSG-011` | A rule marked critical **MUST** send push and SMS at once. | I | High | WIP |
| `MSG-012` | A person with no registered push address **MUST** receive `security` and `money` messages by SMS. | I | High | WIP |
| `MSG-013` | 95% of `security` and `money` messages **MUST** be handed to a provider within 3 s of the event. | L | Medium | WIP |
| `MSG-014` | A channel of voice **MUST** be used only where a connector offers it and a rule names it. | U | Low | WIP |
| `MSG-015` | If a provider fails or does not answer within its timeout, then the module **MUST** retry with growing delays and then with the next provider of the channel, and record every attempt. | F, C | Medium | WIP |
| `MSG-016` | If a provider gives no clear answer, then the module **MUST** ask for the state with `GetStatus` before it sends the same content again. | F, C | Medium | WIP |
| `MSG-017` | A receipt that is repeated, late, out of order or for an unknown reference **MUST NOT** move a message back or create a new one. | P, C | Medium | WIP |
| `MSG-018` | When a message is older than the expiry of its topic, the module **MUST NOT** send it by push, SMS or email any more; it **MUST** stay in the inbox. | U, F | Medium | WIP |
| `MSG-019` | For one person and subject, messages **MUST** be handed over in the order of their events; a failed or expired message **MUST NOT** block the next one. | I, P | Medium | WIP |

### 5.3 Content and safety

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `MSG-020` | A push text **MUST NOT** contain an amount, a name or an account on the locked screen unless the person switched `message.lockScreenDetail` on. | S, E | High | WIP |
| `MSG-021` | An SMS **MUST NOT** contain a link and **MUST NOT** ask for a PIN, password or code; it **MUST** carry the institution's name and, for a movement, its reference. | U, S | High | WIP |
| `MSG-022` | If a template contains a link in an SMS, or a request for a PIN, password or code in any channel, then its check **MUST** fail with `WLT-2263`. | U | High | WIP |
| `MSG-023` | A message with a one-time code **MUST** say what the code is for and that nobody may ask for it. A code **MUST NOT** be stored in any table, log or inbox. | S, U | High | WIP |
| `MSG-024` | An email **MUST NOT** contain personal data beyond the name of the person; it **MUST** say to open the app. | U, S | High | WIP |
| `MSG-025` | If the domain of the sender lacks valid SPF, DKIM or DMARC records at set-up or in the daily check, then email **MUST NOT** be sent from it (`WLT-2262`) and staff **MUST** be alerted. | I, F | Medium | WIP |

### 5.4 Templates

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `MSG-030` | A template **MUST** exist per language and channel with typed placeholders (`money`, `date`, `masked_account`, `party_name`, `text`), formatted by the language. The module **MUST** take it only from the text pack of an approved release (`RCH-083`), and a change of `message_rules` **MUST** be approved by a second person through the life cycle of `config.PutDraft`. | U, C | Medium | WIP |
| `MSG-031` | The check of a text pack before the approval of its release **MUST** count characters with the longest values: GSM-7 160 for one part and 153 per part of several, UCS-2 70 and 67. It **MUST** warn about several parts and give the cost, and fail above `message.maxSmsParts`. | U, P | Low | WIP |
| `MSG-032` | If a translation is missing, then the module **MUST** use the first language of the institution and raise an alert. The check of a text pack **MUST** refuse a release in which the text of a rule in force is missing. | U | Medium | WIP |
| `MSG-033` | Staff **MUST** be able to preview a template with sample values and send a test only to a phone registered for a staff member; any other number **MUST** be refused with `WLT-2261`. | S, E | Medium | WIP |
| `MSG-034` | The result of a movement made on USSD **MUST** be sent by SMS at once, with amount, state and reference, whatever the person has chosen for other channels. For `cash_out` the SMS to an outlet on USSD **MUST** carry the reference that the page of the outlet shows, and go out with the permit under the sender name registered for cash (`GRD-077`). | I, E, S | High | WIP |

### 5.5 Preferences, addresses and limits

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `MSG-040` | A person **MUST** be able to choose channels per topic. If the choice would switch off `security`, or all channels of `money` for outgoing payments, then the module **MUST** refuse it with `WLT-2254`. The inbox **MUST NOT** be switched off. | U, E | High | WIP |
| `MSG-041` | If `offers` are requested without a current consent `marketing`, then the module **MUST NOT** send them and record `WLT-2255`. Withdrawal **MUST** take effect for messages not yet handed over. | I | High | WIP |
| `MSG-042` | When a phone number or email address changes, the module **MUST** send a `security` notice to the old and the new address where both exist. | I, S | High | WIP |
| `MSG-043` | An email address **MUST** be used only after it was confirmed with a code. After `message.emailCodeTries` wrong entries or `message.emailCodeLifetime` the code **MUST** be void (`WLT-2256`). | U, S | Medium | WIP |
| `MSG-044` | A push address **MUST** belong to one device and person; registering it for another person **MUST** remove the first. It **MUST** be removed when the session ends or the device is removed, and after `message.pushFailures` permanent errors. | I, S | High | WIP |
| `MSG-045` | During quiet hours in the person's time zone, `service` and `offers` messages **MUST** be delivered to the inbox at once and by other channels only after the quiet hours. | U, F | Low | WIP |
| `MSG-046` | If a person has received `message.offersPerDay` offers on a day, then further offers **MUST** be skipped on outside channels. | U | Low | WIP |
| `MSG-047` | If more codes are requested for one number than `message.codeLimit` allows, then the module **MUST** refuse with `WLT-2253` and the time from which one is possible, whatever party or device asks, with the same answer for registered and unknown numbers. | S, P | High | WIP |
| `MSG-048` | A code for a number that has no party **MUST** be handed to the provider within the request; the number **MUST NOT** be stored. If every provider fails, then the answer **MUST** be `WLT-2258`. | S, F | High | WIP |
| `MSG-049` | When the SMS cost of the month reaches 80% and 100% of `message.smsBudget`, the module **MUST** alert staff. At 100% it **MUST** stop bulk and `offers` by SMS (`WLT-2260`) and **MUST NOT** stop `security` or `money`. | I, F | Medium | WIP |

### 5.6 Inbox and documents

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `MSG-050` | The inbox **MUST** give list, unread count, categories and search, newest first, only to its own person; another person's message **MUST** be answered with `WLT-0004`. | S, C | High | WIP |
| `MSG-051` | Messages and documents **MUST** be kept as long as `consent.retention` says and **MUST** remain after a change of phone or number. After erasure of the party they **MUST** be removed as that rule says. | I | High | WIP |
| `MSG-052` | A document **MUST** be given as a signed PDF with date and validity, after checking its hash. If the file is missing or the hash differs, then the module **MUST** answer `WLT-2257` and alert staff. | I, S | High | WIP |
| `MSG-053` | For a secure letter the module **MUST** record time and device of first opening and of the confirmation of reading, once, with `message.MarkRead`, which the app calls when it shows the letter. Staff **MUST** see whether it was read and **MUST NOT** mark it read. | I, S | Medium | WIP |

### 5.7 Bulk messages

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `MSG-060` | A campaign **MUST** show the number of recipients and the estimated cost by criteria before anything is sent. | I | Medium | WIP |
| `MSG-061` | A campaign **MUST** be sent to 1% first and then **MUST** need approval by a second person before the rest; without it, it **MUST NOT** continue. | E, S | Medium | WIP |
| `MSG-062` | Bulk messages **MUST** be limited to `message.bulkRate` and **MUST** give way to `security` and `money` messages, so that `MSG-013` still holds. | L | Medium | WIP |
| `MSG-063` | Stop **MUST** take effect within 10 s; messages not handed over **MUST** be skipped and the report **MUST** give sent, delivered, failed and skipped. | I, F | Medium | WIP |
| `MSG-064` | If more than `message.bulkFailShare` of the handed-over messages of a campaign fail, then it **MUST** pause and alert staff. | F | Low | WIP |

## 6. Operations

| Operation | Caller | Purpose | Approval |
|---|---|---|---|
| `message.Send` | `system` | Send a message by its template key to a party, or a code to a number | `none` |
| `message.ListInbox`, `GetMessage`, `MarkRead` | `customer`, `agent`, `merchant`, `business` | Read the inbox | `session` |
| `message.ConfirmRead` | `customer` | Confirm a secure letter | `session` |
| `message.GetDocument` | `customer`, `agent`, `merchant`, `business`, `staff` | A signed document | `session`, `permission+reason` |
| `message.GetPreferences`, `SetPreferences` | `customer`, `agent`, `merchant`, `business` | Channels per topic, lock screen detail, quiet hours | `session` |
| `message.RegisterPushAddress`, `ReportShown` | `customer`, `agent`, `merchant`, `business` | Push token and receipt of the app | `session` |
| `message.ConfirmEmail` | `customer` | Enter the email code | `session` |
| `message.ReportDelivery` | `connector` | Receipts and replies of providers | `none` |
| `message.GetStatus` | `staff` | Deliveries of a person or message | `permission` |
| `message.SendAgain` | `staff` | Send a stored message again to the verified address of its owner | `permission+reason` |
| `message.GetReport` | `staff` | Deliveries, failures and cost by provider, channel and template | `permission` |
| `message.PreviewTemplate`, `TestTemplate` | `staff` | Preview and test a text of an approved or proposed text pack | `permission` |
| `message.PrepareCampaign`, `StartTrial` | `staff` | Audience, estimate, trial | `permission` |
| `message.ApproveCampaign` | `staff` | Release the rest | `four-eyes` |
| `message.PauseCampaign`, `ResumeCampaign`, `StopCampaign` | `staff` | Control | `permission+reason` |
| `message.ListCampaigns`, `GetCampaign` | `staff` | Campaigns with audience size, trial result, cost and complaints | `permission` |

## 7. Events

| Event | When | Content |
|---|---|---|
| `message.sent` | A provider accepted a delivery | Message ID, party ID, template key, topic, channel |
| `message.delivered` | Delivery confirmed | Message ID, channel |
| `message.failed` | Every channel failed | Message ID, reason code |
| `message.read` | Opened or a letter confirmed | Message ID, party ID, time |

## 8. Errors

| Code | Reason | When | Customer sees |
|---|---|---|---|
| `WLT-2250` | `TEMPLATE_UNKNOWN` | No rule, or no text in the approved text pack | — (fault) |
| `WLT-2251` | `PLACEHOLDER_INVALID` | Value missing or wrong type | — (fault) |
| `WLT-2252` | `NO_CHANNEL` | No address for an outside channel | — (staff) |
| `WLT-2253` | `CODE_LIMIT` | Too many codes for a number | Too many codes were requested. Try again at the time shown |
| `WLT-2254` | `CHOICE_NOT_ALLOWED` | A required notice would be switched off | This notice cannot be switched off |
| `WLT-2255` | `MARKETING_CONSENT_MISSING` | Offer without consent | — (staff) |
| `WLT-2256` | `EMAIL_CODE_INVALID` | Wrong, old or used up | The code is not valid. Request a new one |
| `WLT-2257` | `DOCUMENT_UNAVAILABLE` | Missing or damaged file | The document is not available at the moment |
| `WLT-2258` | `DELIVERY_UNAVAILABLE` | A code could not be handed over | The message could not be sent. Try again |
| `WLT-2259` | `CAMPAIGN_STATE` | Action not allowed in this state | — (staff) |
| `WLT-2260` | `BUDGET_EXHAUSTED` | Monthly budget used for bulk or offers | — (staff) |
| `WLT-2261` | `TEST_RECIPIENT_NOT_STAFF` | Test to a number that is not of staff | — (staff) |
| `WLT-2262` | `DOMAIN_NOT_AUTHENTICATED` | Email records missing | — (staff) |
| `WLT-2263` | `UNSAFE_TEXT` | Link in SMS or request for a secret | — (staff) |
| `WLT-2264` | `NOT_SENT_AGAIN` | Limit reached, code, offer or closed party | — (staff) |

## 9. Settings

| Key | Default | Bounds | Set by | Change |
|---|---|---|---|---|
| `message.channels` | §15 | channels of active connectors; not below `MSG-040` | Institution | Four-eyes |
| `message.pushWait` | 60 s | 10 s–15 min | Institution, by topic | Live |
| `message.expiry` | security 1 h, money 15 min, service 24 h, offers 72 h | 5 min–7 d | Institution, by topic | Live |
| `message.quietHours` | 21:00–08:00 | any span up to 14 h | Country, Institution, Customer | Live |
| `message.offersPerDay` | 2 | 0–10 | Country, Institution | Four-eyes |
| `message.lockScreenDetail` | off | on, off | Customer | Live |
| `message.codeLimit` | 3 per 10 min and 8 per 24 h | 1–10 per 10 min, 3–30 per 24 h | Institution | Four-eyes |
| `message.smsBudget` | none | any amount per month | Institution | Four-eyes |
| `message.maxSmsParts` | 3 | 1–6 | Institution | Four-eyes |
| `message.bulkRate` | 20 per second | 1–500 per second | Installation, Institution | Live |
| `message.bulkFailShare` | 20% | 5–80% | Institution | Live |
| `message.resendLimit` | 3 per message and day | 1–10 | Institution | Live |
| `message.emailCodeTries` | 5 | 3–10 | Institution | Four-eyes |
| `message.emailCodeLifetime` | 30 min | 5 min–24 h | Institution | Live |
| `message.pushFailures` | 3 | 1–20 | Installation | Live |

## 10. Permissions

| Permission | Allows | Operations |
|---|---|---|
| `wallet.message.view` | Deliveries, costs, reports | `message.GetReport`, `GetStatus`, `ListCampaigns`, `GetCampaign` |
| `wallet.message.resend` | Send a stored message again, with a reason | `message.SendAgain` |
| `wallet.message.document` | Open a document of a customer, with a reason | `message.GetDocument` |
| `wallet.message.template` | Preview and test templates | `message.PreviewTemplate`, `TestTemplate`; drafts of `message_rules` |
| `wallet.message.campaign` | Prepare, try and control campaigns | `message.PrepareCampaign`, `StartTrial`, `PauseCampaign`, `ResumeCampaign`, `StopCampaign` |
| `wallet.message.approve` | Approve campaigns of others | `message.ApproveCampaign` |

## 11. App pages

| Plugin / page | Purpose | Guard | Special states |
|---|---|---|---|
| `inbox` / `list` | Messages with unread count, categories and search | signed in | Offline shows the cached list with its time |
| `inbox` / `message` | One message with links into the app | signed in | Letter waiting for confirmation |
| `inbox` / `document` | Show, save and share a document | signed in, secure page | Document not available |
| `inbox` / `preferences` | Channels per topic, lock screen detail, email | signed in | Email unconfirmed; push blocked by the phone |

**`list`:** a `SearchField`, tabs for the categories, then an `InfiniteList` of cards with title, first line, date and an unread mark; `SkeletonLoader` while loading. Action: open; mark all as read.

**`message`:** title, date, text with `MoneyText` and `MaskedText`, document cards, a button to the related entity, and for a secure letter a confirmation button with a `ConsentCheckbox`. Opening marks it read.

**`document`:** a `MarkdownView` or PDF view with date and validity, buttons to save and share. Screenshots are prevented where the phone allows.

**`preferences`:** a `SettingsList` per topic with channel switches, locked ones shown with the reason, the lock screen switch, and the email with its state; `OtpInput` to confirm it.

On USSD: the last five messages of `money` and `security`, and the status of a complaint.

## 12. Portal pages

- Message rules, and preview and test of their texts: [operations portal](../ui/operations-portal.md).
- Delivery status, providers, failures and costs: [operations portal](../ui/operations-portal.md).
- Campaigns with estimate, trial, approval and stop: [operations portal](../ui/operations-portal.md).

## 13. Acceptance examples

| ID | Given | When | Then |
|---|---|---|---|
| `MSG-002/a` | `movement.completed` is delivered twice within 1 s | Both are processed | One message exists and one push is sent |
| `MSG-010/a` | `message.pushWait` 60 s; the phone is off | A debit completes at 10:00:00 | Push at once, SMS at 10:01:00, state `sent` then `delivered` |
| `MSG-015/a` | The first SMS provider times out | A `security` message is sent | The state is asked, the second provider delivers, both attempts are recorded |
| `MSG-017/a` | A message is `read` | A late failure receipt arrives | The state stays `read` |
| `MSG-007/a` | A message with a one-time code and a receipt of the same day | Staff send both again | The receipt goes to the present verified number; the code is refused with `WLT-2264` |
| `MSG-018/a` | A payment alert created at 10:00 while providers are down until 10:20 | Providers return | No SMS; state `expired`; the inbox holds it |
| `MSG-020/a` | Lock screen detail off; ETB 500 is received | The push arrives | The text says that money was received, with no amount or name |
| `MSG-022/a` | A template for SMS contains a web address | It is checked | `WLT-2263` |
| `MSG-031/a` | A UCS-2 template of 75 characters with the longest values | It is checked | Warning: 2 parts, with the cost |
| `MSG-034/a` | An outlet serves a cash-out of ETB 800 on USSD | The customer has confirmed on the own phone | The page of the outlet and an SMS to the outlet show the same reference; without the SMS no cash is given |
| `MSG-040/a` | A customer unticks every channel of outgoing payments | The choice is saved | `WLT-2254`; the earlier choice stays |
| `MSG-041/a` | An offer is queued for quiet hours; consent is withdrawn at 07:00 | 08:00 arrives | Nothing is sent by push, SMS or email |
| `MSG-047/a` | 3 codes sent to one number in 10 minutes | A fourth is requested from another device | `WLT-2253` with the time; no SMS |
| `MSG-049/a` | The budget is fully used | A campaign is running and a debit completes | The campaign pauses; the debit SMS is sent |
| `MSG-052/a` | The stored file of a statement has another hash | The customer opens it | `WLT-2257` and a staff alert |
| `MSG-061/a` | A campaign for 40,000 persons | The trial of 400 ends and no second person approves | The other 39,600 receive nothing |
| `MSG-063/a` | A campaign at 20 per second has sent 6,000 of 40,000 | Staff press stop | Within 10 s no further hand-over; the report shows the rest as skipped |

## 14. Decisions taken here

| Decision | Reason | How to change it |
|---|---|---|
| The values and addresses of a person go with the event `consent.dataErased`; the proof of what was sent stays | `consent` alone knows when the last period has ended | `MSG-051`, `parts/service/src/news.rs` |
| The message stores key, values and party IDs and is rendered on reading | The `core` database holds no names; the hash proves what was sent | §2.1 |
| Codes to numbers without a party are sent within the request | The number need not be stored anywhere | `MSG-048` |
| Push counts as delivered only when the app reports it | Providers confirm only acceptance | `message.pushWait` |
| Rules are a document here, texts are translations of the plugin `inbox` | One place for translating, one approval for every text of a release | [ADR W-0019](../adr/w-0019-functions-of-the-platform.md), §15 |
| Security and money messages ignore quiet hours and budget | A late warning about money can cause loss | — |
| Voice is only through a connector | Few providers offer it | `message.channels` |
| Events of other modules reach the module as a `Happening` through `take_event`; a rule names the role of the person, its placeholders with their types and the modules that may send its key | The publishing modules do not yet list `messages` as subscriber | §4 |
| A value with markup, a link, a hidden or control character, or seven or more digits in a row is refused with `WLT-2251`; only `token`, `reference` and `number` may hold long numbers; `masked_account` shows at most four digits | Event values are hostile until checked | `MSG-005` |
| A push holds no amount, account or name and an email no amount or account, also when the person allows lock screen detail | Stricter until preferences are built | `MSG-020`, `MSG-024` |
| A message to a party without any outside address is stored as `failed` with `no_channel`; `message.Send` succeeds, `WLT-2252` is given by `message.SendAgain` | The inbox copy must exist | `MSG-004` |
| A code goes only to a number without a party; the rule must be of topic `security` and name the calling module | A code is never stored | `MSG-023`, `MSG-048` |
| A message with a code is not stored, so `message.SendAgain` finds nothing to send | Follows from the row above | `MSG-007` |
| Messages without a subject have no order among each other; a waiting fallback SMS does not hold back a later message | Order is per person and subject | `MSG-019` |
| A connector reports only on deliveries of the provider with its own name; a report of anything else is answered and ignored; only the app makes a push delivered | A connector may be hostile | `MSG-017` |
| An unclear answer is asked about three times before the next provider gets the text | A duplicate is worse than a wait | `MSG-016` |
| `message.SendAgain` asks the party module inside its transaction; that port must answer within the deadline of the call | The operation is declared `writes` | `message.SendAgain` |
| The check of a text pack is `check_texts`; a request for a secret is found by English words (`PIN`, `password`, `code` with an asking verb and no negation before it) | Other languages cannot be checked by words; the approval by a second person covers them | `MSG-022` |
| The module adds the institution's name to an SMS that lacks it, the sentence `code_warning` to an SMS with a code and `open_app` to an email, each a text of the pack; without it nothing is sent | What a text must say cannot be verified in every language | `MSG-021`, `MSG-023`, `MSG-024` |
| An email shows only dates and the recipient's own name; a push with amounts is the separate text `<key>.detail` and used only with lock screen detail on | Stricter reading | `MSG-020`, `MSG-024` |
| No email without a passed domain check of the last 25 hours | Unknown stays unknown | `MSG-025` |
| Without a price of an SMS part a set budget counts as used for offers, and no campaign is prepared | An unknown cost is not zero | `MSG-049`, `MSG-060` |
| Push addresses are the module's own table; `message.SendAgain` uses what was last known of a party and the hand-over checks again | No other part is asked inside a transaction | `message.SendAgain` |
| A change-of-address notice is a second delivery to the address before; the connector knows both | The module holds no address | `MSG-042` |
| A try of an email code is counted on connections of its own | A refusal rolls the operation back | `MSG-043` |
| Removal empties the values and hides the message; keys, hashes and states stay | Proof of what was sent | `MSG-051` |
| A campaign takes only a rule of topic `offers` without placeholders; its audience is read by the worker, not by `PrepareCampaign`; the trial is one percent rounded up | Consent, quiet hours and the daily number then hold for every bulk message | `MSG-060`, `MSG-061` |
| The words for a secret, for asking and for refusing are data of each language beside the texts of a release (`Book::words`); the English ones hold in every language besides. A language without words for a secret and for asking fails the check and sends nothing. They are compared after folding marks, width, look-alike letters and unseen characters, against the template, the template without its places and the finished text | `MSG-022` in every language | `words.rs`, `fold.rs` |
| A stop keeps the answer of a call under way and queues nothing after it; a paused or stopped campaign never hands over again by itself what has an unknown outcome, which is recorded `failed` with `unclear`. A claimed delivery whose program died before it wrote an answer expires | Unknown stays unknown | `MSG-063`, `0126_messages_stop.sql` |
| The place `{card}` of the type masked account is filled by `messages` itself: once for each event about a card it asks `card.GetMasked` through its port `Cards`, waits 1 s, and keeps four digits behind four dots in the message only. What the publisher says of the card does not count | No event holds digits of a card ([ADR W-0021](../adr/w-0021-accesses-and-event-content.md) point 4) | `MSG-005`, `MSG-013` |
| Without an answer, for an unknown card or any other form than four digits, the place takes the text `card_word` of the inbox channel, at most 20 characters; a text pack without it is refused | A message never has an empty place and is never held back for the digits | The text pack |
| Lists load in blocks of 20 with a "More" button; a document is not saved or shared | A list of fixed height cuts off large text; sharing needs a function of the platform | Build the element from the platform's widget and test it on a device |
| The document `message_rules` holds one list `rules`; one fault refuses the whole document and the earlier release stays in force. Each approved release of the plugin `inbox` stands in the document `releases` with the digest of its text pack, the newest last; without the newest pack the release is refused | Half a set of rules would drop a warning without a sign | `MSG-030`, `RCH-083` |
| A rule names a person by the role that the field of the event gives: `partyId` and each of `partyIds` is `owner`, and the others are `agent`, `payer`, `receiver`, `guarantor`, `referrer`, `super_agent`, `approver`, and for a relation `holder` and `other`. A text can show the amount of an event as `money`, its other amounts and dates under their own names, its day as `date`, what it is about as `reference`, and the codes `state`, `kind`, `reason` (only a reason class) and `next_step`. Everything else of an event is not offered: an internal reason could tell a person that they are being watched, and somebody who was reported has no role | The table below names places in words only | `MSG-001`, `MSG-005`, `parts/service/src/notices.rs` |
| While `parties` does not answer, a message is neither made nor withheld: the event or the call is refused with `WLT-0010` and comes again | A short failure must not lose a warning | `MSG-001`, `MSG-018` |
| A gateway is a connector of the type `message_delivery`, called with the purpose `delivery`; `connector.sms_second` is asked when the first one cannot. The number is read from `parties` for each hand-over and stored nowhere | `ARC-088`; the module holds no address | `MSG-015`, `MSG-048` |
| `parties` tells only the present number. So the notice to the address before a change is not sent, and `messages` says so by `previous` | `MSG-042` waits for that answer of `parties` | `MSG-042` |

## 15. Delivered rules

Channel codes: I inbox, P push, S SMS, E email. "P→S" means SMS follows if push is not shown in time; "P+S" means both at once. "Off" says whether the person can switch off outside channels; "one" means to one channel only. All rows also write the inbox. An event of a module that has no row here produces no message.

| Event or caller | Template key | Topic | Channels | Off | Placeholders |
|---|---|---|---|---|---|
| **Access and protection** | | | | | |
| `message.Send` by `onboarding` | `code_registration` | security | S | No | code, purpose, institution |
| `message.Send` by `identity` | `code_recovery` | security | S | No | code, purpose, institution |
| `identity.signedIn` on a new device | `new_sign_in` | security | P+S | No | date, device kind |
| `identity.deviceRegistered` | `device_added` | security | P+S | No | date, device kind, end of the lower caps, "this was not me" |
| `identity.deviceRemoved` | `device_removed` | security | P→S | No | date |
| `identity.pinChanged` | `pin_changed` | security | P+S | No | date |
| `identity.pinLocked` | `pin_locked` | security | P+S | No | date, next step |
| `identity.recoveryStarted`, `identity.recoveryWaiting` | `recovery_started` | security | P+S, E | No | date, end of the wait, how to stop |
| `identity.recoveryCompleted` | `recovery_done` | security | P+S, E | No | date |
| `identity.accessBlocked` | `access_blocked` | security | S, E | No | date, next step |
| `identity.accessUnblocked` | `access_unblocked` | security | P→S | No | date |
| `identity.approvalRequested` | `question_waits` | security | P | No | kind of question, deadline |
| `identity.approvalRefused` repeated | `approval_refused` | security | P→S | No | date |
| `trust.emergencyStopSet` | `stop_set` | security | P+S, E | No | date, who, "keep the stop" |
| `trust.stopLiftRequested` | `stop_lift` | security | P+S, E | No | time at which it ends, how to keep it |
| `trust.emergencyStopLifted` | `stop_lifted` | security | P+S | No | date |
| `trust.protectionChanged` | `protection_changed` | security | P→S | No | kind, start |
| `trust.trustedPersonChanged` | `trusted_person` | security | P→S | No | party name, state |
| `trust.fraudReported` | `report_received` | security | P→S | No | number, time of the answer |
| `trust.fraudReportDecided` | `report_decided` | security | P→S | No | number, result, next step |
| `trust.amountKept`, `trust.amountReleased`, to the receiver | `amount_kept` | money | P+S | No | money, end, how to explain the payment |
| `ops.customerOpened`, not for the reason `audit` | `record_opened` | security | I | — | date, reason class |
| `risk.informationRequested` | `information_wanted` | service | P→S | No | deadline |
| **Person and relationship** | | | | | |
| `party.phoneChanged` | `phone_changed` | security | S to old and new, E | No | masked number, date |
| `party.relationAdded`, `party.relationEnded` | `relation_changed` | security | P→S | No | party name, kind, state |
| `party.levelChanged` | `level_changed` | service | P | Yes | level, limits |
| `party.statusChanged` | `account_restricted` | security | P+S | No | state, next step |
| `onboarding.reviewNeeded` | `application_review` | service | P→S | Yes | date of the answer |
| `onboarding.completed` | `welcome` | service | P→S | Yes | next step |
| `onboarding.refused` | `application_refused` | service | P→S, E | No | reason class, next step |
| `onboarding.expired` | `application_expired` | service | S | Yes | next step |
| `onboarding.closureRequested` | `closure_requested` | security | P+S, E | No | date, how to stop |
| `onboarding.closureCancelled` | `closure_cancelled` | security | P→S | No | date |
| `onboarding.closed` | `relationship_closed` | service | S, E | No | date, documents |
| `consent.withdrawn`, `consent.expired` | `consent_ended` | service | I | — | purpose, date |
| `consent.termsPublished` | `terms_changed` | service | P, E | No | document, date |
| `consent.privacyRequestReceived` | `privacy_received` | service | P→S | Yes | reference, date of the answer |
| `consent.privacyRequestFinished` | `privacy_done` | service | P, E | Yes | request kind, date |
| `migration.customerSwitched` | `switched` | service | P→S, E | No | date, next step |
| `migration.customerReturned` | `returned` | service | P→S | No | date |
| `reach.windowChanged` | `window_changed` | service | P, E | No | product, date |
| **Limits and movements** | | | | | |
| `pricing.ownLimitChanged` | `limit_raise` | security | P+S | No | money, start date |
| `pricing.limitReached` | `limit_reached` | money | P | Yes | limit, date of reset |
| `movement.completed`, outgoing | `money_sent` | money | P→S | one | money, party name, masked account, reference |
| `movement.completed`, outgoing, with an acting person | `money_sent_for_you` in place of `money_sent`, to the payer | money | P→S | No | money, party name, masked account, name of the acting person, reference |
| `movement.completed` of the type `cash_in` | `cash_in_done` | money | P→S | No | money, outlet, reference |
| `movement.received` | `money_received` | money | P→S | Yes | money, party name, reference |
| `movement.failed` | `payment_failed` | money | P→S | one | money, reason, reference |
| `movement.refused` | `payment_refused` | money | P | one | money, reason, reference |
| `movement.pending` whose notice is due | `payment_pending` | money | P | one | money, expected date, reference |
| `movement.held` | `payment_review` | money | P→S | one | money, reference |
| `movement.awaitingApproval` | `approval_wanted` | money | P→S | one | money, party name, deadline |
| `movement.linked` | `money_returned` | money | P→S | one | money, reference |
| `movement.expired`, `movement.cancelled` | `payment_stopped` | money | P | one | money, reference |
| `movement.mandateChanged` | `mandate_changed` | security | P→S | No | party name, largest amount, rhythm, state, how to end it |
| `movement.completed`, `movement.failed`, `movement.refused`, `movement.pending` of the channel `ussd` | `ussd_result` | money | S | No | money, state, reference |
| `movement.completed` of the type `cash_out` on USSD, to the outlet | `ussd_hand_over` | money | S | No | money, reference |
| `ops.adjustmentPosted` | `correction` | money | P→S | No | money, reason, reference |
| **Wallets and accounts** | | | | | |
| `wallet.opened` | `wallet_opened` | service | P | Yes | product |
| `wallet.statusChanged` | `wallet_status` | security | P→S | No | state, next step |
| `wallet.closed` | `wallet_closed` | service | P→S | No | date |
| `wallet.dormancyNear`, `wallet.becameDormant` | `wallet_dormant` | service | P→S, E | No | date, next step |
| `account.linked`, `account.unlinked` | `account_linked` | security | P→S | No | masked account, state |
| `account.statementReady` | `statement_ready` | service | P, E | Yes | period |
| `account.miniStatementRequested` | `mini_statement` | money | S | No | last entries, money |
| **Transfers and payments** | | | | | |
| `transfer.payeeAdded` | `payee_added` | security | P | No | party name |
| `transfer.requestReceived` | `money_requested` | money | P | Yes | party name, money |
| `transfer.requestAnswered` | `request_answered` | service | P | Yes | party name, answer |
| `transfer.scheduleFailed` | `schedule_failed` | money | P→S | one | money, reason |
| `transfer.schedulePaused` | `schedule_paused` | money | P→S | one | party name, reason |
| `transfer.claimWaiting` | `claim_waiting` | money | S | No | money, party name, deadline |
| `transfer.recallChanged` | `recall_update` | money | P→S | one | money, state, next date |
| `payment.billDue` | `bill_due` | service | P | Yes | biller, money, date |
| `message.Send` by `payments` | `token_ready` | money | P+S | one | token, reference |
| `payment.tokenMissing` | `token_missing` | money | P+S | one | money, reference, next date |
| `payment.autoPayUpcoming` | `autopay_upcoming` | service | P→S | one | biller, money, date |
| `payment.autoPayFailed` | `autopay_failed` | money | P→S | one | biller, reason |
| `payment.programAsked` | `program_asks` | money | P→S | No | money, deadline |
| `payment.programPaid` | `program_paid` | money | P→S | one | money |
| `payment.programRefused` | `program_refused` | money | P→S | one | money, reason |
| `message.Send` by `payments` | `payment_done`, `payment_failed` | money | P→S | one | reference |
| `message.Send` by `payments` | `token_late` | money | P→S | one | reference |
| `message.Send` by `payments` | `debit_confirm`, `debit_coming`, `debit_missing` | money | P→S | No | payee, money, date |
| `message.Send` by `payments` | `debit_executed`, `debit_refused` | money | P→S | one | payee, money, date |
| `message.Send` by `business`, to the payer | `invoice_reminder`, `invoice_changed` | service | P→S | Yes | company, reference, money |
| **Cards** | | | | | |
| `card.issued`, `card.activated` | `card_issued` | security | P→S | No | masked card, state |
| `card.deliveryChanged` | `card_delivery` | service | P | Yes | state, date |
| `card.activationDue`, `card.expiring` | `card_action` | service | P→S | Yes | masked card, date, next step |
| `card.frozen`, `card.unfrozen`, `card.controlsChanged` | `card_state` | security | P→S | No | masked card, state |
| `card.tokenChanged` | `card_token` | security | P+S when new, else P | No | masked card, phone wallet or shop, state, "this was not me" |
| `card.blocked` | `card_blocked` | security | P+S | No | masked card, next step |
| `card.replaced`, `card.cancelled` | `card_replaced` | security | P→S | No | masked card |
| `card.onlineApprovalRequested` | `card_approve` | security | P | No | money, shop, deadline |
| `card.cashGiven` | `cash_given` | money | P→S | one | money |
| `card.cashEnded` | `cash_ended` | money | P→S | one | money, reason |
| `card.paymentRefused` | `card_refused` | money | P | one | money, shop, reason |
| `card.debtBooked` | `card_debt` | money | P+S | No | money, date |
| `card.fraudSuspected` | `card_suspicious` | security | P+S | No | money, shop, how to answer |
| `card.disputeRaised`, `card.disputeChanged` | `card_dispute` | money | P→S | one | state, reference, date |
| **Loans** | | | | | |
| `lending.applicationReceived` | `loan_received` | service | P | Yes | reference, date of the answer |
| `lending.offerMade` | `loan_offer` | service | P | Yes | money, deadline |
| `lending.refused` | `loan_refused` | service | P | Yes | reason, next step |
| `lending.disbursed` | `loan_paid` | money | P→S | one | money, reference |
| `lending.disbursementFailed` | `loan_payout_failed` | money | P→S | one | money, next step |
| `lending.instalmentDue` | `loan_due` | money | P→S | Yes | money, date |
| `lending.overdue` | `loan_overdue` | money | P+S | No | money, date |
| `lending.repaid`, `lending.cancelled` | `loan_ended` | money | P→S | one | money, state, reference |
| `lending.hardshipRequested`, `lending.hardshipDecided` | `hardship_update` | service | P→S, E | No | state, next step, date |
| `lending.restructured` | `loan_changed` | money | P→S, E | No | money, first date |
| `lending.guarantorNotice`, to the guarantor | `guarantor_notice` | money | P+S, E | No | party name, money, date |
| `message.Send` by `lending` | `loan_documents_missing` | service | P→S | Yes | documents |
| `message.Send` by `lending` | `loan_` and the word of the reminder, for example `loan_instalment_due`, `loan_arrears`, `loan_cancellation_return` | money | P→S | No | — |
| **Savings and insurance** | | | | | |
| `savings.goalReached` | `goal_reached` | service | P | Yes | money |
| `savings.ruleSkipped`, `savings.rulePaused` | `saving_skipped` | service | P | Yes | money, reason |
| `savings.interestPosted` | `interest_posted` | service | I | — | money, period |
| `savings.rateChanged` | `rate_changed` | service | P, E | No | rate, date |
| `savings.depositOpened` | `deposit_opened` | money | P | one | money, rate, date |
| `savings.depositMaturing`, `savings.depositMatured` | `deposit_matured` | money | P→S | one | money, date, choice |
| `savings.exitRequested`, `savings.depositClosed` | `deposit_closed` | money | P→S | one | money, state, reference |
| `savings.groupInvited` | `group_invite` | service | P | Yes | party name |
| `savings.groupChanged` | `group_changed` | service | P | Yes | kind |
| `savings.groupContributionDue`, `savings.groupContributionMissed` | `group_due` | money | P→S | Yes | money, date |
| `savings.groupVoteOpened` | `group_vote` | service | P→S | Yes | subject, deadline |
| `savings.groupWithdrawalRequested`, `savings.groupPayoutDecided` | `group_withdrawal` | money | P→S | one | money, party name, state |
| `savings.policyBought`, `savings.policyChanged` | `policy_changed` | service | P, E | No | product, state, date |
| `savings.premiumFailed` | `premium_failed` | money | P+S | No | money, date, consequence |
| `savings.claimChanged` | `claim_update` | service | P | Yes | state |
| **Agents** | | | | | |
| `agent.registered`, `agent.statusChanged` | `outlet_state` | security | P+S | No | state, next step |
| `agent.floatLow` | `float_low` | money | P→S | Yes | money |
| `agent.rebalanceRequested` | `rebalance_wanted` | money | P→S | Yes | outlet, money |
| `agent.commissionPaid` | `commission_paid` | money | P | Yes | money, period |
| `agent.cashHandoverQuestioned`, to customer and outlet | `cash_question` | security | P+S | No | money, outlet, how to answer |
| `agent.cardHandedOut` | `card_handed_out` | security | P→S | No | masked card, outlet |
| `message.Send` by `agents` | `cash_in_done`, `cash_out_done` | money | P→S | one | reference, outlet, outlet name, money; fee for cash in |
| `message.Send` by `agents` | `outlet_receipt` | money | P→S | one | reference, outlet, outlet name, money with the charges |
| `message.Send` by `agents` | `cash_out_paid` | money | P | Yes | reference, money |
| `message.Send` by `agents` | `handover_question`, `handover_disputed`, `handover_decided` | security | P+S | No | reference |
| `message.Send` by `agents` | `agent_service_done`, `agent_service_failed`, `agent_card_done` | money | P→S | one | reference, outlet |
| `message.Send` by `agents` | `rebalance_question`, `rebalance_ended` | service | P→S | Yes | — |
| `message.Send` by `agents` | `shift_difference`, `shift_not_counted` | service | P→S | Yes | — |
| `message.Send` by `agents` | `training_due`, `class_narrows` | service | P→S | No | date |
| **Merchants and companies** | | | | | |
| `merchant.registered`, `merchant.statusChanged` | `shop_state` | security | P+S, E | No | state, next step |
| `merchant.paymentReceived` | `shop_payment` | money | P→S | Yes | money, reference |
| `merchant.refundMade`, to the owner | `shop_refund` | money | P | Yes | money, till, reference |
| `settlement.batchPaid` | `payout_paid` | money | P, E | Yes | money, date |
| `settlement.batchFailed` | `payout_failed` | money | P+S | No | money, next step |
| `settlement.payoutAccountChanged` | `payout_account` | security | P+S, E | No | masked account, first day of use |
| `business.userInvited` | `business_invite` | service | P→S, E | No | company, role, deadline |
| `business.userRemoved`, `business.accountClosed` | `business_ended` | security | P, E | No | company, date |
| `business.changeRequested`, `business.changeApplied` | `business_change` | security | P, E | No | kind, state, date |
| `business.approvalNeeded` | `business_approval` | money | P, E | one | number, money, deadline |
| `business.orderDecided` | `order_decided` | money | P, E | one | number, result |
| `business.bulkChecked`, `business.bulkFinished` | `bulk_done` | service | P, E | Yes | number, money, errors |
| `business.supplierChanged` | `supplier_changed` | security | P, E | No | party name, first day of use |
| `business.invoicePaid` | `invoice_paid` | money | P, E | Yes | number, money |
| `business.positionWarning` | `position_warning` | service | P, E | Yes | money, date |
| **Partners and offers** | | | | | |
| `market.accessRemoved` | `partner_removed` | security | P | No | partner, date |
| `market.miniAppRemoved` | `mini_app_removed` | service | P | Yes | name, date |
| `market.benefitGranted`, `market.referralCompleted` | `benefit_granted` | offers | P | Yes | offer, benefit |
| `market.pointsEarned`, `market.pointsExpiring` | `points` | offers | P | Yes | number, date |
| **Help and insight** | | | | | |
| `support.complaintReceived` | `complaint_received` | service | P→S | Yes | reference, date of answer |
| `support.complaintDelayed` | `complaint_delayed` | service | P→S, E | No | reference, new date, reason |
| `support.complaintAnswered`, `support.complaintEscalated` | `complaint_answered` | service | P, E | Yes | reference, state |
| `support.disputeOpened` | `dispute_opened` | money | P→S | one | money, reference, date of answer |
| `support.disputeDecided` | `dispute_decided` | money | P→S | one | money, result, reference |
| `support.conversationReplied` | `support_reply` | service | P | Yes | — |
| `support.callbackMissed` | `callback_missed` | service | P→S | Yes | next time |
| `support.noticeOver`, to those who asked | `notice_over` | service | P | Yes | service |
| `insight.balanceWarning` | `balance_warning` | service | P | Yes | money, date |
| `insight.budgetReached` | `budget_reached` | service | P | Yes | category, share |
| `insight.priceIncreased` | `price_increased` | service | P | Yes | party name, old and new money |
| `config.maintenanceAnnounced` | `maintenance` | service | P | Yes | start, end |
