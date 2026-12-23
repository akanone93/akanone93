# Proofs and Signed Statements (`PRF`)

Every object that one part signs and another part checks. The phone, the PIN service, the engine, the guard, the connectors, the staff access module and the watch use the forms of this file and no others. The parts themselves are described in [architecture](../architecture.md).

**The idea.** A part never believes another part. It believes a signature of the person or the part whose word is needed, checked by itself, over exactly the content it is about to act on.

## 1. Common rules

### 1.1 Statement

A statement is a JSON Web Signature in compact form.

| Part | Rule |
|---|---|
| Header | `alg`: `ES256`, or `EdDSA` with Ed25519 where the key service offers it. `kid`: name of the key. `typ`: one of §1.2. Nothing else |
| Payload | Canonical form: a JSON object, members sorted by their bytes, no white space, UTF-8, every value a string or a list of strings, no empty values, no member twice |
| `iss` | Identity of the part that signs, for example `spiffe://cel_01jv….live/guard` |
| `aud` | Identities of the parts that may use it |
| `cell`, `env` | The cell and `test` or `live` |
| `iat`, `exp` | Instants with milliseconds |
| `jti` | ID of the statement, never used twice |

A receiver checks in this order and stops at the first fault: size, form, `typ`, `kid` known for this `typ` and this `iss`, signature, `aud`, `cell`, `env`, times, `jti`. Only then it reads the rest. An unknown member, a missing member or another form makes the statement void.

One key signs one `typ`, for one cell. The keys are listed in [security](../security.md) §3.

### 1.2 Types

| `typ` | Signed by | Read by | Section |
|---|---|---|---|
| `wallet-session` | `identity` | Every part that serves a person | §2.4 |
| `wallet-pin-proof` | PIN service | `identity`, guard, tap of the watch | §3 |
| `wallet-ussd-input` | `ussd` | PIN service | §2.5 |
| `wallet-software` | Software of a company | `business`, `engine`, guard | §2.6 |
| `wallet-instruction` | `engine` | Guard, connector programs, gates | §6 |
| `wallet-permit` | Guard | `engine`, connector programs, gates, app of an agent, tap | §7 |
| `wallet-connector` | Connector program | `engine`, guard, tap | §8 |
| `wallet-gate` | Gate | Guard, watch | §8.4 |
| `wallet-cover` | Watch | Guard | §9 |
| `wallet-stop` | Watch | Every part | §10 |
| `wallet-root`, `wallet-witness` | Each part that keeps a chain; second place | Watch, archive, auditors | §12 |
| `wallet-staff-session` | `staff` | Every part that serves staff | §2.4 |
| `wallet-staff-keys` | Two custodians | Every part that checks staff signatures | §4 |

### 1.3 Fixed texts

What a person confirms is written by functions, not by hand. The same facts always give the same bytes, so a part that checks a confirmation does not read the text; it writes the text again and compares.

| Function | Makes | Example |
|---|---|---|
| `money_text` | Digits in groups of three with a narrow space, a point, all decimals of the currency, a space, the currency code | `1 250 000.00 ETB` |
| `account_text` | Text of a destination from its machine form | below |
| `rhythm_text` | Rhythm, number and end of a repeated payment in the language of the person | `Every month, 12 times, until 2027-12-31` |
| `date_text` | `YYYY-MM-DD`, with the date of the person's calendar in brackets where it differs | `2026-12-22 (2019-04-13)` |
| `confirmation` | The complete content of §2.1 from kind, facts, names and language | §2.1 |
| `ussd_page` | The text of the last page on USSD from the same facts | §2.5 |

| Machine form | `account_text` |
|---|---|
| `phone:+251911223344` | `+251 911 223 344` |
| `number:471930582684`, a wallet of this institution | `4719 3058 2684` |
| `held:<ID>`, a loan, goal, deposit or group of this institution | Last six characters of the ID in capitals: `4T2 X9P` |
| `origin:K7QM4T2X9PC`, a refund to the origin of this payment | `K7QM-4T2X-9PC`. A merchant is never shown the number of the payer |
| `bank:CBETETAA:1000123456789` | `CBETETAA 1000123456789` |
| `wallet:<provider>:+2348012345678` | `<provider> +234 801 234 5678` |
| `biller:bil_…:<customer number>` | `<short code of the biller> <customer number>` |
| `merchant:mer_…:til_…` | `<number of the till>` |
| `agent:agt_…` | `<number of the outlet>` |
| `card:<reference>` | `•••• 4821` |
| `partner:ptn_…:<reference>` | `<short code of the partner> <reference>` |

Every endpoint of [movement](../modules/movement.md) §2.3 that a person can confirm has one of these forms; an endpoint without a form is refused. Except for `held` and cards, the text is never shortened or masked in a confirmation: the person must be able to compare it. The pages of loans, goals, deposits and groups show the same six characters beside the name. Titles and labels come from one table with every language of the release, which is reviewed like code and belongs to the same library.

## 2. Confirmation by a person

The confirmation is made on the phone by the plugin platform. The platform does not know what it is about. It gets a content and a challenge, shows title and every row, asks for biometrics, signs the challenge and exactly the bytes of the content with the approval key in secure hardware, checks its own signature, and passes the evidence on. Only the wallet system knows that the rows mean a payment.

The wallet system checks the evidence again, twice: in `identity` before the movement starts, and in the guard before money leaves.

### 2.1 Content

The content is called `approval_summary` in every interface. It is a canonical object (RFC 8785). Every single value is a string; numbers do not occur.

| Member | Content |
|---|---|
| `v` | `1` |
| `title` | What happens, for example `Send money` |
| `rows` | List of `key`, `label`, `value`; at most 10. All are shown, in this order |
| `ref` | Quote, container, mandate or approval ID |
| `hash` | SHA-256 of a document, file or tree of items, where there is one |
| `until` | Instant after which the confirmation is void |
| `lang` | Language of the texts |

| Kind | Rows (`key`) |
|---|---|
| Payment | `amount`, `to_name`, `to_account`, `name_check`, `charges`, `total`; `date` where it is not today; `from` where the person acts for a company, an outlet or a child |
| Payment with exchange | In addition `received`, `rate` |
| Container of payments | `count`, `total`, `file`; `hash` is the root of the items (§5) |
| Mandate | `to_name`, `to_account`, `most` (largest amount of one execution), `rhythm` |
| Change | `subject`, `new_value`, and `old_value` where it helps |
| Document | `document`, `pages`; `hash` is the hash of the document |
| Payer code | `purpose`, `most`, and `to_account` where only one place may use it |
| Online card payment | `card` (last four digits), `amount`, `to_name` (name of the shop as the processor sent it), `country`, and `total` in the currency of the card where it differs |
| Phone | `phone`, `keys` (thumbprints, §2.3) |

`to_name` is the name that the receiving side gave. `name_check` says whether the name was confirmed, differs from what the person typed, or could not be checked. Names and the words of a person are the only parts that a checking function cannot compute. The name of an outside payee is compared with the signed payee statement of §8.2, every other one with the value stored with the quote.

### 2.2 Evidence

| Member | Content |
|---|---|
| `method` | `signature` |
| `content` | The exact bytes that were shown and signed |
| `challenge` | 32 bytes: `SHA-256("wallet person 1" ‖ 0x00 ‖ cell ID ‖ 0x00 ‖ content)`. The package `wallet_identity` computes it on the phone, and each part that checks computes it again. It ties the signature to one cell and to this purpose. A confirmation happens once because `ref` is used once, not because of the challenge, so no call to the platform's server is needed |
| `signature` | 64 bytes, ES256 over `challenge` followed by `content` |
| `key` | Thumbprint (RFC 7638) of the approval key |
| `device` | Device ID of the platform |

`identity` stores evidence encrypted for the person and, sealed, for the watch. The guard stores its hash. The movement names the hash in its cause (§11).

The check needs the public key. It comes from the enrolment of §2.3, never from the request and never from the platform at the moment of the payment.

### 2.3 Enrolment of the keys of a phone

A phone has two keys that matter here. The **approval key** belongs to the platform's runtime and signs only after biometrics. The **phone key** belongs to `wallet_identity`, lies in the same secure hardware, needs no prompt and signs every request.

1. The package `wallet_identity` reads the public key of the approval key from the runtime **on the phone**, and makes the phone key.
2. It shows a content of the kind "phone" with the model of the phone and the thumbprints of both keys.
3. The customer enters the PIN. The sealed envelope binds the PIN to the hash of this content, so the PIN proof of §3 names exactly these keys.
4. `identity` stores public keys, content and PIN proof, and passes them to the guard, which checks them itself and enters the keys into its own register.

A key that somebody on a server puts in place of the real one has no PIN proof and is worth nothing. For a further phone the same rules hold; the proofs that a new phone needs besides the PIN are those of [identity](../modules/identity.md) §4.6.

### 2.4 Pass of a request

Every request of the app carries a pass, made by `wallet_identity` and checked by every part that works on the request.

| Member | Content |
|---|---|
| `token` | Session token of the person; it names the phone key |
| `op`, `bh` | Operation and SHA-256 of the content |
| `iat`, `nonce` | Time; 16 random bytes |
| `sig` | Signature of the phone key over the members above |

The **session token** is a statement of the type `wallet-session`, signed by `identity`:

| Member | Content |
|---|---|
| `sub`, `sid` | Party ID, session ID |
| `role`, `for` | Role; party or outlet for which the person acts, or empty |
| `cnf` | Thumbprint of the phone key, or of the browser key of a company user. On USSD the ID of the operator's session |
| `chan` | `app`, `ussd`, `business`, `partner` |
| `way`, `at` | How the person signed in (`pin`, `device`, `key`, `code`, `none` for a USSD menu without PIN), and when |
| `exp` | 5 min after `iat` |

The token of staff is the type `wallet-staff-session`, signed by `staff`, with `sub` as a staff ID, `cnf` as the browser key and `sid`. It names no right.

A pass is valid for 60 s and for the operation it names, with the calls to other parts that belong to this operation by the generated call table. A part that is taken over can therefore only do for a person what this person is asking for at this moment. Browsers of staff and companies make the same pass with a key that the browser cannot give away.

### 2.5 Confirmation on USSD

A simple phone has no key and shows a page of plain text. The evidence is this text and a PIN proof over it:

| Member | Content |
|---|---|
| `method` | `pin` |
| `page` | The text, byte for byte as the part `ussd` sent it, in UTF-8. Where it needed two pages, both, joined by a line feed |
| `ref`, `lang` | As in §2.1 |
| `to_name`, `name_check` | Only with a payee: the name that the receiving side gave, and whether it was confirmed |
| `pin_proof` | Statement of §3 with `channel` `ussd` |

`sh` of this statement is `SHA-256("wallet page 1" ‖ 0x00 ‖ cell ID ‖ 0x00 ‖ ref ‖ 0x00 ‖ page)`. The part `ussd` computes it from the text that it has really sent and from the reference that the page carries, and seals it together with the PIN. If somebody on the way changes text or reference, then the PIN confirms nothing.

The function `ussd_page` writes the text of every page that asks for a PIN. Its words come from the same table as the titles and labels of §1.3.

| Kind | Parts in their order | Example |
|---|---|---|
| Private pages | Fixed text | `Enter PIN to see this page` |
| New PIN | Three fixed texts | `Choose a new PIN`, `Enter the new PIN again`, `Enter the present PIN` |
| Payment | Title, `amount`, `to_account`, `to_name`, `name_check` unless the name is confirmed, `charges` and `total` unless the charges are zero | `Send 500.00 ETB to +251911223344 Al* Be*. Fee 5.00. Total 505.00 ETB. Enter PIN` |
| Payer code | Title, `purpose`, `most`, `to_account` where only one place may use it | `Code for cash, up to 500.00 ETB, at 104233. Enter PIN` |
| Change | `subject`, `new_value` | `New assistant +251911223344. Enter PIN` |
| Loan offer, of the kind "Document" | Title, amount, amount to pay back, last day. The hash of the contract belongs to `ref` | `Loan 500.00 ETB. Pay back 550.00 ETB by 2027-01-31. Terms by SMS. Enter PIN` |

- Values stand without spaces inside, and `•` is written `*`, because the character set GSM-7 has neither the narrow space nor the point. If one character of the text is outside GSM-7, then the page is sent in UCS-2.
- The destination is never shortened, because the person has to compare it. The name of a person is masked ([types](types.md) §4), because the page appears before the PIN. The name of a shop, biller, outlet, partner, own goal or own group is not masked, but ends after its 20th character with `*` if it is longer.
- A page has at most 182 characters in GSM-7 or 70 in UCS-2. If the text is longer, then the function divides it before `charges`, or where there are none before the request for the PIN: the first page ends with the choice to go on, the second asks for the PIN. A text that does not fit on two pages cannot be confirmed on USSD (`WLT-2475`). The division belongs to the function, so that every part gets the same bytes.
- No other kind can be confirmed on USSD (`WLT-2475`).

**The purpose comes from the page.** The part `ussd` seals with the purpose `approve` after a page with a reference, with `view` or `change` after one of the fixed texts, and refuses to send any other page that has a secret input. Whoever serves the menus can therefore not use a PIN for something that its owner has not read.

**The maker is proven.** Anybody can seal something to a public key. Each envelope of the part `ussd` travels with the statement `wallet-ussd-input`, with the members `session` (ID of the USSD session) and `envelope` (SHA-256 of the envelope). Without it the PIN service opens no envelope of a USSD session. So digits count only if they were typed on the operator's line.

### 2.6 Payment by company software

Where the rule of a company lets software pay without a person (`BUS-102`), the software makes the confirmation: a statement of the type `wallet-software`, signed with the registered key of the technical user, the same that signs its requests.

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

It names facts and no text, because no person reads it. `business`, the engine and the guard compare each member with the payment; the guard also checks that the destination is one that the administrators have confirmed, adds the amount to the day, and accepts each `jti` once.

## 3. PIN proof

The PIN service answers a right PIN with a statement. A wrong PIN gives no statement.

| Member | Content |
|---|---|
| `sub` | Party ID |
| `purpose` | `approve`, `change`, `sign_in`, `view` |
| `sh` | SHA-256 of the content bytes; for a confirmation on USSD the hash of §2.5; for `sign_in` and `view` the hash of the session ID; for `change` see below |
| `channel` | `app`, `ussd` |
| `device` | Device ID, or the ID of the USSD session |
| `pin_set` | Instant at which the present PIN was set |
| `pin_way` | How it was set: `first`, `changed` (with the old PIN), `recovered` |
| `exp` | 5 min after `iat` |

**New PIN.** The envelope with the new PIN names the hash of the ID of the session, registration or recovery. The envelope with the present PIN is made after it and names the hash of the envelope with the new one. A part between the person and the PIN service can therefore not put a PIN of its own in place of the new one.

Evidence of an approval with a PIN has `method` `pin`, `content`, the statement, and from the app also the signature of the phone key over challenge and `content` as in §2.2. The PIN alone, or a taken-over PIN service alone, is therefore not enough. On USSD there is no key on the phone: the evidence is that of §2.5, and the low caps of [guard](../modules/guard.md) §4.5 apply.

The PIN service sets a PIN without the old one only against the proofs of a recovery, which it checks itself ([identity](../modules/identity.md) §4.6). It then sends the guard the new `pin_set`, so that the quiet period of [guard](../modules/guard.md) §4.4 starts, whatever `identity` says.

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

The public keys come from the **staff key list**: entries of staff ID, credential ID, public key, rights that concern money or protection, first and last day. Each entry is added or ended by a content of the kind `access`. Each part that checks staff signatures keeps its own copy of the list and checks every new entry itself:

| Entry | Signatures that count |
|---|---|
| List of a key ceremony | Two custodians |
| First two keys of a person | Two access administrators, one of whom met the person. Accepted only for a person ID that the list has never held |
| Further key of a person | An active key of the same person and one access administrator |
| Role, assignment | Two access administrators, the approving one in the safety console, and `staff.loosenWait` |
| End of a key, assignment or person | One access administrator, for a key also the person, or a stop order. Acts at once, and the entry never returns |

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

The gate signs what really went out and came in: `instruction`, `permit`, `request_hash`, `answer_hash`, `status` (value of the registered status field), `sent_at`, `answered_at`. The messages themselves are stored encrypted for the watch. A connector program that invents, hides or changes a message contradicts its gate.

## 9. Cover

How much money of an account is proven. The watch computes it from proven movements only and sends it to the guard.

| Member | Content |
|---|---|
| `n` | Number of the batch, without gaps |
| `permits` | Number of the last permit of the guard that is contained in the amounts |
| `accounts` | List of `<ledger account>/<owner>/<proven available amount>/<sequence of the last line counted>` |

## 10. Stop order

| Member | Content |
|---|---|
| `jti`, `n` | `stp_` ID; number of the order, rising without gaps for each cell |
| `action` | `stop`, `tighten`, `lift` |
| `scope` | One of: `cell`, `exit:<code>`, `connector:<id>`, `part:<name>`, `module:<name>`, `party:<id>`, `account:<id>`, `key:<kid>`, `release:<digest>` |
| `level` | For `cell`: the service level of [recovery](../recovery.md) §5 |
| `reason` | Code |
| `until` | Instant; a stop ends by itself only where the order says so |

`stop` and `tighten` act as soon as they are read. `lift` and every step to a wider level act only together with two staff signatures of the kind `stop_lift` that the receiving part checks itself.

One exception: a stop with the scope `party:<id>` and the reason `own_stop`, which the person has asked for, is also lifted by the evidence of this person: `approve+` over the content of the lift, given with a phone whose key was active before the stop. The order carries the evidence, and every receiving part checks it itself. The app of the person checks the signature of the order in the same way before it shows a stop as confirmed.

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
| `remit_out` | `person`, `company` | `abroad` |
| `bill_payment`, `airtime_purchase`, `prepaid_purchase` | `person`, `company`, `mandate` | `biller` |
| `partner_payment` | `person`, `mandate` | `partner` |
| `bulk_payment` | `company` over the container; each item with its path | as the item |
| `settlement_payout` | `rule` to the registered payout account; above `guard.staffStep` in addition `staff` over the batch or a list that contains it | `settlement` |
| `refund` | `person` or `company` of the merchant; outside in addition `origin` | `network` or `card` where outbound |
| `loan_disbursement` | `person` for the contract, with `rule` or `staff` for the decision | `bank` or `settlement` where outbound |
| `bank_transfer_in`, `float_topup` | `person` where the wallet system starts the debit, otherwise `inbound` | `bank` where it starts the debit |
| `instant_in`, `remit_in`, `merchant_payment_in`, `card_topup`, `partner_payout`, `return`, `chargeback` | `inbound` | — |
| `card_payment`, `card_withdrawal` | `card` | `card` |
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
| `PRF-001` | Every part **MUST** check a statement itself in the order of §1.1 and refuse one with an unknown or missing member, a foreign `typ`, `iss`, `aud`, `cell` or `env`, a key registered for another `typ`, or a `jti` seen before. | U, P, S | High | SPEC |
| `PRF-002` | Building and checking of statements, the canonical form and the functions of §1.3 **MUST** exist once, in a library without network, storage, clock or unsafe code, with test vectors that run in Rust and Dart. | U, P, C | High | SPEC |
| `PRF-003` | The canonical form **MUST** be unique: for every accepted input, reading and writing again **MUST** give the same bytes, and any other form of the same content **MUST** be refused. | P, S | High | SPEC |
| `PRF-004` | `identity` and the guard **MUST** each check the signature of the phone or the PIN proof themselves, with the challenge of §2.2 computed by themselves. A mark, header or claim that says "verified" **MUST NOT** replace the check. | S, R | High | SPEC |
| `PRF-005` | An approval key and a phone key **MUST** be accepted only with an enrolment as in §2.3, whose PIN proof names their thumbprints. A key without it **MUST** be refused, also when the assertion of the platform names it. | S, E | High | SPEC |
| `PRF-006` | The content of a confirmation **MUST** be written only by the function `confirmation`. A part that checks it **MUST** compute the content again from the facts it is about to act on and compare the bytes; if one byte differs, then it **MUST** refuse. | P, U | High | SPEC |
| `PRF-007` | An approval **MUST** count for one use only: the ID in `ref` is marked as used in the transaction of its first use, in `identity` and again in the guard. | P, F, S | High | SPEC |
| `PRF-008` | A staff signature **MUST** be checked by the part that acts on it, against its own copy of the staff key list, for the exact digest of what will be done. Two signatures of one person, or of the person who prepared the content, **MUST** count as one. | S, U | High | SPEC |
| `PRF-009` | A connector program and its gate **MUST** each refuse a request marked `value` without a valid instruction and a valid permit that fit each other and the request, with the detail `PERMIT_INVALID`. Nothing **MUST** reach the external system. | C, S | High | SPEC |
| `PRF-010` | When a statement of the type `wallet-stop` with a higher number arrives, a part **MUST** act on it within 1 s and confirm it. A gap in the numbers **MUST** be treated as a stop of the whole scope until the missing orders are read. | F, S | High | SPEC |
| `PRF-011` | A change of data without a cause, or with a cause that does not fit its rows, **MUST** be refused by the database for all parts, and **MUST** raise an alarm in the watch when it appears nevertheless. | I, S | High | SPEC |
| `PRF-012` | A record **MUST NOT** contain a name, a number of a phone, account, card or document, an address, a text of a person or a secret. The type of a record **MUST** make this impossible to compile. | U, S | High | SPEC |
| `PRF-013` | Every movement type **MUST** have a proof class of §13. The build **MUST** compare the table with the delivered definitions and fail on a difference. | U | High | SPEC |
| `PRF-015` | An approval with a PIN from the app **MUST** carry the signature of the enrolled phone key over the same content. `identity` and the guard **MUST** refuse it otherwise. | S, U | High | SPEC |
| `PRF-016` | A pass **MUST** be accepted for at most 60 s, for its operation and content, with a nonce not seen before by the first part that changes something. | S, P | High | SPEC |
| `PRF-017` | The page with which a person confirms on USSD **MUST** be written only by the function `ussd_page`. The part `ussd` **MUST** bind the PIN to the text that it has sent, never to a text or hash that somebody else names. `identity`, the engine and the guard **MUST** each write the page again from the facts they act on, and **MUST** refuse if one byte differs. | P, S, U | High | SPEC |
| `PRF-014` | Every type of statement **MUST** carry its algorithm and key ID and be ready for a second signature by another method, so that a method can be replaced without a new form. | U, R | Medium | SPEC |

## 15. Acceptance examples

| ID | Given | When | Then |
|---|---|---|---|
| `PRF-001/a` | A valid permit of the cell of bank A | It is presented to a connector program of bank B | It is refused because of `cell`, before its content is read |
| `PRF-003/a` | A content with the same members in another order | It is checked | It is refused as not canonical, although the signature fits its bytes |
| `PRF-004/a` | A taken-over gateway sends an assertion that says "approved" with an invented signature | `movement.Submit` runs | The answer is `WLT-0012`, a security event names the gateway, and no movement exists |
| `PRF-004/b` | A customer has confirmed a content in the cell `test` of the same institution | The evidence is sent to the cell `live` | Refused: the challenge computed with the ID of the cell `live` differs, so the signature does not fit |
| `PRF-005/a` | A taken-over gateway reports a new approval key of the attacker for the phone of a customer | The attacker signs a payment with it | The key has no PIN proof; `identity` and the guard refuse |
| `PRF-006/a` | A quote of ETB 500 to `+251 911 223 344` with a fee of ETB 5 | The content is written | The rows are `500.00 ETB`, the name, `+251 911 223 344`, `Name confirmed`, `5.00 ETB`, `505.00 ETB` |
| `PRF-006/b` | A taken-over engine showed the customer `+251 911 223 344` and sends an instruction for another number | The guard computes the content from the instruction | The bytes differ and no permit is given |
| `PRF-006/c` | A taken-over engine writes the title `Receive money` over a payment | The customer confirms it and the instruction reaches the guard | The title computed from the movement type is `Send money`; no permit is given |
| `PRF-007/a` | An approved quote was paid | The same evidence is sent with a new movement by a taken-over engine | The guard has marked the quote as used and gives no permit |
| `PRF-008/a` | A staff member approved a change of a fee to 1% | The content is changed to 0% after the approval | The digest differs and the change is not activated |
| `PRF-009/a` | A correct instruction for ETB 500 and a permit for ETB 500 | The request to the connector says ETB 5,000 | The program answers `PERMIT_INVALID` and the simulator of the network has received nothing |
| `PRF-010/a` | Order 41 was read | Order 43 arrives | The scope of 43 is stopped, and the whole cell is held until order 42 is read |
| `PRF-017/a` | A payment of ETB 500.00 to `+251911223344` with a fee of ETB 5.00 in Amharic | The page is written | It is longer than 70 characters in UCS-2: the first page holds amount, number and masked name, the second fee, total and the request for the PIN; rewriting gives the same bytes |
| `PRF-017/b` | A taken-over engine shows `+251911223344` and pays to another number whose owner has the same masked name | The customer enters the PIN; the instruction reaches the guard | The page of the guard contains the other number, the hash differs, and no permit is given |

## 16. Decisions taken here

| Decision | Reason | How to change it |
|---|---|---|
| The platform signs a content it does not understand | It serves any plugin; what a payment is belongs to the wallet system alone | [ADR W-0017](../adr/w-0017-neutral-platform.md) |
| The guard computes the shown text again instead of reading it | Reading free text is a source of faults; computing and comparing bytes is not | `PRF-006` |
| The binding of an approval key is confirmed with the PIN | The PIN is the one secret that neither the platform nor the engine can see | `PRF-005` |
| The destination stands in full on USSD, the name masked | Two people can have the same masked name, but not the same number | `PRF-017` |
| Statements are JSON Web Signatures | Connectors are written in several languages, and every language has a library for them | Decision record |
| Compact list of strings instead of numbers in payloads | One canonical form without rules for numbers | — |
| The permit repeats amount, connector and key | A connector needs no understanding of the rest | — |
