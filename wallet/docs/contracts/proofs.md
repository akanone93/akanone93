# Proofs and Signed Statements (`PRF`)

Every object that one part signs and another part checks. The phone, the PIN service, the engine, the guard, the connectors, the staff access module and the watch use the forms of this file and no others. The parts themselves are described in [architecture](../architecture.md).

**The idea.** A part never believes another part. It believes a signature of the person or the part whose word is needed, checked by itself, over exactly the content it is about to act on.

## 1. Common rules

### 1.1 Statement

A statement is a JSON Web Signature in compact form.

| Part | Rule |
|---|---|
| Header | `alg`: `ES256`, or `EdDSA` with Ed25519 where the key service offers it. `kid`: name of the key. `typ`: one of §1.2. Nothing else |
| Payload | Canonical form: a JSON object, members sorted by their bytes, no white space, UTF-8, every value a string or a list of strings, no member twice. Characters are escaped as in RFC 8785 and in no other way. A member without a value is left out; an empty text or list is not allowed. A hash is SHA-256, written in base64url without padding |
| Signature | 64 bytes, base64url without padding. For `ES256` only the form with the low `s` (at most half of the order of the curve); the maker turns the other one, the receiver refuses it, so that a statement has exactly one text |
| `iss` | Identity of the part that signs, for example `spiffe://cel_01jv….live/guard` |
| `aud` | Identities of the parts that may use it |
| `cell`, `env` | The cell and `test` or `live` |
| `iat`, `exp` | Instants with milliseconds |
| `jti` | ID of the statement, never used twice. A session token (`wallet-session`, `wallet-staff-session`) is shown with every request until it ends; there the `nonce` of the pass is what counts once |

A receiver checks in this order and stops at the first fault: size, form, `typ`, `kid` known for this `typ` and this `iss`, signature, `aud`, `cell`, `env`, times, `jti`. Only then it reads the rest. `iat` may lie up to `server.clockTolerance` (1 s) ahead of the receiver's clock, because two sound machines may differ by this much (`SCR-046`); for `exp` there is no tolerance. An unknown member, a missing member or another form makes the statement void.

The same statement, byte for byte, may arrive again with a repeat of the same request. The receiver then returns its stored answer and does nothing else. The same `jti` with other bytes is refused and reported to the watch.

One key signs one `typ`, for one cell and one environment. A key is registered only if it is a genuine point of its curve; a key of small order is refused. Two signatures count as two only if the keys differ, whatever their names are. The keys are listed in [security](../security.md) §3.

### 1.2 Types

| `typ` | Signed by | Read by | Section |
|---|---|---|---|
| `wallet-session` | `identity` | Every part that serves a person | §2.4 |
| `wallet-pin-proof` | PIN service | `identity`, guard, tap of the watch | §3 |
| `wallet-ussd-input` | `ussd`, the USSD gateway | `identity`, PIN service | §2.5 |
| `wallet-software` | Software of a company | `business`, `engine`, guard | §2.6 |
| `wallet-instruction` | `engine` | Guard, connector programs, gates | §6 |
| `wallet-permit` | Guard | `engine`, connector programs, gates, app of an agent, tap | §7 |
| `wallet-connector` | Connector program | `engine`, guard, tap | §8 |
| `wallet-gate` | Gate | Guard, watch | §8.5 |
| `wallet-cover` | Watch | Guard | §9 |
| `wallet-stop` | Watch | Every part | §10 |
| `wallet-root`, `wallet-witness` | Each part that keeps a chain; second place | Watch, archive, auditors | §12 |
| `wallet-staff-session` | `staff` | Every part that serves staff | §2.4 |
| `wallet-staff-keys` | Two custodians | Every part that checks staff signatures | §4 |

### 1.3 Codes and values

What a person confirms is signed as codes and values, in no language ([ADR W-0019](../adr/w-0019-functions-of-the-platform.md)). The words beside them come from the translations of the plugin, and the runtime of the platform formats every value itself. No part of the cell writes or reads a sentence for a confirmation.

The function `content` makes the object of §2.1 from the act, the facts and the channel. The same facts always give the same bytes, so a part that checks a confirmation does not interpret the content; it computes the content again and compares.

Every value is a string in the one form of its type:

| `type` | Form that is signed | Example |
|---|---|---|
| `amount` | Digits without groups, a point and all decimals of the currency, a space, the currency code | `1250000.00 ETB` |
| `account` | A number or code that a person compares, from the table below. Capitals and digits, without spaces or hyphens inside a part | `CBETETAA 1000123456789` |
| `phone` | E.164 with `+` | `+251911223344` |
| `date` | `YYYY-MM-DD`, Gregorian | `2026-12-22` |
| `instant` | As in [types](types.md) §3 | `2026-12-22T09:15:04.120Z` |
| `schedule` | Rhythm, number of executions and last day, joined by `;`. Rhythm: `once`, `daily`, `weekly`, `biweekly`, `monthly`, `yearly`, or `any` for a payment without a fixed rhythm. A part that does not apply is `-` | `monthly;12;2027-12-31` |
| `percent` | Decimal number in percent, at most 4 decimals, no zero at the end | `1.5` |
| `number` | Digits without a zero at the start | `12` |
| `code` | 1 to 40 lower-case letters, digits and underscores, from a closed list of the library | `not_checked` |
| `name` | Name of a person, shop or thing as it was given, 1 to 200 characters | `Abebe Bikila` |
| `text` | Another value that is compared as it is, 1 to 140 characters | `salaries-12.csv` |

A `name` and a `text` are in the Unicode form NFC. Control characters, line breaks and characters that change the direction of writing are refused. A value in another form than that of its type is refused.

How a value looks on the screen (groups of digits, the date in the calendar of the person with the Gregorian date beside it, the order of writing) belongs to the runtime. A `code` is shown with the word that the translation has for this key and this code.

The destination of a payment is the row `to_account`. Its value is made from the machine form:

| Machine form | `type` | Value |
|---|---|---|
| `phone:+251911223344` | `phone` | `+251911223344` |
| `number:471930582684`, a wallet of this institution | `account` | `471930582684` |
| `held:<ID>`, a loan, goal, deposit or group of this institution | `account` | Last six characters of the ID in capitals: `4T2X9P` |
| `origin:K7QM4T2X9PW`, a refund to the origin of this payment | `account` | `K7QM4T2X9PW`. A merchant is never shown the number of the payer |
| `bank:CBETETAA:1000123456789` | `account` | `CBETETAA 1000123456789` |
| `wallet:<provider>:+2348012345678` | `account` | `<provider> +2348012345678` |
| `biller:bil_…:<customer number>` | `account` | `<short code of the biller> <customer number>` |
| `merchant:mer_…:til_…` | `account` | `<number of the till>` |
| `agent:agt_…` | `account` | `<number of the outlet>` |
| `card:<reference>` | `account` | `•••• 4821` |
| `partner:ptn_…:<reference>` | `account` | `<short code of the partner> <reference>` |

Every endpoint of [movement](../modules/movement.md) §2.3 that a person can confirm has one of these forms; an endpoint without a form is refused. Except for `held` and cards, the destination is never shortened or masked in a confirmation: the person must be able to compare it. The pages of loans, goals, deposits and groups show the same six characters beside the name.

## 2. Confirmation by a person

The confirmation is made on the phone by the runtime of the plugin platform. The platform does not know what it is about. It gets a content from the application, takes title and labels from the translations of the plugin release, formats every value by its type, shows title and every row in a sheet of its own, asks for finger, face or PIN, signs content and what was shown with a key in secure hardware, and passes the evidence on. Only the wallet system knows that the rows mean a payment.

The wallet system checks the evidence again, twice: in `identity` before the movement starts, and in the guard before money leaves.

### 2.1 Content

The content is the member `content` in every interface. It is a canonical object (RFC 8785). Every single value is a string. It holds no title, no label, no sentence and no language.

| Member | Content |
|---|---|
| `v` | `1` |
| `act` | Code of what happens, from the table below |
| `rows` | List of `key`, `type`, `value`; at most 10. All are shown, in this order |
| `ref` | Quote, container, mandate, approval, session, registration or recovery ID |
| `for` | Party ID of the person or company for whom somebody else confirms: the customer in `cash_hand_over`, and in every content that a second person signs (guardian, trusted person, second user of a company) the one for whom it is. Both signers sign these same bytes. Also where an adult pays for another adult ([parties](../modules/parties.md) §15.1): the payer. Absent otherwise; never in `sign_in` and `view` |
| `hash` | SHA-256 of a document, file, tree of items or envelope, where there is one |
| `until` | Instant after which the confirmation is void |

The act of a payment follows from its movement type, never from a field of the request:

| `act` | Movement types |
|---|---|
| `payment_send` | `p2p_transfer`, `claim_transfer`, `bank_transfer_out`, `account_transfer`, `instant_out`, `remit_out` |
| `payment_own` | `own_transfer`, `fx_conversion` |
| `payment_shop` | `merchant_payment` |
| `payment_bill` | `bill_payment`, `prepaid_purchase` |
| `payment_airtime` | `airtime_purchase` |
| `payment_partner` | `partner_payment` |
| `payment_in` | `bank_transfer_in` and `float_topup` where the wallet system starts the debit |
| `payment_claim` | `claim_transfer`, when the receiver claims it |
| `payment_refund` | `refund` |
| `cash_in`, `cash_out` | `cash_in`; `cash_out`, confirmed by the customer; `card_withdrawal` with a code, with the row `ends` (`instant`), the end of the order |
| `cash_hand_over` | `cash_out` with the code of a customer, confirmed by the agent; `for` names the customer |
| `float_send`, `float_withdraw` | `float_transfer`; `float_withdrawal` |
| `loan_repay`, `loan_cancel` | `loan_repayment`, `loan_recovery`; `loan_cancellation` |
| `savings_put_in` | `savings_contribution`, `group_contribution`, `deposit_open` |
| `savings_take_out` | `savings_withdrawal`, `group_payout`, `deposit_close` |
| `points_redeem` | `points_redeem` |

The rows of each act:

| `act` | Used for | Rows: `key` (`type`) | USSD |
|---|---|---|---|
| All acts of the table above | One payment | `amount` (`amount`), `to_account` (`phone` or `account`), `to_name` (`name`), `name_check` (`code`), `charges` (`amount`), `total` (`amount`); with exchange `received` (`amount`), `rate` (`text`, for example `1 USD = 57.25 ETB`); `date` (`date`) where it is not today; `from` (`text`) where the person acts for a company, an outlet, a child or another adult | Yes |
| `payment_file` | Container of payments | `count` (`number`), `total` (`amount`), `file` (`text`); `hash` is the root of the items (§5) | No |
| `mandate` | Repeated payments | `to_account`, `to_name`, `most` (`amount`, largest amount of one execution), `schedule` (`schedule`) | No |
| `loan_accept` | Contract of a loan | `amount` (`amount`), `total` (`amount`, to pay back), `last_day` (`date`); `hash` is the hash of the contract | Yes |
| `document` | Another contract or terms | `document` (`code`), `pages` (`number`); `hash` is the hash of the document | No |
| `payer_code` | Making a payer code | `purpose` (`code`), `most` (`amount`), and `to_account` where only one place may use it | Yes |
| `card_online` | Online card payment | `card` (`account`, `•••• ` and the last four digits), `amount` (`amount`), `to_name` (`name`, the shop as the processor sent it), `country` (`code`), and `total` (`amount`) in the currency of the card where it differs | No |
| `change` | Every other operation that needs an approval | `subject` (`code`), `old_value` where it helps, `new_value`. Subject and types stand in the declaration of the operation, as `change:<subject>:<type>`; the closed list of the library is compared with all declarations | Yes |
| `payout_now` | Payout at once of an open batch (`STL-027`) | `amount` (`amount`), `charges` (`amount`), `to_account` (`account`), `day` (`date`, the expected arrival) | No |
| `phone_add` | Enrolment of a phone (§2.3) | `phone` (`text`, the model), `phone_key` (`text`), `approval_key` (`text`) where the phone has one, the thumbprints of the keys. At a registration `hash` is that of the first envelope of the new PIN (§3); at the enrolment of a further phone there is no `hash` | No |
| `sign_in`, `view` | Sign-in; private pages on USSD | None; `ref` is the session | `view` |
| `pin_new`, `pin_again`, `pin_present` | The entries of a new PIN (§3) | None; `ref` is the session, registration or recovery | Yes |

`to_name` is the name that the receiving side gave. `name_check` is `confirmed`, `differs` from what the person typed, or `not_checked`. Names and the words of a person are the only parts that a checking function cannot compute. The name of an outside payee is compared with the signed payee statement of §8.2, every other one with the value stored with the quote.

For the channel `ussd` the function `content` makes three differences, because the page appears before the PIN and has little room:

- The name of a person is masked ([types](types.md) §4). The name of a shop, biller, outlet, partner, own goal or own group is not masked, but ends after its 20th character with `*` if it is longer. The destination stays complete, because the person has to compare it.
- `name_check` is left out if it is `confirmed`; `charges` and `total` are left out if there are no charges.
- An act whose last column says "No" is refused with `WLT-2475`.

The business portal shows the same content, with labels from its own language files, and its pass (§2.4) covers the hash of this content. What counts as confirmation is the evidence from the phone of the approver.

### 2.2 Evidence

| Member | Content |
|---|---|
| `method` | `signature` or `pin` |
| `content` | The exact bytes of §2.1 that were confirmed |
| `shown` | The exact bytes of a canonical object with `release` (digest of the plugin release), `language` (BCP 47) and `lines` (SHA-256 of what the person saw) |
| `challenge` | 32 bytes: `SHA-256("wallet person 1" ‖ 0x00 ‖ cell ID ‖ 0x00 ‖ content)`. The text and the cell ID are part of the configuration of the app. The runtime computes the challenge on the phone, and each part that checks computes it again. It ties the signature to one cell and to this purpose. A confirmation happens once because `ref` is used once, not because of the challenge, so no call to the platform's server is needed |
| `signature` | 64 bytes, ES256 over the **signed bytes**: `challenge ‖ SHA-256(content) ‖ SHA-256(shown)`, 96 bytes. With the method `signature` by the approval key, with the method `pin` by the phone key. Empty on USSD |
| `key` | Thumbprint (RFC 7638) of the key that signed |
| `device` | Device ID of the platform |
| `pin_proof` | With the method `pin`: the statement of §3 |

`lines` covers the title, then for each row its label and its value as they stood on the screen, each on a line of its own, in UTF-8 and the form NFC, joined by line feeds. No part of the cell computes these lines. Together with release, language and content they prove later what the person has read.

`identity` and the guard each check, by themselves and in this order:

1. The content, computed again from the facts of the action, equals the signed content in every byte.
2. The release in `shown` stands on the part's own copy of the approved list ([platform integration](../platform-integration.md) §9), is not stopped, and has the named language.
3. The signature over the signed bytes, computed again, is that of a key from the enrolment of this person; with the method `pin` also the PIN proof, whose `sh` is the SHA-256 of the signed bytes.

`identity` stores evidence encrypted for the person and, sealed, for the watch. The guard stores its hash. The movement names the hash in its cause (§11).

The check needs the public key. It comes from the enrolment of §2.3, never from the request and never from the platform at the moment of the payment.

### 2.3 Enrolment of the keys of a phone

A phone has two keys that matter here. Both belong to the runtime of the platform and lie in secure hardware. The **approval key** signs only after finger or face. The **phone key**, which the platform calls request key, needs no prompt and signs every request.

1. The page of the plugin `access` reads the public keys and their thumbprints from the runtime and sends them with `identity.RegisterDevice`. The platform's server has checked the hardware proofs, and its signed assertion with this call names the thumbprints of the proven keys. `identity` goes on only if every key that the page has sent is named ([W-0026](../adr/w-0026-answers-from-the-documents.md)).
2. `identity` answers with a content of the act `phone_add` with the model of the phone and the thumbprints of both keys. The page compares the thumbprints with those of the runtime. If one differs, then it opens no confirmation.
3. The runtime shows the content, and the customer enters the PIN. The sealed envelope binds the PIN to the signed bytes and names the thumbprint of the phone key by itself. The PIN service refuses if this thumbprint is not the one in the content, so the PIN proof of §3 names exactly these keys.
4. `identity` stores public keys, content, `shown` and PIN proof, and passes them to the guard, which checks them itself and enters the keys into its own register.

A key that somebody on a server puts in place of the real one has no PIN proof and is worth nothing. For a further phone the same rules hold; the proofs that a new phone needs besides the PIN are those of [identity](../modules/identity.md) §4.6.

### Two proofs

An approval `approve+` consists of two different proofs over the same content: the approval key (finger or face), the PIN, the approval key of another trusted phone of the person, or another person with the right to decide. The same proof twice is one: the PIN is one proof on every channel, and the signature of the phone key beside a PIN, and the operator's network on USSD, are conditions of the PIN proof and no proofs of their own. A second person counts only where the content names in `for` the one for whom it is confirmed. The library says which kinds of proof a checked confirmation has (signature of the phone, PIN proof, sign of the network) and joins two confirmations only where they are different; the two are used once. Whether the second person has the right to decide is for the receiver.

### 2.4 Pass of a request

Every request of the app carries a pass, made by the runtime of the platform with the session token that it keeps, and checked by every part that works on the request. A plugin sees neither token nor pass.

| Member | Content |
|---|---|
| `token` | Session token of the person; it names the phone key |
| `op`, `bh` | Operation and SHA-256 of the content |
| `iat`, `nonce` | Time; 16 random bytes |
| `sig` | Signature of the phone key over the members above. On USSD there is no such key: the member is empty, and the assertion of the platform, whose `rh` covers the request, takes its place |
| `key` | The public key of the phone or browser, as the point of 65 bytes. It is plain data beside the signed members; on USSD there is none |

The key in `key` counts only if its thumbprint is the one in `cnf` of the signed token, and only a point of P-256 in this form is read. No part therefore keeps the keys of persons: it keeps the keys that sign tokens and what has ended.

The **session token** is a statement of the type `wallet-session`, signed by `identity`:

| Member | Content |
|---|---|
| `sub`, `sid` | Party ID, session ID |
| `role`, `for` | Role; party or outlet for which the person acts, or empty |
| `cnf` | Thumbprint of the phone key, or of the browser key of a company user. On USSD the ID of the operator's session, for which a statement of the gateway exists (§2.5) |
| `chan` | `app`, `ussd`, `business`, `partner` |
| `way`, `at` | How the person signed in (`pin`, `device`, `key`, `code`, `none` for a USSD menu without PIN), and when |
| `exp` | 5 min after `iat` |

The token of staff is the type `wallet-staff-session`, signed by `staff`, with `sub` as a staff ID, `cnf` as the browser key and `sid`. It names no right.

A pass is valid for 60 s and for the operation it names, with the calls to other parts that belong to this operation by the generated call table. A call that only reads belongs to it if the module map leads there. A call that changes something in another module belongs to it only if the register of calls names it for this operation, also where the called step asks for an approval of its own, or if the document of the called operation names the pass (`session` of). The register is `registers/calls/<module>.tsv`, one line `operation<TAB>called operation`, also for a call through a third module; the generator refuses an unknown name, an operation that changes nothing, one that no person calls and a module that no chain of the module map reaches, and writes the table. What a module does by its own steps, without the person, carries a purpose (`ARC-088`), not the pass. A part that is taken over can therefore only do for a person what this person is asking for at this moment. Browsers of staff and companies make the same pass with a key that the browser cannot give away.

**Calls without a person.** The receiving part holds such a call to the rule of its caller, purpose and operation (`ARC-088`): it returns only the registered members of the answer, counts and records their records, and refuses above the rate, of which each instance has its share. The rules of a part are the file `purposes` in its folder of keys: `instances <number>`, then `<operation> <module> <purpose> <records per minute> <member,member>` in each line, a member inside another as `data.phone`. The rate may be the word `standard`: 60 for an operation about persons (the five modules named next) and 600 for any other; a higher number needs two persons of the operator. Every call without a person to `party`, `consent`, `identity`, `onboarding` and `staff` needs a rule, `party.CheckRight` apart; a part without the file refuses them all. Other operations are held to a rule as soon as one names them.

**Without a token.** Two passes have no `token`: that of `identity.BlockAccess`, signed by a phone key, so that taking away works without sign-in, and that of `identity.CompleteSignIn`, signed by a browser key, because a sign-in by scanned code ends before there is a token. The member is left out, the key is that of `key`, and no other operation, no module and no other channel (the app for the first, `business` for the second) takes such a pass. It names nobody: `identity` finds the active phone key with this thumbprint itself, or compares the browser key with the one that began the sign-in.

**What a part hands on.** Beside the person, the receiving part tells its module only what it has checked itself, never from a field of the request: that a browser key signed the pass (`chan` is `business`, or the token is of staff), the thumbprint of the phone key of a pass without a token, and the staff signatures that came with the call (§4). A public operation is told nothing of who asks; `identity.CompleteSignIn` alone learns which browser key signed. A module that acts below the pass of a member of staff needs a line of the register, also for reading, and the signatures that its operation asks for.

**Signed lists.** `identity` and `staff` tell every part what it needs to refuse, each in lists of its own. A list is a canonical object with a signature of the key of lists of its owner, which is installed in each part:

| Member | Content |
|---|---|
| `cell`, `env` | As in §1.1 |
| `owner` | `identity` or `staff` |
| `n` | Number of the list of this owner, rising without gaps. A part takes only the next number and fetches a gap. It goes on from a later number only where that list is more than 10 min old, so that no end in a list left out can still matter |
| `at` | Up to when the owner has told everything; it never goes back and lies at most 1 s ahead |
| `items` | List, left out if empty: `token;<name>;<public key>` and `token_end;<name>` for the keys that sign session tokens; `session;<ses_>` and `thumbprint;<thumbprint>` for an ended session or key; `person;<pty_>` and `person_back;<pty_>`, from `identity` alone |
| `sig` | Signature over the members above |

What has ended is what `identity.WatchEnded` names; a part keeps it for 10 min after it was last told, longer than any token lives. An owner publishes more often than every 5 s, also without an entry: a part refuses every person of an owner whose last list is older than that.

**Delivery of lists.** The owner signs a list and keeps its bytes with its number and time in its own database, in one transaction; rows are only added, and those older than 20 min are removed. A list has at most 48 KiB. Each part fetches from a number on, over the connections between the parts, with `identity.WatchEnded` and `staff.WatchLists`, and reads nothing before it has checked the signature, owner, cell and environment. These two calls are taken on its certificate alone from every program other than an edge, and at the edge from those that serve the persons of the list: `api` and `business` for `identity`, `portal` for `staff` ([W-0037](../adr/w-0037-answers-to-the-sheet.md)), without a purpose rule and without a record of success.

### 2.5 Confirmation on USSD

A simple phone has no key and shows a page of plain text. The page and the PIN pass the **USSD gateway**, a small program of the platform that the institution runs in the zone Edge of its cell as the part `ussd`. The evidence has the form of §2.2 with these differences:

| Member | Content |
|---|---|
| `method` | `pin` |
| `content` | As in §2.1, made for the channel `ussd` |
| `shown` | `release` and `language` as in §2.2; `lines` is the SHA-256 of the text byte for byte as the gateway has sent it, in UTF-8. Where it needed two pages, both, joined by a line feed |
| `signature`, `key` | Empty |
| `to_name` | Only with a payee: the name in full, as the receiving side gave it. The checking part masks it again and compares |
| `pin_proof` | Statement of §3 with `channel` `ussd` |

**The gateway writes the page itself.** From the USSD server of the platform it gets the page, the content, the language, the digest of the release, and one-time number and party ID for the envelope. It takes the words from the text pack of this release, whose digest must stand on the approved list, writes the page from content and words, and compares. If one character differs, or if the release is not approved, then it sends nothing to the phone and ends the session.

| `act` | Page in English, as an example |
|---|---|
| `view` | `Enter PIN to see this page` |
| `pin_new`, `pin_again`, `pin_present` | `Choose a new PIN`, `Enter the new PIN again`, `Enter the present PIN` |
| `payment_send` | `Send 500.00 ETB to +251911223344 Al* Be*. Fee 5.00 ETB. Total 505.00 ETB. Enter PIN` |
| `payer_code` | `Code for cash, up to 500.00 ETB, at 104233. Enter PIN` |
| `change` | `New assistant +251911223344. Enter PIN` |
| `loan_accept` | `Loan 500.00 ETB. Pay back 550.00 ETB by 2027-01-31. Terms by SMS. Enter PIN` |

- A page holds the title, every row of the content in its order, and the request for the PIN. Values stand as they are signed, without groups, and `•` is written `*`, because the character set GSM-7 has neither the narrow space nor the point. If one character of the text is outside GSM-7, then the page is sent in UCS-2.
- A page has at most 182 characters in GSM-7 or 70 in UCS-2. If the text is longer, then the gateway divides it between two rows, as late as the first page allows: the first page ends with the choice to go on, the second asks for the PIN. A row is never divided. A text that does not fit on two pages cannot be confirmed on USSD (`WLT-2475`). The same content, release and language always give the same pages.
- The check of a release writes every page in every language with the longest values and refuses the release if one does not fit.

**The purpose comes from the act.** The gateway seals with the purpose `view` for the act `view`, with `change` for `pin_new`, `pin_again` and `pin_present`, and with `approve` for every other act. It asks for a PIN only on a page that it has written from a content. A page without a content that contains one of the words for a PIN, which the text pack names for each language, is not sent. Whoever serves the menus can therefore not use a PIN for something that its owner has not read.

**The maker is proven.** Anybody can seal something to a public key. The gateway therefore signs the statement `wallet-ussd-input` with a key of its own:

| Member | Content |
|---|---|
| `session` | ID of the USSD session |
| `kind` | `start` for the beginning of a session, `secret` for an envelope |
| `hash` | For `start` the SHA-256 of the number that the operator gave, in its form of E.164; for `secret` the SHA-256 of the envelope |

Without the statement `start`, `identity` opens no session for a number; without the statement `secret`, the PIN service opens no envelope of a USSD session. So a session exists only if somebody has dialled, and digits count only if they were typed on the operator's line.

### 2.6 Payment by company software

Where the rule of a company lets software pay without a person (`BUS-102`), the software makes the confirmation: a statement of the type `wallet-software`, signed with the payment key of the technical user. It is a second key, registered beside the one that signs the requests.

| Member | Content |
|---|---|
| `iss`, `aud` | ID of the technical user; cell ID, because the software knows no parts |
| `jti` | UUID made by the software, for one payment |
| `iat`, `exp` | `exp` is at most 24 h after `iat` |
| `from` | Number of the wallet or account that pays |
| `to` | Destination in its machine form (§1.3) |
| `to_name` | Name of the supplier as the company has entered it |
| `amount`, `currency` | Smallest units |
| `reference` | Reference of the company, at most 35 characters |

It names facts only, because no person reads it. `business`, the engine and the guard compare each member with the payment; the guard also checks that the destination is one that the administrators have confirmed, adds the amount to the day, and accepts each `jti` once.

## 3. PIN proof

The PIN service answers a right PIN with a statement. A wrong PIN gives no statement.

| Member | Content |
|---|---|
| `sub` | Party ID |
| `purpose` | `approve`, `change`, `sign_in`, `view` |
| `sh` | SHA-256 of the signed bytes of §2.2, for every purpose and on every channel. It covers cell, content and what was shown |
| `channel` | `app`, `ussd` |
| `device` | Device ID, or the ID of the USSD session |
| `pin_set` | Instant at which the present PIN was set |
| `pin_way` | How it was set: `first`, `changed` (with the old PIN), `recovered` |
| `exp` | 5 min after `iat` |

The purpose follows from the act: `sign_in` for `sign_in`, `view` for `view`, `change` for the three acts of a new PIN, `approve` for every other one.

**New PIN.** Each entry has an envelope of its own. The first is made for the content `pin_new`. The contents `pin_again` and, where there is one, `pin_present` are made after it and name the hash of the first envelope in `hash`. At a registration the content `phone_add` takes the place of `pin_again` in the same way. The PIN service compares the two entries of the new PIN; neither the plugin nor the USSD gateway does. A part between the person and the PIN service can therefore not put a PIN of its own in place of the new one.

Evidence of an approval with a PIN has `method` `pin`, `content`, `shown`, the statement, and from the app also the signature of the phone key over the signed bytes of §2.2. The PIN alone, or a taken-over PIN service alone, is therefore not enough. On USSD there is no key on the phone: the evidence is that of §2.5, and the low caps of [guard](../modules/guard.md) §4.5 apply.

The PIN service sets a PIN without the old one only against the proofs of a recovery, which it checks itself ([identity](../modules/identity.md) §4.6). It then sends the guard the new `pin_set`, so that the quiet period of [guard](../modules/guard.md) §4.4 starts, whatever `identity` says.

**Proofs of the kinds `branch` and `review`.** The proof of these two kinds for the PIN service is a canonical object with `content` and `signatures`, each `credential;nonce;authenticatorData;clientDataJSON;signature` in Base64 for web addresses; two signatures of one credential are refused (`IDN-101`, `IDN-102`). Both sides test against this sample:

```json
{"content":"c2FtcGxl","signatures":["AQ;AgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgI;Aw;BA;BQ","EQ;EhISEhISEhISEhISEhISEhISEhISEhISEhISEhISEhI;Ew;FA;FQ"]}
```

## 4. Signature of staff

Staff sign with a security key or a platform authenticator that checks its owner (WebAuthn). What they sign is the hash of the content they were shown. The person who prepares signs first; every further signature is an approving one. For the classes `S3` and `S4` ([staff](../modules/staff.md) §4.4) at least one approving signature carries the web origin of the safety console, and the complete content names persons, accounts and files only by ID, because the console holds no personal value.

| Member of the content | Content |
|---|---|
| `kind` | `adjustment`, `batch`, `resolution`, `reversal`, `config`, `policy`, `access`, `stop_lift`, `rebuild` |
| `op` | Operation that will act |
| `ref` | ID of the object and its version |
| `digest` | SHA-256 of the complete content in canonical form |
| `effect` | `tightens`, `neutral`, `loosens` |
| `amount`, `currency`, `to` | Where money is concerned |
| `not_before`, `expires` | Instants |

The challenge of the ceremony is `SHA-256("wallet staff 1" ‖ 0x00 ‖ nonce ‖ content)`, with a nonce of 32 bytes. Evidence holds `content`, `nonce`, `credential`, `authenticator_data`, `client_data_json` and `signature`. The receiver checks the origin (address of the operations portal or of the safety console of this cell), challenge, the marks for presence and check of the person, the signature, and that the signer had the right at that time.

A person signs a statement of two persons as follows: each signs the same payload with the own key, and both signatures travel as a list. The first is that of the person who has prepared it.

Signatures that come with a call travel beside the pass of a member of staff, separated by `,`, each as `content`, `nonce`, `credential`, `authenticator_data`, `client_data_json` and `signature` in base64url, joined by `;`: one for an operation of the class `S1`, two for every higher class. The receiving part refuses more than two, two contents, one credential or nonce twice, a challenge that is not that of the content, a content outside its time, and an `op` that is neither the called operation nor registered below it. Then it checks each signature, its origin, its key and the rights of its person against its own copy of the lists, and that the content is that of the very request. In the classes `S3` and `S4` one of the two is from the safety console; a content of the class `S4` that loosens something acts 24 h after `not_before`.

The content of an operation is its request in the canonical form of §2.1: every member is a text or a list of texts, a mark or a number is its text, and a member inside another one is named by its path, such as `amount.minorUnits` or `checks.0.passed`. A request with an empty member has no content and is refused, because it would mean the same as one without that member. `ops.ApproveAction`, `ops.ApproveDecision` and `ops.ApproveBulk` carry out a change of another operation: their part checks the two persons, and the part of that operation compares the content with the request that reaches it.

The `kind` of such a content follows from the operation: `config` for `config.*`, `policy` for `pricing.*`, `rebuild` for `migration.*`, `batch` for `settlement.*` without `ResolveException`, `reversal` for `Reverse…`, `stop_lift` for `Lift…`, `Unblock…` and `Resume…`, and `resolution` for every other one.

A reason in writing that the request has no member for travels as a code in the header `wallet-reason`.

The public keys come from the **staff key list**: entries of staff ID, credential ID, public key, rights that concern money or protection, first and last day. Each entry is added or ended by a content of the kind `access`. Each part that checks staff signatures keeps its own copy of the list and checks every new entry itself:

| Entry | Signatures that count |
|---|---|
| List of a key ceremony | Two custodians |
| First two keys of a person | Two access administrators, one of whom met the person. Accepted only for a person ID that the list has never held |
| Further key of a person | An active key of the same person and one access administrator |
| Role, assignment | Two access administrators, the approving one in the safety console, and `staff.loosenWait` |
| End of a key, assignment or person | One access administrator, for a key also the person, or a stop order. Acts at once, and the entry never returns |

The list of a key ceremony is the statement `wallet-staff-keys`. It exists twice, with the same payload, each signed by one custodian; a part takes it only with both, under two different keys that it was given when it was installed.

| Member | Content |
|---|---|
| `jti`, `n` | `skl_` ID; number of the list, rising without gaps |
| `before` | SHA-256 of the payload of the list with the number `n` − 1; absent in the first |
| `keys` | One text for each key: staff ID, credential ID (base64url), public key (base64url, uncompressed point), first day, last day, joined by `;` |

The list brings only the first keys of a new cell or of a rebuild. It names no right: rights come from roles and assignments, each with its own signatures. One thing follows from the list itself: until two persons hold the right to administer persons and rights by signed assignments, the persons on the list may do this work, and nothing else. Whoever has lost this right does not get it back by the list ([W-0026](../adr/w-0026-answers-from-the-documents.md)).

## 5. Mandate and container

**Mandate.** The consent for repeated payments: schedule, automatic bill payment, loan repayment, contribution to a goal or group, permission given to a partner. It is approved once (§2.1), taken over with `movement.PutMandate`, and works from the moment the guard has entered it. Each execution names the mandate and the number of the execution. A receiver of the instruction checks that the mandate is known, not ended, that amount, destination, rhythm, number and end date fit, and that this number was not executed before.

**Container.** The items form a hash tree (RFC 6962 hashing). A leaf is the canonical object `n`, `amount`, `currency`, `to`, `name`, `salt` with a random salt of 16 bytes. The root is the `hash` of the approved content. An instruction for one item carries the leaf and its path to the root, so that every payment of a file of 10,000 items can be checked alone.

## 6. Instruction

What the engine wants a connector to do. One instruction, one effect outside.

| Member | Content |
|---|---|
| `jti` | `itr_` ID |
| `movement`, `act` | Movement ID and type; for an online card payment to be approved, the ID of the approval and `online_approval` |
| `exit` | `bank`, `network`, `abroad`, `biller`, `partner`, `card`, `cash`, `settlement`; in connected mode also `wallet` |
| `connector`, `op` | Registered connector and operation; empty for `cash` |
| `request_key` | The key of the call, equal on every repeat |
| `amount`, `currency` | Smallest units |
| `from` | Ledger account that pays |
| `to` | Machine form of the destination (§1.3) |
| `payer` | Party ID, or the institution |
| `class` | Proof class (§13) |
| `not_after` | Instant after which it must not be executed. Never extended; a later attempt is a new instruction after the first is proven dead |

Beside the instruction travels the evidence of its class.

## 7. Permit

The permission of the guard for exactly one instruction.

| Member | Content |
|---|---|
| `jti` | `prm_` ID |
| `instruction` | SHA-256 of the complete instruction statement |
| `request_key`, `connector`, `op`, `amount`, `currency` | Copied, so that a connector can compare without other knowledge |
| `to_hash` | SHA-256 of `to` |
| `exp` | Equal to `not_after` |

Money leaves only with both: the instruction signed by the engine and the permit signed by the guard, each valid, for each other, for this external system, for this request, and not used before. The connector program checks them when it takes the request. The gate checks them again against the finished message, because it holds the credential and is the last to see it. For `cash` the phone of the agent makes the same check before it shows "Hand over the cash".

## 8. Statements of a connector program

A connector program signs what it has seen outside. The statement goes with the answer to the engine and, on its own way, to the collector of the watch. All have `connector`, `external_ref`, `raw_hash` (SHA-256 of the message as it came) and `kind`.

| `kind` | Says | Further members | Section |
|---|---|---|---|
| `inbound` | Money has come in | `amount`, `currency`, `to`, `from_hash`, `network_time` | §8.1 |
| `payee` | The answer to a name check | `to_hash`, `name_hash`, `match` (`exact`, `close`, `none`, `not_checked`) | §8.2 |
| `debit` | A payee charges an account | `payee`, `payee_id_hash`, `mandate_ref`, `account_hash`, `amount`, `currency`, `day` | — |
| `outcome` | What became of an instruction | `instruction`, `permit`, `result` (`executed`, `not_executed`, `unknown`), `network_time` | §8.3 |
| `hold` | Connected mode: the bank's system has reserved money | `account`, `movement`, `amount`, `currency`, `until` | — |
| `card` | The processor asks for a card payment, or for the approval of an online one | `asks` (`payment`, `approval`), `card`, `amount`, `currency`, `merchant_code`, `merchant_hash` (SHA-256 of the name of the shop), `entry` (chip, contactless, online with or without check of the person) | — |
| `person` | A person was recognised | `subject`, `content`, `way` (`face`, `sign_in`, `code`), `network_time` | §8.4 |

### 8.1 Inbound

The engine books incoming money only with this statement. It counts as `proven` at once up to the limits of [watch](../modules/watch.md) §4.3, above them after the statement of the bank or network.

### 8.2 Payee

`name_hash` is the SHA-256 of the name exactly as the receiving side gave it, in the Unicode form NFC. The name itself goes only to the engine, which shows it to the customer. The guard compares the hash with the name in the confirmed content. The statement is valid for 24 h and for one destination.

### 8.3 Outcome

`not_executed` is given only when the external system has said so, or when the time after which it can no longer execute has passed and its own statement does not contain the reference. A new permit for the same movement needs this statement and a gate statement that does not contradict it (`GRD-006`).

### 8.4 Person

Given only when the check was passed, never for a doubt. `subject` is the party ID and `content` the SHA-256 of the content for which the check was asked, for example of a recovery ([identity](../modules/identity.md) §4.6). The PIN service refuses it for another person, another content, or 15 min after `network_time`. A check outside a recovery has an empty `content` and can never set a PIN.

### 8.5 Gate statement

The gate signs what really went out and came in: `result` (`answered` or `no_answer`), `instruction`, `permit`, `request_hash`, `sent_at`, and with `answered` also `answer_hash`, `status` (value of the registered status field) and `answered_at`. With `no_answer` these three are absent, and the outcome stays unknown. The messages themselves are stored encrypted for the watch. A connector program that invents, hides or changes a message contradicts its gate.

## 9. Cover

How much money of an account is proven. The watch computes it from proven movements only and sends it to the guard.

| Member | Content |
|---|---|
| `n` | Number of the batch, without gaps |
| `permits` | Number of the last permit of the guard that is contained in the amounts |
| `accounts` | List of `<ledger account>/<owner>/<currency>/<proven available amount>/<sequence of the last line counted>`. The currency is that of the account and one that the library knows; the amount is zero or more. No account stands twice |

## 10. Stop order

| Member | Content |
|---|---|
| `jti`, `n` | `stp_` ID; number of the order, rising without gaps for each cell |
| `action` | `stop`, `tighten`, `lift` |
| `scope` | One of: `cell`, `exit:<code>`, `connector:<id>`, `part:<name>`, `module:<name>`, `party:<id>`, `account:<id>`, `key:<kid>`, `release:<digest>` |
| `level` | For `cell`: the service level of [recovery](../recovery.md) §5 |
| `reason` | Code |
| `until` | Instant; a stop ends by itself only where the order says so |
| `evidence` | Only for `lift` with the reason `own_stop`: the evidence of the person (§2.2) |

`stop` and `tighten` act as soon as they are read. `lift` and every step to a wider level act only together with two staff signatures of the kind `stop_lift` that the receiving part checks itself.

One exception: a stop with the scope `party:<id>` and the reason `own_stop`, which the person has asked for, is also lifted by the evidence of this person: `approve+` over the content of the lift, given with a phone whose key was active before the stop. The content is of the act `change` (§2.1). The order carries the evidence, and every receiving part checks it itself. The app of the person checks the signature of the order in the same way before it shows a stop as confirmed.

## 11. Cause and record

### 11.1 Cause

Every transaction that changes data writes one cause into the same transaction, and every changed row carries its ID.

| Field | Content |
|---|---|
| `id` | `cau_` ID |
| `at` | Time of the database |
| `part`, `instance`, `build` | Identity of the program, its instance, digest of the program |
| `op` | Operation, job or event that led to the change |
| `request` | Trace ID and hash of the request |
| `principal` | Party ID, staff ID or part |
| `proof` | Class and hash of the evidence, where §13 asks for one |
| `before`, `after` | Number of rows per table: added, changed |

### 11.2 Record

What a part did, sent to the collector of the watch while it happens. IDs, codes, sizes, times and hashes; never names, numbers of phones or accounts, or content.

| Field | Content |
|---|---|
| `seq`, `prev` | Number within the instance, hash of the record before |
| `at`, `part`, `instance` | |
| `kind` | `start`, `stop`, `call`, `denied`, `read`, `change`, `key`, `permit`, `outside`, `staff`, `config`, `signal`, `decoy` |
| `op`, `peer` | Operation and the other side; for `signal` its code from [security](../security.md) §5 |
| `subjects` | IDs concerned, at most 20, otherwise their number |
| `purpose` | For `read` of personal data |
| `result`, `size` | Code; bytes or rows |
| `cause` | For `change` |

Every second an instance signs a mark: last `seq`, hash, time. A missing number, a wrong hash or a missing mark is an alarm.

## 12. Root and witness

Each minute every part with a chain (ledger, audit log, configuration, guard, staff access, records) hands its last hash to the watch as a root statement: `chain`, `n`, `count`, `head`, `prev`. The watch joins the roots of a cell into one hash tree, signs it, stores it in the archive and has it signed by a second place under another administration (`wallet-witness`). A root is never replaced. Two different roots with the same number prove a break-in.

## 13. Proof classes

A class says whose word is needed before a movement counts as genuine. "Exit" marks movements that need a permit.

### 13.1 Classes

| Class | Evidence | Checked in addition |
|---|---|---|
| `person` | Approval of the paying person (§2 or §3); for `approve+` two different proofs | The content, computed again from the movement, equals the signed bytes |
| `company` | Approvals of as many different users as the rule of the company asks; the rule itself is approved by its administrators. Where the rule allows software to pay: its statement (§2.6) | Rule version, users, amount step; for software also destination and daily amount |
| `mandate` | The mandate and its approval | §5 |
| `code` | Approval that made the payer code; for cash also the confirmation of the agent | Purpose, ceiling, receiver, used once |
| `inbound` | Inbound statement of the connector (§8.1) | Later the statement of the bank or network; until then the limits of [watch](../modules/watch.md) §4.3 |
| `debit` | Statement `debit` of the network (§8) for a debit without a mandate of the customer. Only where law or scheme oblige the institution ([W-0020](../adr/w-0020-every-country.md)) | Switch in the policy of the guard; ceiling for each debit and day; block list of the person, signed by the person; payee and mandate reference |
| `card` | Statement of the card connector for this request (§8) | Limits per card and institution; clearing file |
| `origin` | Inbound statement of the original payment | Destination equals the origin, sum not above the original |
| `rule` | Version of the signed rule and its inputs | Computed again by the watch; daily ceilings per type |
| `staff` | Two staff signatures over the same content; for an item of a signed list also its path (§5) | Rights, different persons, content equal to the movement, second look (§4) |

### 13.2 Movement types

| Movement types | Class | Exit |
|---|---|---|
| `own_transfer`, `fx_conversion`, `savings_withdrawal`, `deposit_open`, `loan_cancellation` | `person`, `mandate` | — |
| `p2p_transfer`, `savings_contribution`, `group_contribution`, `loan_repayment`, `loan_recovery` | `person`, `company`, `mandate` | — |
| `claim_transfer` | `person` of the sender, or of the agent who pays from the float; the claim: `person` of the receiver, who has a wallet by then | — |
| `merchant_payment` | `person`, `company`, `mandate`, `code` | — |
| `cash_in`, `float_transfer` | `person` of the agent | — |
| `cash_out` | `person` of the customer over the exact amount and outlet; or `code` of the customer with `person` of the agent over the exact amount | `cash` |
| `bank_transfer_out`, `account_transfer`, `float_withdrawal` | `person`, `company`, `mandate` | `bank` |
| `instant_out` | `person`, `company`, `mandate` | `network` |
| `network_debit` | `mandate`; `debit` where the policy allows it | `network` |
| `currency_replacement` | `rule`, with the pack that names the law | — |
| `remit_out` | `person`, `company` | `abroad` |
| `bill_payment`, `airtime_purchase`, `prepaid_purchase` | `person`, `company`, `mandate` | `biller` |
| `partner_payment` | `person`, `mandate` | — |
| `bulk_payment` | `company` over the container; each item with its path | as the item |
| `settlement_payout` | `rule` to the registered payout account; above `guard.staffStep` in addition `staff` over the batch or a list that contains it | `settlement` |
| `refund` | `person` or `company` of the merchant; outside in addition `origin` | `network` or `card` where outbound |
| `loan_disbursement` | `person` for the contract, with `rule` or `staff` for the decision | `bank` or `settlement` where outbound |
| `bank_transfer_in`, `float_topup` | `person` where the wallet system starts the debit, otherwise `inbound` | `bank` where it starts the debit |
| `instant_in`, `remit_in`, `debit_collect`, `merchant_payment_in`, `card_topup`, `partner_payout`, `return`, `chargeback` | `inbound` | — |
| `card_withdrawal` with a code | `person` over the exact amount, total and end of the order | `card`, for the `approve` to the machine |
| `card_payment`, `card_withdrawal` with a card | `card` | `card` |
| `online_approval` (no movement: the holder approves an online card payment) | `person`, with the statement `card` of the request | `card` |
| `fee`, `interest`, `loan_provision`, `commission_credit`, `commission_payout`, `promotion_credit`, `points_earn`, `dormancy_transfer`, `debt_recovery`, `probe` | `rule` | — |
| `points_redeem`, `group_payout` | `person`; for a group the members its rule asks for | — |
| `deposit_close` | `person`, or `rule` at the end of the term to the wallet of the owner | — |
| `dispute_credit`, `dispute_credit_back` | `rule` below the limit of `support`, otherwise `staff` | — |
| `reversal`, `adjustment`, `loan_writeoff` | `staff` | — |
| `network_settlement`, `network_cost`, `income_withdrawal` | `staff`, to a registered account | `settlement` |

**Connected mode.** The balances of customers lie in a system outside the cell. Every movement that changes a wallet therefore needs a permit of the exit `wallet` for its posting there, in the class of its row, also `inbound`; a second permit follows where the row names an exit ([guard](../modules/guard.md) §4.9).

A new movement type names its class in its definition. A definition without a class is refused.

## 14. Requirements

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PRF-001` | Every part **MUST** check a statement itself in the order of §1.1 and refuse one with an unknown or missing member, a foreign `typ`, `iss`, `aud`, `cell` or `env`, a key registered for another `typ`, or a `jti` seen before. | U, P, S | High | WIP |
| `PRF-002` | Building and checking of statements, the canonical form and the functions of §1.3 **MUST** exist once, in a library without network, storage, clock or unsafe code, with test vectors that run in the backend, in the WebAssembly functions of the plugins, and against the runtime and the USSD gateway of the platform. | U, P, C | High | WIP |
| `PRF-003` | The canonical form **MUST** be unique: for every accepted input, reading and writing again **MUST** give the same bytes, and any other form of the same content **MUST** be refused. | P, S | High | WIP |
| `PRF-004` | `identity` and the guard **MUST** each check the signature of the phone or the PIN proof themselves, with the challenge of §2.2 computed by themselves. A mark, header or claim that says "verified" **MUST NOT** replace the check. | S, R | High | WIP |
| `PRF-005` | An approval key and a phone key **MUST** be accepted only with an enrolment as in §2.3, whose PIN proof names their thumbprints. A key without it **MUST** be refused, also when the assertion of the platform names it. | S, E | High | WIP |
| `PRF-006` | The content of a confirmation **MUST** be made only by the function `content`. A part that checks it **MUST** compute the content again from the facts it is about to act on and compare the bytes; if one byte differs, then it **MUST** refuse. | P, U | High | WIP |
| `PRF-007` | An approval **MUST** count for one use only: the ID in `ref` is marked as used in the transaction of its first use, in `identity` and again in the guard. | P, F, S | High | WIP |
| `PRF-008` | A staff signature **MUST** be checked by the part that acts on it, against its own copy of the staff key list, for the exact digest of what will be done. Two signatures of one person, or of the person who prepared the content, **MUST** count as one. | S, U | High | WIP |
| `PRF-009` | A connector program and its gate **MUST** each refuse a request marked `value` without a valid instruction and a valid permit that fit each other and the request, with the detail `PERMIT_INVALID`. Nothing **MUST** reach the external system. | C, S | High | WIP |
| `PRF-010` | When a statement of the type `wallet-stop` with a higher number arrives, a part **MUST** act on it within 1 s and confirm it. A gap in the numbers **MUST** be treated as a stop of the whole scope until the missing orders are read. | F, S | High | WIP |
| `PRF-011` | A change of data without a cause, or with a cause that does not fit its rows, **MUST** be refused by the database for all parts, and **MUST** raise an alarm in the watch when it appears nevertheless. | I, S | High | WIP |
| `PRF-012` | A record **MUST NOT** contain a name, a number of a phone, account, card or document, an address, a text of a person or a secret. The type of a record **MUST** make this impossible to compile. | U, S | High | WIP |
| `PRF-013` | Every movement type **MUST** have a proof class of §13. The build **MUST** compare the table with the delivered definitions and fail on a difference. | U | High | WIP |
| `PRF-015` | An approval with a PIN from the app **MUST** carry the signature of the enrolled phone key over the same signed bytes. `identity` and the guard **MUST** refuse it otherwise. | S, U | High | WIP |
| `PRF-016` | A pass **MUST** be accepted for at most 60 s, for its operation and content, with a nonce not seen before by the first part that changes something. | S, P | High | WIP |
| `PRF-017` | The page of a confirmation on USSD is written by one function and written again by every part that checks it. Replaced by `PRF-018` and `PRF-020`: content and release are checked, not the text. | P, S, U | High | WITHDRAWN |
| `PRF-018` | On USSD the gateway **MUST** bind the PIN to the content and to the text that it has written and sent itself, never to a text or hash that somebody else names. `identity`, the engine and the guard **MUST** each compute the content for the channel `ussd` again from the facts they act on, and **MUST** refuse if one byte differs. | P, S, U | High | WIP |
| `PRF-019` | Every `act`, row, `type` and `code` **MUST** stand in a closed list of the library of `PRF-002`, and a content with another one, or with a value not in the form of its type, **MUST** be refused. A content **MUST NOT** hold a title, a label, a sentence or a language. The build **MUST** fail for a movement type that a person can confirm, or a declaration of an operation, without an act. | U, P, S | High | WIP |
| `PRF-020` | `identity` and the guard **MUST** each refuse evidence whose release does not stand on the part's own copy of the approved list, is stopped, or does not have the named language. `shown` **MUST** be stored with the evidence. | S, U | High | WIP |
| `PRF-021` | The PIN service **MUST** refuse an enrolment whose content names another phone key than the envelope, and the page that starts it **MUST** open no confirmation if a thumbprint in the content is not that of the runtime. | S, E | High | SPEC |
| `PRF-022` | `identity` **MUST** open a session on USSD, and the PIN service an envelope of one, only with a valid statement `wallet-ussd-input` of the right `kind` for this session and this number or envelope. | S, P | High | WIP |
| `PRF-014` | Every type of statement **MUST** carry its algorithm and key ID and be ready for a second signature by another method, so that a method can be replaced without a new form. | U, R | Medium | WIP |

## 15. Acceptance examples

| ID | Given | When | Then |
|---|---|---|---|
| `PRF-001/a` | A valid permit of the cell of bank A | It is presented to a connector program of bank B | It is refused because of `cell`, before its content is read |
| `PRF-003/a` | A content with the same members in another order | It is checked | It is refused as not canonical, although the signature fits its bytes |
| `PRF-004/a` | A taken-over gateway sends an assertion that says "approved" with an invented signature | `movement.Submit` runs | The answer is `WLT-0012`, a security event names the gateway, and no movement exists |
| `PRF-004/b` | A customer has confirmed a content in the cell `test` of the same institution | The evidence is sent to the cell `live` | Refused: the challenge computed with the ID of the cell `live` differs, so the signature does not fit |
| `PRF-005/a` | A taken-over gateway reports a new approval key of the attacker for the phone of a customer | The attacker signs a payment with it | The key has no PIN proof; `identity` and the guard refuse |
| `PRF-006/a` | A quote of ETB 500 to `+251 911 223 344` with a fee of ETB 5 | The content is written | `act` is `payment_send`; the values are `500.00 ETB`, `+251911223344`, the name, `confirmed`, `5.00 ETB`, `505.00 ETB`; no title, label or language is in it |
| `PRF-006/b` | A taken-over engine showed the customer `+251911223344` and sends an instruction for another number | The guard computes the content from the instruction | The bytes differ and no permit is given |
| `PRF-006/c` | A taken-over engine sends the act `payment_in` for a payment to somebody else | The customer confirms it and the instruction reaches the guard | The act computed from the movement type is `payment_send`; no permit is given |
| `PRF-007/a` | An approved quote was paid | The same evidence is sent with a new movement by a taken-over engine | The guard has marked the quote as used and gives no permit |
| `PRF-008/a` | A staff member approved a change of a fee to 1% | The content is changed to 0% after the approval | The digest differs and the change is not activated |
| `PRF-009/a` | A correct instruction for ETB 500 and a permit for ETB 500 | The request to the connector says ETB 5,000 | The program answers `PERMIT_INVALID` and the simulator of the network has received nothing |
| `PRF-010/a` | Order 41 was read | Order 43 arrives | The scope of 43 is stopped, and the whole cell is held until order 42 is read |
| `PRF-018/a` | A payment of ETB 500.00 to `+251911223344` with a fee of ETB 5.00 in Amharic | The gateway writes the page | It is longer than 70 characters in UCS-2: the first page holds amount, number and masked name, the second fee, total and the request for the PIN; the same content gives the same two pages again |
| `PRF-018/b` | A taken-over engine shows `+251911223344` and pays to another number whose owner has the same masked name | The customer enters the PIN; the instruction reaches the guard | The content of the guard names the other number, the bytes differ, and no permit is given |
| `PRF-019/a` | A content with a row of the type `amount` and the value `1,250.00 ETB` | It is checked | Refused, because the form of an amount has no groups |
| `PRF-020/a` | Correct evidence whose `shown` names a release that the institution has not approved | It reaches `identity`, and later the guard | Both refuse, although signature and content are right; the watch gets a signal |
| `PRF-021/a` | A taken-over `identity` answers a registration with the thumbprint of an approval key of its own | The page compares it with the runtime | No confirmation is opened. With a false phone key the PIN service refuses as well, because the envelope names the true one |
| `PRF-022/a` | A taken-over USSD server of the platform asks for a session of a number that nobody has dialled from | `identity.StartUssdSession` runs | Refused: there is no statement `start` of the gateway |

## 16. Decisions taken here

| Decision | Reason | How to change it |
|---|---|---|
| The platform signs a content it does not understand | It serves any plugin; what a payment is belongs to the wallet system alone | [ADR W-0017](../adr/w-0017-neutral-platform.md) |
| The guard computes codes and values again, not the shown text | It would need every language and calendar; the runtime formats every value itself, and a translation holds only the words beside it | [ADR W-0019](../adr/w-0019-functions-of-the-platform.md) |
| The signature covers three hashes of fixed length | One form for signature, PIN proof and every channel; a part that must not see a name can check it as well | `PRF-002` |
| The PIN service compares the two entries of a new PIN | Plugin and gateway pass on only envelopes and never compare a PIN | §3 |
| The binding of an approval key is confirmed with the PIN | The PIN is the one secret that neither the platform nor the engine can see | `PRF-005` |
| The destination stands in full on USSD, the name masked | Two people can have the same masked name, but not the same number | `PRF-018` |
| Statements are JSON Web Signatures | Connectors are written in several languages, and every language has a library for them | Decision record |
| Compact list of strings instead of numbers in payloads | One canonical form without rules for numbers | — |
| The permit repeats amount, connector and key | A connector needs no understanding of the rest | — |
| A pass is the canonical object of `token`, `op`, `bh`, `iat`, `nonce`, `sig`; the signature covers `wallet pass 1`, a zero byte and the same object without `sig` | §2.4 names the members, not their bytes; a fixed prefix keeps the signature from counting elsewhere | Vectors of the platform's runtime |
| A part that is asked for another operation than that of the pass does not compare `bh` with what it receives; the module compares where the two name the same thing | It does not receive the content of the request and should not | `ARC-087` |
| A pass of an operation that changes nothing, or of which that is not known, never leads to a change | A request to see something cannot be turned into one to do something | §2.4 |
| A nonce counts once for the operation of the pass; a step below is accepted again only with the same idempotency key | A repeat of a step is needed (`ARC-098`), a second effect is not | `PRF-016` |
| On USSD the assertion must cover the bytes that the phone would have signed; a menu without PIN gives no session | Operation, time and nonce would otherwise be anybody's words | §2.5 |
| A module that runs in a process of its own has the identity `service/<module>` or `staff/<module>`; `operations` does not call `reporting` | The part `business` and the module of that name must differ; the two "every module" rows are otherwise a cycle (`ARC-004`) | Module map |
| Each module of an instance has a chain of its own, named `<instance>.<module>`, and the database holds its head | Modules have schemas of their own; a chain cannot begin again or lose a record that the watch lacks | Decision record |
| The head of a chain is locked last: a record is the last statement of its transaction | One order of locks | — |
| Above 1,000,000 records that wait, work is refused; signals and the stop have 1,000,000 more | A full disk must not end in changes without a record | Table `kit_record_limit` |
| A record of a signal also carries principal and trace | `SCR-120` | — |
| A trace begins at the edge with a new ID; an ID from outside is never taken over | It could join two persons | `QLT-040` |
| The public key of a pass is its member `key`, which `sig` does not cover | Every way that carries a pass carries the key with it | §2.4 |
| A pass without a token is taken for `identity.BlockAccess` and `identity.CompleteSignIn` alone | §2.4 | W-0022 no. 2, 6 |
| `party.CheckRight` is asked for the rights that the declaration names; for an operation that only reads and names none it is asked for `view`; a change that names none is refused to who acts for another | There is nothing that could be asked, and an unknown right is no right | `PTY-061` |
| A part without the file of its purposes refuses every call without a person to a module of the vault; `party.CheckRight` needs no rule, as the module map opens it to every module and it answers with a relation alone. No document registers rates yet, so no rule comes with the source | Stricter reading; a rate that nobody has decided is none | `ARC-088` |
| A request names an approval of another phone in the header `wallet-approval` (an `apr_` ID), only beside the own pass of a person. The ID is no evidence: it counts only after `identity.VerifyApproval` has checked it for the content that the acting part computed, one use, same person and session | `identity` §4.7 | — |
| The content of an operation with a mark is made by the program from a declaration of its own (`Marked`), and `identity.VerifyApproval` is asked by the module of the operation itself, without the pass: the register of calls has no line for it, so `identity` does not see the session | `ARC-036`; an operation without a declaration gets no approval | Line in the register of calls; the declaration from the generator |
