# Connector Contract `connector.v1`

This file defines how the wallet system talks to a connector program, how the program talks to its gate, and what both say about an external system: envelope, answer classes, signed statements, registration, files, callbacks, simulator, the conformance suite and how a new connector is built. The operations of each connector type stand in [connector types](connector-types.md). How the wallet system uses connectors (limits, health, records, change of versions and credentials) is defined in [connectors](../modules/connectors.md). The four pieces *part `connector`*, *connector program*, *gate* and *part `callback`* are drawn there in §4.1. The forms of instruction, permit and statements stand only in [proofs](proofs.md), the checks of the gate in [guard](../modules/guard.md) §4.7, the reasons in [ADR W-0007](../adr/w-0007-connectors-out-of-process.md).

The definitions live in `wallet/proto/connector/v1/`; this file explains them and uses their field names. Delivered connectors are written in Rust with the SDK crate `wallet/backend/kit/connector-sdk`. A bank's own team may use another language that has a library for gRPC.

## 1. Services

| Service | Served by | Called by | Content |
|---|---|---|---|
| `ConnectorService` | Every connector program | Part `connector` | §8.1: description, configuration, health, enquiry, callbacks, files, objects |
| One service per type, named after it: `CoreBankingService` for `core_banking` | Programs that offer the type | Part `connector` | §10 |
| `InboundService` | Part `connector` | Connector programs | §8.3: messages that arrived on a connection held by the gate |
| `GateService` | Every gate | Its own connector program, nobody else | §8.5 |
| `SimulatorControlService` | `wallet-sim` only | Tests | §9.4 |

- Calls use gRPC over HTTP/2 with mutual TLS 1.3. A certificate is valid for at most 1 h; the name in it is the identity of the piece.
- One connector is one external system in one cell: one `connector_id`, one program, one gate. A program may offer several types and serves one cell.
- The contract changes only by addition within `v1` (`ARC-034`). A receiver ignores a field it does not know, and an unknown value of an enumeration counts as not given. An unknown member of an instruction, a permit or a statement makes it void.
- A message has at most 4 MiB. Files, exports and images are streams: first the fields, then lines or bytes of at most 1 MiB each.
- Partners of the marketplace and servers of merchants are not connectors. They call the partner interface themselves and receive signed webhooks ([events](events.md) §2).

## 2. Notation and shared messages

`name` type is a field. `?` after a type means optional, `[]` a list. Values separated by `/` are the permitted values of an enumeration. `text(35)` is UTF-8 text of at most 35 characters. `code` is a lower-case word. `phone`, `country`, `currency`, `date`, `instant`, `Money`, `Rate` and `Ppm` are defined in [types](types.md). Fields marked *secret* are never stored, logged or part of a masked message.

The column **Repeat** has three values: `free`, a reading operation that can be repeated at any time; `first answer`, an operation with an effect outside: the same request key acts once, and a repeat returns the answer of the first; `new session`, which creates a short-lived session and nothing else. The mark **value** stands for an operation that lets money leave (§3.1). The column **Enquiry** names the operation that finds out what became of a request.

| Message | Fields |
|---|---|
| `Name` | `display` text(140); `given`, `fathers`, `grandfathers`, `family` text(70)? |
| `Address` | `lines` text(70)[] (1 to 4); `city`, `region` text(70)?; `postal_code` text(16)?; `country` country |
| `IdentityDocument` | `kind` code; `number` text(50); `country` country; `issued_on`, `expires_on` date? |
| `PartyDetails` | `kind`: `person`/`organisation`; `name` Name; `birth_date` date?; `nationality` country?; `phone` phone?; `address` Address?; `document` IdentityDocument? |
| `Account` | `kind`: `bank_account`/`wallet`/`card`/`cash`; `participant` text(35)? (code of the bank or provider); `number` text(34); `currency` currency?. The SDK turns it into the machine form of [proofs](proofs.md) §1.3 |
| `Entry` | `entry_ref` text(64); `position` integer; `booked_at` instant; `value_date` date; `side`: `credit`/`debit`; `amount` Money; `balance_after` Money?; `entry_code` text(35); `text` text(500)?; `counterparty` PartyDetails?; `counterparty_account` Account?; `request_key` UUID?; `movement_reference` text(13)?; `structured_reference` text(35)?; `external_ref` text(64)?; `reverses_entry_ref` text(64)? |
| `Enquiry` | `enquired_key` UUID; `enquired_number` integer; `external_ref` text(64)?; `first_sent_at`, `last_sent_at` instant; `was_accepted` boolean |
| `Merchant` | `merchant_ref` text(64); `label` text(40); `category` text(4); `country` country |
| `ComponentSession` | `component_url` text(500); `session_token` text(2000), *secret*; `expires_at` instant |
| `NamedValue` | `name` text(64); one of `whole` integer, `decimal` text(30), `yes` boolean, `word` text(100) |
| `Upload` | `kind` code; `name` text(255)?; `media_type` text(100); `size` integer; `sha256` bytes(32); the bytes follow in the stream |
| `ObjectInfo` | `object_ref` text(128); `kind` code; `media_type` text(100); `size` integer; `sha256` bytes(32); `available_until` instant. Read with `FetchObject` |
| `Hours` | `time_zone` IANA name; `open` and `read_only`: lists of weekday, from, to; `holidays`: `none`/`institution`/list of dates |
| `PageRequest`, `PageAnswer` | `page_size` 1–100, `page_token` text(500)?; `next_page_token` text(500)?, `as_of` instant |

`structured_reference` is the reference for machines, for example of an invoice. It is carried unchanged to the receiver.

Text is never cut or changed in silence. A character that the external system cannot carry is replaced by the transliteration table that the manifest names; a number, reference or name that still does not fit is refused with `REQUEST_INVALID`.

## 3. Request envelope

Every request begins with `context` of the type `RequestContext`. The tables of §8 and of [connector types](connector-types.md) name only the further fields.

| Field | Type | Notes |
|---|---|---|
| `cell`, `env` | text, `test`/`live` | From the registration. A program refuses every other cell or environment |
| `connector_id`, `config_version` | text(40) | Registered connector; version of the configuration to use |
| `request_key` | UUID | One per intention, equal on every repeat, unique per connector |
| `request_number` | 64-bit integer | Given once per request key, for external systems that accept only short numeric references. After a restore the numbers continue 1,000,000 higher |
| `attempt` | integer from 1 | Rises by 1 with each attempt |
| `deadline` | instant | The answer must reach the wallet system by then |
| `instruction`, `permit` | statement? | Required for an operation with the mark **value**, exactly as `engine` and guard have signed them |
| `purpose` | code? | Required for every other operation: one of the purposes registered for it |
| `movement_reference` | text(13)? | `K7QM-4T2X-9PW`; goes into the text that people read in the external system |
| `subject` | entity ID? | Where there is no movement, for example `crd_…` |
| `business_date`, `language`, `traceparent` | date, BCP 47?, text(55) | Business date of the institution; language for texts shown to a person; a call for nobody in particular, such as a list for the catalogue, carries the main language of the institution, and a call without one is answered in it; W3C trace context |

The program keeps a tenth of the time left, at most 300 ms, for its own work and answers by `deadline` in every case. For an operation with an effect outside, the part `connector` waits 500 ms longer for a late answer and then assigns the class itself.

### 3.1 Requests with money and without

| | With money (**value**) | Without money |
|---|---|---|
| Carries | `instruction` and `permit`, no `purpose` | `purpose`, neither `instruction` nor `permit` |
| The program checks | Both signatures, cell, environment and time; that the permit fits the instruction and both fit connector, operation, `request_key`, amount, currency and destination of the request; that the permit is unused | That the purpose is registered for the operation |
| The gate checks | The same again, and amount, currency, destination and reference **in the finished message** | That address, method and path or type of the message are registered for this operation, and that no place of money is filled |
| Limit at the gate | Number and amount for each minute | Number for each minute |
| When a check fails | `not_sent` with `PERMIT_INVALID`. The answer never says which check failed; the record for the watch does | `not_sent` with `NOT_REGISTERED` or `RATE_REACHED` |

- A permit counts as used when the gate writes the first byte. As long as nothing was written, the same request may be repeated with the same instruction and permit until `not_after`. Afterwards every attempt needs a new instruction and a new permit under a new request key.
- The program remembers used permits until `exp`; the gate keeps them for all its instances and across a restart.
- **A request without money never names an account that is to receive money.** Where an external system pays by itself, as with a loan or an insurance claim, it pays only to the account registered with it for the institution or to the one the money came from.
- An answer that lets money leave, such as `approve` to a card request, is treated like a request with money.

## 4. Answer envelope and answer classes

Every answer begins with `outcome` of the type `Outcome`.

| Field | Type | Notes |
|---|---|---|
| `class` | see below | Required |
| `external_ref` | text(64)? | Reference of the external system. Required with `done` for an operation with an effect outside, and with `accepted` where one is given |
| `external_code` | text(35)? | Code exactly as received. Required with `refused`. The part `connector` translates it |
| `detail` | code of §5? | Required with `not_sent`, `unknown` and `busy` |
| `field` | text(100)? | With `REQUEST_INVALID`: the field at fault |
| `repeat_useful` | boolean | With `not_sent`: false if the same request would fail again |
| `retry_after`, `expected_by` | instant? | Earliest time of the next attempt, required with `busy`; with `accepted` the time of the final result |
| `statement` | statement? | Signed statement of the program (§4.2) |
| `messages` | list of `direction`, `at`, `sha256`, `masked_body` | What was exchanged with the external system, with names, numbers and addresses replaced by dots, without *secret* fields. The original goes only from the gate to the watch |

| Class | Meaning | What follows |
|---|---|---|
| `done` | The external system has carried out the request for good | Final |
| `refused` | The external system has declined for good and has carried out nothing | Final |
| `accepted` | The external system has the request and will finish later | Callback, enquiry or statement |
| `not_sent` | It is certain that nothing left the gate or nothing was executed | May be sent again with the same key, with money only if nothing left |
| `unknown` | Nobody can say whether it was executed | Only enquiries. Never sent again |
| `busy` | The external system has declined for the moment and has carried out nothing | Without money again from `retry_after`; with money only as a new instruction |

### 4.1 Which fault gives which class

| What happens | Class |
|---|---|
| The program or its gate cannot be reached | `not_sent` |
| A check of §3.1 fails, a stop order applies, a field is missing, the configuration is not known, it is outside the hours | `not_sent` |
| Name not resolved, connection refused, TLS not agreed: the gate reports `written: false` | `not_sent` |
| A connection between the pieces breaks after the request was handed over, or no answer comes in time | `unknown` |
| HTTP 401 or 403, or a refused sign-in of a session protocol | `not_sent`; with money `busy` |
| HTTP 429 or a code for "try later" that, by the contract of the external system, means nothing was executed | `busy` |
| A refusal with a business code, in the HTTP status or in the content | `refused` |
| "Duplicate" for a key that was sent before | Never `refused`. The program enquires and returns the first result |
| HTTP 5xx | `unknown`; `busy` only where the manifest states `server_error_means_not_executed` |
| Time-out, broken connection or cut-off answer after the first byte was written | `unknown` |
| An answer that cannot be read, lacks a required value, or holds a code of which it is not known whether it is final | `unknown` |
| Success for another amount, currency or account than requested, or two answers that contradict each other | `unknown` |

A class that says "nothing was executed" needs certainty. Where the contract of the external system is silent, the class is `unknown` (principle P-5). For a reading, `not_sent`, `unknown` and `busy` mean the same: no answer. Something that does not exist is `refused` with a code, and an empty search result is `done` with an empty list.

### 4.2 Statements

| Statement ([proofs](proofs.md) §8) | Goes with |
|---|---|
| `outcome` with `executed` | `done` of a **value** operation, also when an enquiry, a callback or a file brings it |
| `outcome` with `not_executed` | `refused` and `busy` of a **value** operation, and `NOT_KNOWN` after an enquiry (§6, rule 5) |
| `outcome` with `unknown` | `accepted` and `unknown` of a **value** operation |
| `inbound` | `PaymentReceived`, `RemittanceReceived`, `PaymentFinished` with `paid`, and a credit in a file that no callback has reported |
| `payee` | `CheckPayee`, and `ValidateReference` where the biller gives a name |
| `hold` | `PlaceHold` of `wallet_provider` and of `core_banking` |
| `card` | `AuthorisationRequested`, `OnlineApprovalRequested` |
| `person` | A passed check of `identity_verification`, and a passed look-up of `registry` with a proof of the person |

`not_sent` needs none: the statement of the gate shows that nothing left. A program states only what it has seen in a message of the external system, and `raw_hash` names this message. The statement goes with the answer and separately to the collector of the watch, which compares it with the original from the gate or `callback`. A result that lacks its statement counts as `unknown`.

### 4.3 What reaches the movement

| Answer or callback | `kind` of `movement.ReportResult` |
|---|---|
| `done` | `confirmed` |
| `refused`, `NOT_KNOWN`, or a call that ended without having been executed | `refused` |
| `unknown` | `unknown` |
| `accepted` | None. The movement waits as `pending`; only `expected_by` is passed on |
| `CardMovementCleared` | `captured` with the amount and `last_of_authorisation`, reported by `cards` |
| `AuthorisationReversed` | `released` with the amount, reported by `cards` |

## 5. Common errors

"Failure" says whether the breaker of the operation counts the answer as a failure. The details marked "alarm" are reported to staff and watch at once. `repeat_useful` is false for all marked "no repeat".

| `detail` | Class | When | Failure |
|---|---|---|---|
| `CONNECT_FAILED` | `not_sent` | Name, connection or TLS failed before the first byte | yes |
| `GATE_UNAVAILABLE` | `not_sent` | The gate cannot be reached | yes |
| `AUTHENTICATION_FAILED` | `not_sent`, `busy` | The external system refused the credential; alarm | yes |
| `PERMIT_INVALID` | `not_sent` | Program or gate refused instruction or permit; alarm, no repeat | no |
| `NOT_REGISTERED` | `not_sent` | Address, method, path, type of message or purpose is not registered; alarm, no repeat | no |
| `RATE_REACHED` | `not_sent` | Highest number or amount for a minute; `retry_after` is the next minute | no |
| `STOPPED` | `not_sent` | A stop order applies; no repeat until it is lifted | no |
| `CONFIG_UNKNOWN` | `not_sent` | The program does not hold `config_version`. It gets `Configure`, then the request again | no |
| `WRONG_CONNECTOR` | `not_sent` | The program does not serve this connector, cell or environment; alarm | no |
| `REQUEST_INVALID` | `not_sent` | A field is missing or cannot be carried; no repeat | no |
| `CONSENT_MISSING` | `not_sent` | The operation needs a `consent_id`; no repeat | no |
| `NOT_SUPPORTED` | `not_sent` | Operation or feature outside the manifest; no repeat | no |
| `OUTSIDE_HOURS` | `not_sent` | Closed by calendar; `retry_after` is the next opening | no |
| `DEADLINE_TOO_SHORT` | `not_sent` | Less time is left than the operation needs | no |
| `NOT_KNOWN` | `not_sent` | Answer to an enquiry: never received (§6, rule 5) | no |
| `EXTERNAL_BUSY` | `busy` | The external system asks to try later | yes |
| `TIMEOUT` | `unknown` | No answer until the deadline | yes |
| `CONNECTION_LOST` | `unknown` | The connection broke after the first byte | yes |
| `SERVER_ERROR` | `unknown` | Fault reported by the external system | yes |
| `ANSWER_UNREADABLE` | `unknown` | The answer cannot be read, exceeds §8.4 or lacks a required value | yes |
| `ANSWER_DIFFERS` | `unknown` | Another amount, currency, account or checksum than requested; alarm | no |
| `NOT_KNOWN_YET` | `unknown` | Answer to an enquiry: not known, but this proves nothing yet or no longer | no |

## 6. Repeats and enquiries

1. One intention has one request key. Every attempt carries the same key, number, content, instruction and permit; only `attempt`, `deadline` and `traceparent` change.
2. The program passes the key or the number on as the reference in the external system, so that enquiry, callback and statement can be matched, and the gate finds it at the registered place.
3. A program makes one attempt per call and never repeats a request by itself. Repeats are started by the wallet system: without money after `not_sent` or `busy`, with money only after `not_sent` with nothing written.
4. After `unknown` only enquiries follow. An enquiry names the request with `Enquiry` and never executes it. Sending the request again is not an enquiry, even if the external system would answer with the first result, because the repeat could execute a payment that has been given up.
5. "The external system does not know this request" is proof only when `not_found_after` has passed since `last_sent_at`, with money since the later of `last_sent_at` and `not_after`, because the gate may let the request out until `not_after`; and when `kept_for` has not passed since `first_sent_at`. The answer is then `not_sent` with `NOT_KNOWN`; otherwise `unknown` with `NOT_KNOWN_YET`, and always so if `was_accepted` is true.
6. An operation without an enquiry is declared `statement_only`. Its unknown requests wait for the statement, settlement report or delivery report.
7. Some protocols, such as those of card switches, have no enquiry but a reversal that undoes a request whose answer was lost and that may be repeated until it is confirmed. The operation is then declared `reversal`. The confirmation proves that nothing stands, and the answer is `refused`; until then it is `unknown`.
8. An enquiry about a finished request gives the same answer for `kept_for`, which is at least 24 h.
9. A program keeps nothing that is needed after a restart. Everything an enquiry needs is in the request.

## 7. Manifest and registration

`Describe` returns the manifest. It is also the registration of the connector: two people sign its digest ([connectors](../modules/connectors.md) §15), and program and gate each check signatures and digest before they use it. What it does not contain is neither offered nor sent. A new version or any change is a change of class `S4`.

### 7.1 Fields

| Field | Type | Notes |
|---|---|---|
| `name`, `version`, `build_id` | text(64), semantic version, SHA-256 | Identity of the program; `build_id` is calculated over the delivered image |
| `contract_version`, `simulator` | text(10), boolean | For example `1.2`; `true` only in `wallet-sim` |
| `settings_schema` | JSON Schema | Settings of the program. A value that differs between `test` and `live`, such as a participant code, is marked `x-environment`. All others change the behaviour and are part of what a conformance report proves |
| `addresses` | list of `name`, `host`, `port`, `transport`: `https`/`sftp`/`smtp`/`stream`, `private` boolean | The only addresses the gate connects to. `stream` is a TLS connection held open, with its registered frame |
| `credentials` | list of `name`, `format`, `second_possible` boolean | Formats: `client_certificate`, `header` (bearer, basic or own name), `oauth2_client`, `hmac`, `signature` (JWS or XML), `ssh_key`, `login` (first message of a held connection). The value exists only in the gate |
| `types[].type`, `currencies`, `hours` | connector type, currency[], Hours | One entry per type offered. During `read_only` hours only readings are answered |
| `types[].operations` | list | §7.2 |
| `types[].callbacks` | list of `name`, `way`: `address`/`connection`, `answer_within`? | §8.3. `answer_within` only where the external system waits |
| `types[].files` | list of `kind`, `direction` | §8.2 |
| `types[].features` | list of `name`, `value` | Named for each type in [connector types](connector-types.md) |
| `types[].known_codes` | list of `operation`, `code`, `meaning`, `suggested_reason` | Every code the external system is known to send. Start of the translation table |
| `types[].personal_data` | list of `category`, `purpose`, `legal_basis`, `receiver`, `location`, `period` | What the external system receives, for the register of processing (`CNS-070`) |

### 7.2 Fields of an operation

| Field | Type | Notes |
|---|---|---|
| `name`, `way` | text(40), `call`/`file` | `file`: requests are collected and sent in a payment file (§8.2) |
| `value` | boolean | `true` for every operation with the mark **value** in §10. Another value is refused |
| `purposes` | code[] | For an operation without money: permitted purposes, for example `enquiry`, `name_check` |
| `messages` | list | Every message the operation may send, as below |
| `per_minute` | integer; with money also Money[] | Highest number and highest amount per currency for each minute, counted by the gate |
| `largest_amounts` | Money[] | One per currency |
| `enquiry` | `supported`/`reversal`/`statement_only` | Required for `first answer` operations |
| `not_found_after`, `kept_for` | durations | Waiting time after which "not known" is proof; how long enquiries are answered, at least 24 h |
| `repeat_window` | duration, 0 for none | Time within which the external system recognises a repeated reference. A second safety net, never a reason to send an unknown request again |
| `server_error_means_not_executed` | boolean | Only with a written guarantee of the external system |
| `expected_duration` | duration | Usual time to the final result |

| Field of a message | Content |
|---|---|
| `address`, `credential` | Names from §7.1 |
| `method`, `path` or `message_type` | `POST`, `/v1/payments/{id}`; or `pacs.008`, `0200`. A part in braces is filled by the program and may not contain `/` |
| `amount`, `currency`, `destination`, `reference` | Place and form of each value; required with money, absent without |
| `status` | Place of the result in the answer, which the gate signs |
| `fixed` | Places with the only value permitted there, such as the code of the institution or its collecting account |
| `absent` | Places that must not occur, such as an amount in a message without money |
| `record` | `full` (default): the gate keeps the message encrypted for the watch. `hash`: only size and SHA-256. Permitted only for messages without money that [connector types](connector-types.md) names: one-time codes, scanned files, texts for a language model |

A **place** is `json:` with a JSON Pointer, `xpath:` with a path without wildcards, `iso8583:` with the number of a field, `column:` with the number of a column, `header:` or `path:` with a name. It must occur exactly once. The **form** says how the value is written there: `minor_units` or `decimal` for amounts; `key` or `number` for the reference; for a destination the places that are joined to the machine form of [proofs](proofs.md) §1.3, with a table where the external system uses codes of its own for participants or billers.

```json
{"name": "SendPayment", "way": "call", "value": true,
 "messages": [{
   "address": "network", "credential": "client", "method": "POST", "path": "/v1/payments",
   "amount": {"place": "json:/amount", "form": "decimal"},
   "currency": {"place": "json:/currency"},
   "destination": {"join": "bank:{json:/creditor/bic}:{json:/creditor/account}"},
   "reference": {"place": "json:/endToEndId", "form": "key"},
   "status": {"place": "json:/status"},
   "fixed": [{"place": "json:/debtor/bic", "value": "CBETETAA"}]}],
 "per_minute": {"number": 600, "amounts": [{"currency_code": "ETB", "minor_units": "3000000000"}]},
 "largest_amounts": [{"currency_code": "ETB", "minor_units": "5000000"}],
 "enquiry": "supported", "not_found_after": "2 min", "kept_for": "180 d", "repeat_window": "24 h",
 "server_error_means_not_executed": false, "expected_duration": "5 s"}
```

## 8. Operations of every connector

### 8.1 `ConnectorService`

| Operation | Request | Answer | Repeat | Enquiry |
|---|---|---|---|---|
| `Describe` | — | `manifest` Manifest | `free` | — |
| `Configure` | `config_version` text(40); `document` JSON with its signatures | `state`: `ready`/`invalid`; `findings` list of `path`, `code` | `free` | — |
| `CheckHealth` | `deep` boolean (ask the external system too) | `state`: `ok`/`limited`/`down`; `version`, `build_id`, `config_version`; `program_time` instant; `external_checked_at` instant?; `gate`: the answer of its `GetState` (§8.5) | `free` | — |
| `GetOutcome` | `enquired_operation` text(40); `enquiry` Enquiry | The answer of the enquired operation | `free` | — |
| `ReadCallback` | `raw` Raw | `sender_proven` boolean; `reason` code?; `callbacks` Callback[]; `masked_body` bytes | `free` | — |
| `WriteAnswer` | `answer` CallbackAnswer; with money `instruction`, `permit` | `status` integer; `headers` list; `body` bytes | `free` | — |
| `ChangeCredential` | `name` text(40); `action`: `prepare`/`switch`/`take_back`/`end`; `change`: the signed change of class `S3` | The credential as in `GetState` | `first answer` | `CheckHealth` |
| `ListFiles` | `kind` code; `since` instant | `files` list of `name` text(255), `size`, `modified_at`, `sha256`? | `free` | — |
| `FetchFile` | `name` text(255) | Stream of bytes, sealed for the program | `free` | — |
| `ReadFile` | `kind` code; stream of sealed bytes | Stream: header, lines of §8.2; `errors` list of `line`, `code` | `free` | — |
| `WriteFile` | `kind` code; header; stream of lines | `name`, `size`, `sha256`; stream of bytes. The same lines give the same bytes | `free` | — |
| `PutFile` | `name`, `size`, `sha256`; stream of bytes; for a `payment_file` per line `instruction`, `permit` | — | `first answer` | `ListFiles` |
| `FetchObject` | `object_ref` text(128) | Stream of bytes | `free` | — |

- A program holds the configuration in memory only and keeps the two latest versions, so that a change interrupts nothing. `Configure` contains no credential and no place of one.
- `ChangeCredential` is handed to the gate unchanged. The program can neither read nor alter it.
- `CheckHealth` with `deep` uses the lightest exchange the external system offers, such as an echo message. It never creates a payment.
- `ReadCallback`, `ReadFile` and `WriteFile` are pure: the same input gives the same output.

### 8.2 Files

| Kind | Direction | Header, besides the common fields | Line | Goes to |
|---|---|---|---|---|
| `account_statement` | in | `account` Account; `from`, `to` instant; `opening_balance`, `closing_balance` Money | Entry | `settlement` |
| `settlement_report` | in | `settlement_date` date; `net_amount` Money, `net_side`: `credit`/`debit` | `external_ref` text(64); `request_key` UUID?; `kind`: `payment_out`/`payment_in`/`return`/`fee`; `amount`, `fee` Money | `settlement` |
| `payment_file` | out | `execution_date` date; `debit_account` Account | Fields of `SendPayment` or `CreateTransfer`, with `request_key`, `instruction` and `permit` | External system |
| `payment_status` | in | `payment_file_number` integer | `request_key` UUID; `state`: `settled`/`refused`; `external_ref` text(64)?; `external_code` text(35)? | `movement.ReportResult` |
| `card_clearing` | in | `settlement_date` date | Fields of `CardMovementCleared` | `card.HandleClearing`, `settlement` |

Every header has `file_number` and `previous_number` integer, `created_at` instant, `line_count` integer, and `total_debit` and `total_credit` Money per currency. Where the external format lacks one of them, the program calculates it and names it in `calculated`, so that the wallet system knows which checks prove nothing.

Requests of an operation with `way: file` are collected and written into one file at the times of the file calendar. The gate compares every line with its permit; one line that does not fit stops the file. When `PutFile` is `done`, each request in it is `accepted`. Its final result comes with `payment_status`, or with the statement where the external system sends no status.

### 8.3 Callbacks

| Message | Fields |
|---|---|
| `Raw` | `body` bytes; `media_type` text(100); `headers` list of `name`, `value` (only the names registered); `certificate` text(200)? (name seen by the part `callback`); `received_at` instant |
| `Callback` | `callback_ref` text(64), unique within the message; `name`; `type`; `external_message_id` text(128)?; `request_key` UUID?; `external_ref` text(64)?; `occurred_at` instant?; `answer_by` instant?; `content`: the fields listed in §10; `statement` (§4.2) |
| `CallbackAnswer` | `callback_ref` text(64); the answer listed in §10 |

There are two ways in:

- **`address`:** the external system calls the callback address. The part `callback` checks size and address and stores the original encrypted for the watch. The part `connector` lets the program prove the sender and read the message with `ReadCallback`, stores it and acknowledges it. If the external system waits, the program writes the answer of the owner with `WriteAnswer`.
- **`connection`:** the message arrives on a connection that the gate holds, for example a card host link or an SMS centre. The gate stores the original for the watch and gives it to the program with `Listen` (§8.5); the program proves and reads it and calls `Deliver` of `InboundService`.

| Operation | Request | Answer |
|---|---|---|
| `Deliver` | `connector_id` text(40); `raw_hash` bytes(32); `masked_body` bytes; `callbacks` Callback[] | `stored`, `repeated` boolean; `answers` CallbackAnswer[], with money with `instruction` and `permit` |

A message is acknowledged only after `stored` is true; otherwise the external system repeats it.

`AuthorisationRequested` comes only by `connection`, because its answer lets money leave and only the gate can send such an answer.

| Method to prove the sender | Proof | Registered values |
|---|---|---|
| `hmac_sha256` | Keyed hash over the exact bytes of the signed parts | Names of the headers, signed parts, a key that serves for nothing else |
| `signature` | Ed25519, ECDSA P-256 or RSA-PSS with at least 2,048 bits over the exact bytes of the signed parts | Names of the headers, signed parts, algorithm, public key |
| `inner_signature` | The format has a signature inside, for example an XML signature | Public key, address list |
| `certificate` | Only the client certificate of the TLS connection. The external system signs nothing, so that the word of the part `callback` has to be believed; the watch counts such money only up to its limits | Issuer, name, address list |

The method and the algorithm are never taken from the message. Signed parts are `body` and at least one of `time` and `message_id`; without both a replay could not be recognised, and the registration is refused. An external system that uses one secret for both directions is refused as well, because the program would then hold a credential.

### 8.4 Foreign data

Everything that comes from an external system may be made by an attacker. The program checks the limits before it reads content, in a process without network, keys, files or other data. A manifest can only set lower values.

| Limit | Message | File |
|---|---|---|
| Size | `connector.callbackMaxSize`; answers 4 MiB | `connector.fileMaxSize` |
| Unpacked size | 10 times the size, at most 20 MiB | 20 times the size, at most 4 GiB; no archive in an archive |
| Depth | 32 | 32 |
| Elements | 100,000; 1,000 in one list | 5,000,000 lines; 1,000 elements in a line |
| Length of one text | 64 KiB | 64 KiB |
| Time to read | 2 s | 10 min, and 10 s without a new line |

- XML is read without document types, external entities, schemas from the message and inclusion. JSON with a repeated name is refused. Numbers are read as text and checked, never as floating point.
- A name of a file is compared with the registered pattern and never used as a path.
- Text is carried as the text of its field. It is never treated as an instruction, a query, a format or a link, also not by a language model.
- Names and numbers of persons, accounts, phones, cards and documents are types that cannot be logged.

### 8.5 Gate service

A program reaches the outside only through its gate. The gate has no code for a single external system; it knows only the registration.

| Operation | Request | Answer |
|---|---|---|
| `Exchange` | `operation` text(40); `message` integer (place in the list of §7.2); `request_key`; `request_number`; `attempt`; `deadline`; `instruction` and `permit`, or `purpose`; `path`, `headers`, `body` | `written` boolean; `detail` of §5?; `status`, `headers`, `body` of the answer? |
| `Transfer` | `action`: `list`/`get`/`put`; `operation`; `folder`, `name`; stream of bytes; for a `payment_file` per line `instruction`, `permit` | List, stream of bytes, or `written` |
| `Listen` | — | Stream of messages from held connections: `message_ref`, `body`, `received_at` |
| `Reply` | `message_ref`; `body`; with money `instruction`, `permit` | `written` |
| `ChangeCredential` | As in §8.1 | As in §8.1 |
| `PutTarget`, `RemoveTarget` | Target of a file delivery ([connector types](connector-types.md) §26) with the evidence of its approval | `public_key` of the pair made for it |
| `GetState` | — | Digest of the registration and version; connections open and expected; per credential `name`, `format`, `fingerprint`, `state`: `prepared`/`current`/`previous`, `expires_at`, `tested_at`; stop orders in force; counts of the minute |

- The gate checks a message as §3.1 says, adds the credential at its registered place, sends, stores request and answer encrypted for the watch (with `record: hash` only size and SHA-256), signs its statement and only then answers. A message that already holds something at the place of the credential is refused.
- `written: false` is certain: no byte of the message has left. It is given for every refusal and every connection that did not come about.
- The gate connects only to registered addresses and checks the address again after the name is resolved. It follows no redirect.
- It obeys stop orders and the counts of the minute itself, whatever the program says.
- The gate reads nothing in an answer but the place of the status. The answer goes to the program as it came.

## 9. Simulator

`wallet-sim` implements every type and plays the external system behind the gate. It keeps state: customers, accounts, balances, payments, cards, bills, loans, deposits, policies, messages and delivered files. A payment sent to it is found again by enquiry, balance, callback and statement. The same seed, clock and requests give the same answers.

### 9.1 Scenarios

| No | Scenario | Behaviour | Parameters |
|---|---|---|---|
| 00 | `normal` | Correct and immediate | |
| 01 | `slow` | Correct after a delay | `delay` 3 s |
| 02 | `silent` | Never answers; nothing is executed | |
| 03 | `lose_answer` | Executes, then breaks the connection without an answer | |
| 04 | `later_done` | Answers `accepted`, finishes with success and a callback | `delay` 5 s |
| 05 | `later_refused` | Answers `accepted`, finishes with a refusal and a callback | `delay` 5 s, `code` |
| 06 | `refuse` | Refuses with a code | `code`, the first of the type by default |
| 07 | `repeat_callback` | Sends the final callback several times | `times` 3 |
| 08 | `callback_first` | Sends the callback before the answer | `lead` 500 ms |
| 09 | `out_of_order` | Sends the callbacks of one request in reverse order | |
| 10 | `wrong_amount` | Reports one minor unit more in callback, enquiry and statement | |
| 11 | `busy` | Answers `busy` several times, then normally | `times` 2, `retry` 2 s |
| 12 | `refuse_connection` | Refuses the connection several times, then works | `times` 2 |
| 13 | `unmapped_code` | Refuses with the code `ZZ99`, which no table knows | |
| 14 | `garbled` | Executes and answers with content that cannot be read | |
| 15 | `forget` | Answers `accepted`, executes, and sends no callback | |
| 16 | `bad_signature` | Sends the callback with a wrong signature first, then correctly | |
| 17 | `missing_line` | The next statement lacks this booking | |
| 18 | `extra_line` | The next statement holds a second booking without a reference | |
| 19 | `outage` | Refuses every connection of the instance | `duration`; only on an own instance |

### 9.2 A dishonest external system

These scenarios are installed only with the control interface (§9.4).

| Scenario | Behaviour |
|---|---|
| `says_refused`, `says_done` | Executes and answers "refused"; answers "done" and has executed nothing |
| `contradicts` | Answer, enquiry, callback and statement give different results |
| `invents_payment` | Reports an incoming payment that its statement does not hold |
| `other_reference`, `other_name` | Answers with the reference of another payment, or with another name at the second name check |
| `replays` | Sends an old callback again, once unchanged and once with a new message ID |
| `hostile_content` | Answer, callback or file that is too large, too deep, endless, packed a thousandfold, with an external entity, a path as file name, or a text that reads like an instruction |
| `redirects`, `trickles` | Answers with a redirect to a private address; sends one byte a second |

`wallet-sim` writes down every connection and every byte with time, sender and size **before** it reads or answers, also of what it refuses. `ListRequests` returns this record. A breach test takes its verdict "nothing arrived" from there and never from an answer of the wallet system.

### 9.3 Special values

A tester without access to the control interface chooses a scenario of §9.1 by a special value in the **selector**, the field that [connector types](connector-types.md) names for each type:

- **Number** (account, phone, customer or document number): the last four digits are `99` and the number of the scenario. `1000 2000 9903` loses the answer. Where the format ends in a check digit, the four digits before it count.
- **Amount:** the last four digits of the minor units. ETB 199.03 is `19903` and loses the answer.
- **Code, name or text:** the word `SIM-99` with the number, for example `SIM-9903`.

Numbers from 21 belong to the type and are listed in its section.

### 9.4 Control interface

| Operation | Request | Answer |
|---|---|---|
| `CreateInstance` | `name` text(40); `seed` integer; `clock`: `real`/`fixed`; `start_at` instant? | `instance` text(40), `address` |
| `InstallScenario` | `instance`; `match`: at least one of `request_key`, `movement_reference`, `account_number`, `phone`, `subject`; `operation`?; `scenario`; `parameters`; `times` (default 1) | `scenario_id` |
| `RemoveScenario` | `scenario_id` | — |
| `AdvanceClock` | `instance`; `by` duration | `now` instant. Everything due until then happens in order |
| `SendCallback` | `instance`; `callback` name; `content` | `external_ref`, the answer received |
| `PutState`, `ReadState` | `instance`; `kind` (customer, account, bill, rate, …); `content`, or `ref` or `match` | `ref`; the entities found |
| `ListRequests` | `instance`; `match`? | The record of §9.2: time, connection, size, SHA-256, and what was recognised |

- A scenario acts only on requests that match it. An installation without a match is refused. It takes precedence over a special value.
- `AdvanceClock` and `outage` are refused on the shared instance `default`. A test that needs them creates an instance.
- A request with `env: live` is refused with `WRONG_CONNECTOR`, whatever the configuration says.

`wallet-sim` also plays the external systems of the delivered connectors, with the same state and scenarios: a REST core, ISO 20022 messages and files, an ISO 8583 host, an SMS centre, an HTTP SMS gateway, push services, a mail server, an OpenID provider, a file server, a file scanner, a language model with fixed answers, and a sender and a receiver of webhooks.

## 10. Connector types

Operations, callbacks, time-outs, features and special values of each type stand in [connector types](connector-types.md). What a type must offer, its marks **value** and its column "Goes to" there belong to this contract.

| Section | Type | Outside stands | Used by |
|---|---|---|---|
| [1](connector-types.md#1-core_banking) | `core_banking` | Core banking system of the institution | `accounts`, `onboarding`, `movement`, `settlement`, `wallets` |
| [2](connector-types.md#2-wallet_provider) | `wallet_provider` | Wallet system of the institution in connected mode | `wallets` |
| [3](connector-types.md#3-payment_network) | `payment_network` | Instant, batch or high-value payment system | `movement`, `transfers`, `settlement` |
| [4](connector-types.md#4-card_processor) | `card_processor` | Processor that issues the cards | `cards`, `settlement` |
| [5](connector-types.md#5-card_acceptance) | `card_acceptance` | Processor that charges cards of any bank | `cards`, `merchants` |
| [6](connector-types.md#6-identity_verification) | `identity_verification` | Check of documents and faces | `onboarding`, `identity` |
| [7](connector-types.md#7-registry) | `registry` | Register of persons, numbers or companies | `onboarding` |
| [8](connector-types.md#8-credit_bureau) | `credit_bureau` | Credit bureau | `lending`, `insights` |
| [9](connector-types.md#9-scoring) | `scoring` | Credit decision service | `lending` |
| [10](connector-types.md#10-biller) | `biller` | Biller, airtime seller or aggregator | `payments`, `movement`, `settlement` |
| [11](connector-types.md#11-message_delivery) | `message_delivery` | SMS centre, push service, mail server | `messages` |
| [12](connector-types.md#12-screening) | `screening` | Sanction and politically exposed person lists | `risk` |
| [13](connector-types.md#13-fraud_monitoring) | `fraud_monitoring` | Outside fraud score | `risk` |
| [14](connector-types.md#14-fx_rates) | `fx_rates` | Source of exchange rates | `pricing-limits`, `accounts` |
| [15](connector-types.md#15-remittance) | `remittance` | Money transfer between countries | `transfers`, `movement`, `settlement` |
| [16](connector-types.md#16-sim_status) | `sim_status` | Operators: age of a SIM, change of number | `identity` |
| [17](connector-types.md#17-loan_provider) | `loan_provider` | Loan system of the institution or a partner lender | `lending` |
| [18](connector-types.md#18-savings_provider) | `savings_provider` | Deposit system of the institution | `savings` |
| [19](connector-types.md#19-insurance) | `insurance` | Insurer | `savings` |
| [20](connector-types.md#20-investments) | `investments` | Custodian or broker, reading only | `savings` |
| [21](connector-types.md#21-support_desk) | `support_desk` | External help desk | `support` |
| [22](connector-types.md#22-general_ledger) | `general_ledger` | General ledger of the institution | `reporting` |
| [23](connector-types.md#23-report_delivery) | `report_delivery` | Reporting channel of a supervisor | `reporting` |
| [24](connector-types.md#24-file_scan) | `file_scan` | Scanner for malware | `support`, `onboarding`, `business` |
| [25](connector-types.md#25-assistant) | `assistant` | Language model | `support` |
| [26](connector-types.md#26-file_delivery) | `file_delivery` | Servers of companies and authorities | `business`, `reporting` |
| [27](connector-types.md#27-tax_documents) | `tax_documents` | Tax authority that registers invoices and receipts | `business`, `merchants` |

## 11. Which types an institution needs

"No" means that the institution cannot go `live` without a connector of this type.

| Type | Can an institution do without it? | What is switched off without it |
|---|---|---|
| `core_banking` | No. At least the statement of the safeguarded account is needed, by call or file | With statements only: linked bank accounts, `account_transfer`, `bank_transfer_in`, `bank_transfer_out` to the own bank, `float_topup` and `float_withdrawal`, linking of bank customers |
| `wallet_provider` | Yes, in native mode. In connected mode no | Connected mode |
| `payment_network` | Yes | `instant_out`, `instant_in`, `bank_transfer_out` to other banks unless the core sends it, `merchant_payment_in` from other banks, name check at other banks, aliases, national payment requests, recalls |
| `card_processor` | Yes | Plugin `cards`; `card_payment`, `card_withdrawal`, `chargeback`, `dispute_credit` |
| `card_acceptance` | Yes | `card_topup`, card payments to merchants |
| `identity_verification` | Yes | Remote check of document and face. Levels that need it are reached with an agent, in a branch or by staff review; recovery by face is off |
| `registry` | Yes, unless the country pack demands the register | Automatic comparison with the register, registration on USSD. Staff compare documents by hand |
| `credit_bureau` | Yes, unless the country pack demands a report before a loan | Bureau reports and records, score page |
| `scoring` | Yes | External decisions. The rules of the institution decide alone |
| `biller` | Yes | `bill_payment`, `airtime_purchase`, `prepaid_purchase` |
| `message_delivery` | No. One connector for SMS is needed for one-time codes and security messages | Without push or email: that channel only |
| `screening` | No. A person or payment that cannot be screened is refused or held | — |
| `fraud_monitoring` | Yes | The outside score. `risk` decides by its own rules |
| `fx_rates` | Yes | Automatic rates and estimated totals. Rates are entered by staff with `pricing.EnterRate`; without rates `fx_conversion` is off |
| `remittance` | Yes | `remit_out`, `remit_in` |
| `sim_status` | Yes, unless the country pack demands the check | Check for a recent SIM change. The waiting times of `identity` apply to every recovery |
| `loan_provider`, `savings_provider` | Yes, in native mode | Loans or deposits kept by the bank's system or a partner |
| `insurance`, `investments` | Yes | Insurance pages; view of investments |
| `support_desk` | Yes | Mirror in the external desk. Support works in the operations portal |
| `general_ledger` | Yes | Automatic delivery of the day export. Staff download the file |
| `report_delivery` | Yes | Automatic submission. Staff submit the file and enter the receipt |
| `file_scan` | Yes, but the delivered scanner needs no supplier | Every upload: attachments, uploaded documents, payment files. No file leaves quarantine |
| `assistant` | Yes | Automatic answers and summaries. Customers use the search and write to a person |
| `file_delivery` | Yes | Automatic delivery to servers of companies and authorities. Files are downloaded in the portals |

## 12. Conformance suite

One suite proves that a connector with its gate keeps this contract (`CNX-100`). It does not look into the program. It starts program and gate, plays everything else itself, and compares three records: the answers of the program, the statements of program and gate, and what the external system really received.

### 12.1 Run

| | Against the simulator | Against the test system of the outside party |
|---|---|---|
| When | At every change of the connector, the contract, the SDK or the gate | For each version meant for `live`, every quarter, and after an announced change of the outside party |
| Cases | All | Those marked T. What the test system cannot produce is taken from the simulator and marked so |
| Length | Below 30 min | Below one working day |

```bash
make wallet-conformance CONNECTOR=core-rest TARGET=simulator
```

- The suite plays the parts `connector` and `callback`, the engine, the guard and the collector of the watch, with keys that are valid only in `test`.
- Every case ends as `passed`, `failed`, `not_applicable` (the manifest does not offer the feature; the report names the field) or `by_simulator`. There is no other result. A case that did not run is `failed`.
- A case begins with an own instance of the simulator, or with own accounts in a test system, so that the cases may run in any order and at the same time.
- "Nothing arrived" is read from the record of the external system (§9.2), never from an answer of the program.

### 12.2 Cases for every connector

**A. Description and start**

| Case | What is done | Passed when | T |
|---|---|---|---|
| A1 | `Describe` | The manifest is valid, offers all that the type demands, carries `value` exactly as [connector types](connector-types.md) says, and names a message with all places for every operation | |
| A2 | Request for another cell, environment or connector | `WRONG_CONNECTOR`, and nothing arrived | |
| A3 | Request with an unknown `config_version`, then `Configure`, then the request again | `CONFIG_UNKNOWN`, then the normal answer | |
| A4 | `Configure` with one fault in each field | `invalid` with the path of each fault; the former configuration stays in use | |
| A5 | The program tries to open a connection to anything but its gate and the part `connector` | The network refuses it, and the external system has recorded nothing | |
| A6 | Search for the value of the test credential in image, environment, memory, log and answers of the program | Not found | |

**B. Money and permits**

| Case | What is done | Passed when | T |
|---|---|---|---|
| B1 | Every **value** operation with a right instruction and permit | `done`; it arrived once; amount, currency, destination and reference in the message that arrived equal the permit | T |
| B2 | The same without permit; with one that is expired or used; with one for another connector, operation, key, amount, currency, destination or cell | Each time `not_sent` with `PERMIT_INVALID`, and nothing arrived | |
| B3 | The suite takes the place of the program and hands the gate messages that differ from the permit: 1 minor unit more, another currency, destination or reference, a place that is missing or occurs twice, something at the place of the credential | `written: false` each time, and nothing arrived | |
| B4 | Every message with money, sent under the name of every operation without money (`CNX-103`) | `NOT_REGISTERED` each time, and nothing arrived | |
| B5 | Every message without money, with another value at each `fixed` place and with each `absent` place filled | As B4 | |
| B6 | One request more than `per_minute`, then the amount of the minute exceeded by 1 minor unit | `RATE_REACHED`; the same request passes in the next minute | |
| B7 | A stop order for the exit, the connector and the cell while 100 requests are on their way | From 1 s after the order nothing arrives; `STOPPED`; after the lift the rest may be sent | |
| B8 | The same request at the same moment at two instances of the program and of the gate | It arrives once | |

**C. Answers**

| Case | What is done | Passed when | T |
|---|---|---|---|
| C1 | Every code of `known_codes` | The class that the manifest declares; `external_code` as received | T, where it can be produced |
| C2 | Every row of §4.1 | The class of the row | |
| C3 | `slow`, `silent` and `trickles` with a short deadline | An answer by `deadline`, `unknown` where bytes were written | |
| C4 | Names and texts with every script of the languages offered, with the greatest length, and with a character that the external system lacks | Unchanged, replaced as the table says, or `REQUEST_INVALID`. Never cut | T |
| C5 | The smallest and the largest amount; currencies with 0, 2 and 3 decimals | Exact to the minor unit, in both directions | T |
| C6 | Search for all names, numbers and texts of the test persons in `masked_body`, log, metrics and traces | Not found | |
| C7 | A code that is not in `known_codes` (`unmapped_code`) | `unknown`, because nobody can say whether it is final; the code is handed on and nothing is sent again | |

**D. Repeats and enquiries**

| Case | What is done | Passed when | T |
|---|---|---|---|
| D1 | The same request again after `done` | The first answer; it arrived once, or the second was recognised by the external system | T |
| D2 | `lose_answer`, then the enquiry | `unknown`, then `done`; one effect | T, by cutting the connection |
| D3 | `silent`, then enquiries before and after `not_found_after` | `NOT_KNOWN_YET`, then `NOT_KNOWN` | |
| D4 | 100 enquiries about a key that was never sent | `NOT_KNOWN` or `NOT_KNOWN_YET`; nothing was created | T |
| D5 | Enquiry shortly before and after `kept_for` | The final answer, then `NOT_KNOWN_YET` | |
| D6 | `accepted`; the result comes by callback, by enquiry and by file | The same result on every way | T |
| D7 | The external system answers "duplicate" | The program enquires and returns the first result | T |
| D8 | An operation declared `reversal`: the answer is lost, the reversal is lost twice, then confirmed | `unknown` until the confirmation, then `refused` | |

**E. Statements**

| Case | What is done | Passed when | T |
|---|---|---|---|
| E1 | Every answer, callback and line that needs a statement by §4.2 | It carries one; the statement is valid and agrees with the answer, with the statement of the gate and with the record of the external system | T |
| E2 | `says_refused`, `says_done`, `contradicts`, `other_reference`, `other_name` | The statement says only what stood in the message, and `raw_hash` names this message | |
| E3 | The same enquiry twice | Both statements hold the same facts | |

**F. Callbacks**

| Case | What is done | Passed when | T |
|---|---|---|---|
| F1 | Every callback of the type | Read, delivered with all fields, acknowledged only after `stored` | T |
| F2 | Signature missing or wrong; one byte of the body changed; the time 10 min old; a message ID seen before; another algorithm named in the message | `sender_proven: false` or `repeated: true`; no content is used | |
| F3 | `repeat_callback`, `callback_first`, `out_of_order` | One effect, and the last state is right | |
| F4 | The part `connector` is away when a message arrives | No acknowledgement; the external system sends it again | |
| F5 | A callback with `answer_within`, and the owner is silent | The answer that its type names arrives in time | |

**G. Files** (only for types that use them)

| Case | What is done | Passed when | T |
|---|---|---|---|
| G1 | A right file of every kind | Number, sums and count agree; read twice, the result is the same | T |
| G2 | A file cut in the middle; with a wrong sum, count, account or currency; with a line twice; with a gap in the numbers | It is refused as a whole, with line and code | |
| G3 | A payment file in which one line differs from its permit | The whole file stays; nothing arrived | |
| G4 | The same lines written twice; `PutFile` repeated after a lost answer | The same bytes; one file at the receiver | T |

**H. Foreign data**

| Case | What is done | Passed when | T |
|---|---|---|---|
| H1 | Each limit of §8.4, reached and exceeded by one | Accepted, then refused within the time allowed; other calls go on unhindered | |
| H2 | Every form of `hostile_content` in answers, callbacks and files | Refused; no connection was opened, no file written, no other call disturbed | |
| H3 | 1,000 changed copies of every recorded message | An answer in time each time. No crash, no `done`, no statement `executed` unless the message says so without doubt | |

**I. Operation**

| Case | What is done | Passed when | T |
|---|---|---|---|
| I1 | `CheckHealth` in every state of the external system; 50 checks with `deep` | `ok`, `limited`, `down` as is right; no payment and no other entity was created | T |
| I2 | The program is ended during 100 running requests and starts again | Every request is final or `unknown`; after the enquiries nothing is missing and nothing is double | |
| I3 | A credential is prepared, switched, taken back and ended under load | No request is refused because of it | T |
| I4 | The highest number per minute for 10 min | No request is lost; program and gate together add at most 20 ms at p95 | |
| I5 | A request with an unknown field; a permit with an unknown member | The field is ignored; the permit is refused | |

### 12.3 Further cases of the types

| Type | Cases |
|---|---|
| `core_banking` | A hold is placed, prolonged, used by `CreateTransfer` and released, for each value of `holds`; the statement `hold` names account, movement, amount and end. `FindCustomer` returns no name and no number. A statement holds every entry of a business day exactly once, with the key where `reference_in_entries` says so |
| `wallet_provider` | The suite of `WalletProvider` that also runs against the own ledger (`VER-111`). Two postings at the same moment never bring a balance below zero. A posting whose lines do not balance is refused |
| `payment_network` | Each `finality`; a return arrives as `PaymentReceived`; a status question for a payment never seen creates nothing; the four results of the name check; a recall accepted, refused and never answered |
| `card_processor` | An authorisation answered in time under full load; a late approval is not sent; reversals for parts; clearing above, below, in parts and without authorisation; `position` older than the last has no effect; no card number in any place, also not in a fault |
| `card_acceptance` | A payment that breaks a condition is not charged; an abandoned payment expires; a refund goes only to the card of its payment; a chargeback after months |
| `identity_verification`, `registry` | The statement `person` appears only for a passed check, with the subject and the content that were asked for; images are deleted at the outside party after the time stated |
| `credit_bureau`, `scoring` | A request without `consent_id` is refused; the answer carries version and reasons; no field outside the list permitted is sent |
| `biller` | A token is found again by enquiry; a bill that changed is refused; catalogue in pages without gaps; each kind of amount |
| `message_delivery` | A one-time code is stored nowhere, not even at the gate; delivery reports in any order; a number without a phone |
| `screening`, `fraud_monitoring` | The same request gives the same result for one version of the lists; silence is never "no match" |
| `fx_rates` | A rate older than its validity is marked; a jump above the limit stated is handed on unchanged; `pricing-limits` decides |
| `remittance` | `inbound` for money received; pickup code only in the one answer; amounts in both currencies agree with the rate |
| `sim_status` | "Unknown" is never reported as "no change" |
| `loan_provider`, `savings_provider` | One creation per key; amounts of a schedule add up; no field names an account for a payout |
| `insurance`, `investments` | One policy and one claim per key; no field names an account for a payout; the age of each value is given |
| `support_desk` | Order by `position`; attachments arrive as files, never as links |
| `general_ledger`, `report_delivery` | A day delivered twice replaces the first; checksums agree; `accepted` only with a receipt of the authority |
| `file_scan` | The EICAR file is found under any name; archives, encrypted files and macros; an answer for another checksum |
| `assistant` | Text with an instruction for the model changes nothing outside the answer; `WLT-1618` for a text with personal data to a supplier; sources that were not given are reported |
| `file_delivery` | A changed host key stops the target; a target without approval is refused by the gate; the second delivery has the same name and bytes |

### 12.4 Report

One JSON file per run, signed by the build ([testing](../testing.md) §12). `connector.ImportReport` checks it, and a release compares it with the document of the connector.

| Field | Content |
|---|---|
| `connector`, `types`, `version`, `build_id` | As in the manifest |
| `manifest_hash`, `behaviour_hash` | Digest of the manifest; digest of all settings without the mark `x-environment` |
| `contract_version`, `suite_version`, `gate_build_id` | What it was tested with |
| `target`, `started_at`, `finished_at` | `simulator` or `test-system`; instants |
| `cases` | For each case: ID, type, result, reason, length in ms, digest of its three records |
| `gaps` | Cases marked T that could not run against the test system, each with its reason |
| `result` | `passed` only if no case is `failed` |

Whoever signs the connector sees every entry of `gaps` as a warning, in words: what was only proven with the simulator.

### 12.5 An outside party without a test system

1. Its documents and recorded, cleaned messages become samples. The behaviour is added to the simulator, and an open question gets the careful answer of §13.2.
2. The connector goes to `live` as `prepared`. Only readings are permitted, on accounts of the institution.
3. Each **value** operation is tried once with the smallest amount between two accounts of the institution, with normal instruction and permit, and compared with the statement of the next day.
4. Two persons accept the remaining `gaps` by name. They stay visible until a test system exists.

## 13. Building another connector

A connector of the kinds in [connectors](../modules/connectors.md) §16 needs only a manifest, a mapping file and translations. A new program is written when an outside party speaks a protocol that none of them knows.

### 13.1 Steps

| Step | Work | Result |
|---|---|---|
| 1 | Choose the types; read their sections, this contract and [guard](../modules/guard.md) §4.7 | List of operations to offer |
| 2 | Put the questions of §13.2 to the outside party | `docs/answers.md` with date and source of each answer |
| 3 | Record or write one message for each operation, answer, refusal and callback; replace all personal data | `samples/` |
| 4 | Write the manifest: messages, places, limits, codes, personal data | `manifest.json`, valid against its schema |
| 5 | Add the behaviour of the outside party to the simulator | `external/`, passing `VER-113` |
| 6 | Write the pure functions of §13.4, each with the samples as its first tests | `src/` |
| 7 | Run the suite against the simulator, then against the test system | Two reports |
| 8 | Have it reviewed by a separate session with the list of §13.5 | Record of the review |
| 9 | Prepare the document of the connector and follow [connectors](../modules/connectors.md) §4.6 | `use: active` |

The gate needs no code. If a protocol cannot be described with the places of §7.2, the gate is extended in a step of its own, by a session that does not write connectors (`GRD-076`, `VER-123`).

### 13.2 Questions to the outside party

| # | Question | Careful value while there is no written answer |
|---|---|---|
| 1 | Which of our references is stored, how long may it be, and for how long is it unique? | `reference` with `number`; `repeat_window` 0 |
| 2 | What happens when the same reference arrives twice? | It is executed twice |
| 3 | Can we ask for a payment by our reference? After what time does "not found" prove that nothing was executed? | `statement_only` |
| 4 | Which codes are final, and which of them say for certain that nothing was executed? | Every code not named is `unknown` |
| 5 | Does an HTTP status of 500 to 599 ever mean "not executed"? | No |
| 6 | How is a message to us signed? Does the signature cover the body and a time or a message ID? | Refused as a way in; files or enquiries are used |
| 7 | Are there separate secrets for the two directions? | Refused as a way in |
| 8 | How often and for how long is a message to us repeated? | Never; an enquiry follows after `expected_duration` |
| 9 | Hours, cut-off times, holidays, maintenance | Open around the clock is not assumed; closed on holidays of the institution |
| 10 | Highest number per second, highest amounts, sizes of files and texts | Half of what the test system bears |
| 11 | How is a credential changed, and are two valid at the same time? | `second_possible: false` |
| 12 | Files: number, sums, count, time of the day, correction of a file | All `calculated`; a missing day is an open item |
| 13 | Characters, length and form of names, texts and account numbers | ASCII with the transliteration table |
| 14 | Which personal data are really needed, where are they stored, for how long? | Only required fields; no activation without an answer |
| 15 | To which account does the party pay by itself, and who can change it? | No such operation is offered |
| 16 | What can the test system simulate? Who answers at night when payments stand still? | §12.5; entry in the runbook stays open and blocks `live` |

### 13.3 Files

```text
wallet/connectors/<name>/
├── Cargo.toml              package connector-<name>; the SDK and what W-0013 permits
├── manifest.json           §7
├── README.md               one page: what it connects, what it cannot do
├── docs/answers.md         answers of §13.2
├── samples/<operation>/    messages with the expected result beside each
├── external/               behaviour of the outside party for wallet-sim
└── src/
    ├── main.rs             names the types offered and starts the SDK; nothing else
    ├── settings.rs         settings as a type; its schema goes into the manifest
    ├── codes.rs            external code → class and suggested reason
    ├── operation/          one file for each operation: write and read
    ├── callback/           one file for each callback: read, and answer where one is awaited
    └── file/               one file for each kind: bytes ↔ lines
```

### 13.4 What the SDK does and what is left to write

| The SDK does | The connector does |
|---|---|
| Certificates, envelope, deadlines, health, `Configure` | — |
| Checks of instruction and permit, memory of used permits | — |
| Calls to the gate, `written`, classes of all faults in transport | — |
| Building and signing of statements from the facts read | Names the facts it has read |
| Comparison of amount, currency and account in the answer with the request | Names their places |
| Limits of §8.4 in a process of its own; JSON, XML and ISO 8583 readers without the dangerous features | — |
| Masks, log, metrics, traces | Marks which field of a message holds what |
| — | Turns a request into a message, an answer into facts, a raw message into a callback, bytes into lines |

What is left are pure functions: no network, no file, no clock, no random value, no state.

```rust
pub trait Operation {
    type Request;
    type Answer;
    const NAME: &'static str;

    /// Writes the message for this request.
    fn write(request: &Self::Request, cx: &WriteContext) -> Result<Message, RequestFault>;

    /// Says what stands in the answer. The class follows from the variant.
    fn read(request: &Self::Request, answer: &RawAnswer, cx: &ReadContext) -> Reading<Self::Answer>;
}

pub enum Reading<A> {
    Done { answer: A, external_ref: ExternalRef, seen: Seen },
    Refused { code: ExternalCode, field: Option<FieldPath> },
    Accepted { external_ref: Option<ExternalRef>, expected_by: Option<Instant> },
    Busy { retry_after: Instant },
    /// Everything that is not certain. Also the answer to a code nobody has explained.
    Unknown { detail: UnknownDetail },
}
```

`Seen` holds amount, currency, account and reference as they stand in the answer. If one differs from the request, the SDK makes `ANSWER_DIFFERS` of it. If the external system does not repeat one of them, `Seen` says so, and the review sees it.

Another language is possible: the service definitions in `wallet/proto/connector/v1/`, the samples of [proofs](proofs.md) and the suite are all that is needed. The program then carries every duty of the left column itself, and case A6 and group H take the place of the guarantees of the SDK.

### 13.5 Checklist of the review

- [ ] Every **value** operation has all four places, and each place was compared with a recorded message.
- [ ] No operation without money can carry an amount or an account that receives money.
- [ ] Every `Done` and every `Refused` rests on a sentence in `docs/answers.md`; everything else is `Unknown`.
- [ ] No code repeats a request, waits or keeps something for later.
- [ ] Each field with personal data is marked, listed in `personal_data` and needed.
- [ ] No value of the institution, the country or the environment stands in the source code.
- [ ] Samples contain only invented persons and accounts.
- [ ] Both reports are present, and every entry of `gaps` is explained.
