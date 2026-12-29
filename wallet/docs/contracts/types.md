# Shared Types and Interface Rules

Every interface of the wallet system uses these types and rules. The definitions live in `proto/wallet/v1/types.proto`; this file explains them.

## 1. Money, rates and percentages

| Type | Fields | Rules |
|---|---|---|
| `Money` | `currency_code` (ISO 4217, three letters), `minor_units` (signed 64-bit integer) | `minor_units` counts the smallest unit of the currency: 2 decimals for ETB and NGN, 0 for RWF, 3 for KWD. JSON carries the integer as a string. An amount in a request is positive; direction is given by the operation |
| `Rate` | `base`, `quote` (currency codes), `value` (decimal string, at most 12 decimals), `valid_until` | 1 unit of `base` costs `value` units of `quote` |
| `Ppm` | 32-bit integer | Parts per million: 1.5% is `15000`. Used for every percentage |
| `SessionToken` | text of 32 to 4,000 characters of base64url and dots | The signed token of a session of a person or of staff (word `session token` in a `.proto` comment). A secret: it stands in no log, error or `Debug`. `Token`, of at most 500 characters, is for page tokens and versions |
| `Points` | `Money` with a private currency code of the form `XP` plus one letter, without decimals. The codes that ISO 4217 has given away (`XPD`, `XPF`, `XPT`) are not used | Loyalty points are held in the ledger like a currency and are never exchanged for money without a movement |

- The number of decimals of a currency comes from the ISO 4217 table shipped with the release, never from the caller.
- Rounding is half-to-even at the smallest unit, once, at the end of a calculation. The parts of a split are rounded down, and the units that are left go one each to the receivers in the fixed order of the split, beginning with the first. So the parts always add up to the whole, and no part is wrong by more than one unit. The exception is exchange: the rate for the customer and the amount received are rounded down, so that changing forth and back never gives a gain.
- A calculation that keeps fractions between days (interest, profit share) stores them as a decimal with 12 places in its own module and posts only whole minor units.

## 2. Identifiers

An entity ID is a three-letter prefix, an underscore and 26 characters: a UUIDv7 in lower-case Crockford Base32. It carries no meaning besides its creation time and is safe to show to staff.

| Prefix | Entity | Prefix | Entity |
|---|---|---|---|
| `ins_` | Institution | `pty_` | Party (person or organisation) |
| `rel_` | Relation between parties | `dev_` | Device registered with the wallet system |
| `ses_` | Session | `cre_` | Credential |
| `apr_` | Approval of a transaction by a customer | `cns_` | Consent |
| `app_` | Application (onboarding, loan, agent, merchant) | `ver_` | Identity verification |
| `lac_` | Ledger account | `jnl_` | Journal |
| `hld_` | Hold | `wal_` | Wallet |
| `acc_` | Linked bank account | `mov_` | Movement |
| `qte_` | Quote | `sch_` | Schedule |
| `pye_` | Payee | `req_` | Payment request |
| `bil_` | Biller | `sbl_` | Saved biller |
| `crd_` | Card | `lon_` | Loan |
| `sav_` | Savings product instance | `grp_` | Savings group |
| `agt_` | Agent outlet | `mer_` | Merchant |
| `sto_` | Shop | `til_` | Till |
| `qrc_` | QR code | `lnk_` | Payment link |
| `biz_` | Company account | `blk_` | Bulk file |
| `inv_` | Invoice | `ptn_` | Partner |
| `mna_` | Mini app | `ofr_` | Offer |
| `msg_` | Message | `cas_` | Case |
| `cmp_` | Complaint | `dsp_` | Dispute |
| `stb_` | Settlement batch | `rec_` | Reconciliation run |
| `exc_` | Reconciliation exception | `cfg_` | Configuration version |
| `evt_` | Event | `aud_` | Audit entry |
| `rpt_` | Report | `mig_` | Migration run |
| `xac_` | Outside account | `nte_` | Private text |
| `cnv_` | Conversation with support | `ntc_` | Notice about a disturbed service |
| `cel_` | Cell (institution and environment) | `stf_` | Staff person |
| `chg_` | Change that staff sign | `mnd_` | Mandate |
| `itr_` | Instruction of the engine to an exit | `prm_` | Permit of the guard |
| `cau_` | Cause of a change of data | `stp_` | Stop order of the watch |
| `fnd_` | Finding of the watch | `frp_` | Report of a fraud |
| `skl_` | List of the first staff keys | `ctr_` | Container of movements |

A **movement reference** is what people read, say and type: ten characters of Crockford Base32 and one check character, shown as `K7QM-4T2X-9PW`. It is unique within an institution. Entering it wrongly by one character or swapping two of them is detected.

Short numbers that are only digits (for example of an outlet) never begin with 0 and end with a check digit by the method of Damm.

The check character belongs to all codes of this kind (movement reference, receipt code, number of a complaint, reference of a company). Each character stands for its value from 0 to 31 in the alphabet `0123456789ABCDEFGHJKMNPQRSTVWXYZ`. Beginning with 0, for each character from left to right the sum is doubled and joined with the value by exclusive or. Doubling shifts by one bit to the left; if the result has six bits, it is joined with `100101` (binary) by exclusive or. The check character is the one that makes the sum over all characters 0.

An entity without a prefix in the table is named by a plain UUIDv7.

### 2.1 Codes that a camera reads

| Code | Text in the picture | Made by | Read by |
|---|---|---|---|
| Till, payment at an online shop | EMVCo merchant-presented format. The template of the institution holds the `qrc_` or `lnk_` ID; a code for one payment also amount and reference | `merchants` (`MER-030`, `MER-031`, `MER-045`) | `pay`; apps of other banks |
| Receive code of a person | `WR:<institution>:<number>`, with a chosen amount also `:<amount in smallest units>:<currency>` | `accounts` (`ACC-060`) | `send`, agents (`AGT-050`) |
| Outlet of an agent | `WO:<institution>:<qrc_ ID>` | `agents` (`AGT-102`) | Page `cash_out` |
| Payer code | `WP:<institution>:<random>` | `identity` (`IDN-083`) | Devices of agents and merchants |
| Sign-in at a browser | `WS:<institution>:<random>` | `identity` (`IDN-090`) | Page `web_code` |
| Confirmation in person | `WI:<institution>:<random>` | `identity` | Operations portal, device of an agent |
| Receipt, letter | Web address of the institution with `<random>` at its end | `accounts` (`ACC-042`) | Every camera |
| Payment link | Web address of the institution with the `lnk_` ID at its end | `merchants` (`MER-032`) | Every camera; opens the app or the checkout page |

`<institution>` is its `code` ([configuration](../modules/configuration.md) §2.1). `<random>` is 128 random bits as 26 characters of Crockford Base32. The own codes are written in capitals, because QR codes hold capitals and digits in less space. A name never stands in a code: the page shows what the server answers.

**The code of a till** holds these objects of the EMVCo format, each as two digits for its number, two digits for its length and the value:

| Object | Value |
|---|---|
| `00` | `01` |
| `01` | `11` for a poster, `12` for a code of one payment |
| `26` | Template of the institution: `00` its web name in reverse order, for example `et.examplebank.wallet`, at most 32 characters; `01` the `qrc_` or `lnk_` ID |
| `27` to `51` | Templates of the national scheme, as the country pack gives them |
| `52`, `53`, `58`, `59`, `60` | Category, currency as three digits, country, public name (at most 25 characters), town (at most 15) |
| `54` | Amount with a point, only in a code for one payment |
| `62` | `05` reference, `07` number of the till |
| `63` | CRC-16 (polynomial `1021`, start `FFFF`) over everything before, with `6304`, as four capital hexadecimal digits; always the last object |

A reader accepts objects that it does not know, refuses a wrong length, a second object of the same number or a wrong CRC, and takes shop, till and amount from the ID, never from the text of the picture.

## 3. Time

| Type | Rules |
|---|---|
| Instant | RFC 3339 in UTC with milliseconds: `2026-12-22T09:15:04.120Z` |
| Business date | `YYYY-MM-DD` in the time zone of the institution. Changes at the institution's closing time, not at midnight. A closing time from 00:00 to 11:59 ends the day before: with 02:00 the business date 23 December lasts from 02:00 on the 23rd to 02:00 on the 24th. A closing time from 12:00 to 23:59 ends the same day: with 18:00 the business date 23 December begins at 18:00 on the 22nd |
| Calendar date | `YYYY-MM-DD`, Gregorian, for dates of birth and due dates. Other calendars exist only in the display |
| Duration in settings | A number with a unit: `90 s`, `15 min`, `24 h`, `7 d`, `2 bd` (business days) |

## 4. People and places

| Type | Rules |
|---|---|
| Phone number | E.164 with `+`. Compared only in this form |
| Country | ISO 3166-1 alpha-2 |
| Language | BCP 47 tag |
| Name | Display name plus the parts the country uses (given, father's, grandfather's, family). No rule assumes a family name exists |
| Masked value | Computed by the server. Phone `+251 91• ••• •34`, account `•••• 4821`, name `Al• Be•` where a payee is not yet confirmed |
| Location | Latitude and longitude as decimal degrees with 5 places, plus accuracy in metres and time of measurement |

## 5. Lists

- Request: `page_size` (1–100, default 20), `page_token`, filters named as in the entity, `order_by` from a fixed set.
- Answer: entries, `next_page_token` (empty at the end), and `as_of`, the time to which the data is complete.
- Totals are returned only by operations made for totals. A list never counts all matches.

### 5.1 Files

A file is handed over in parts by the operation that takes it, called once for each part with the same idempotency key.

- Each part has a `position`, beginning with 0, and at most 1 MiB. The first also names kind, media type, whole size and SHA-256 of the file.
- A part that was received before is confirmed again and not stored twice. Parts may arrive in any order.
- The operation takes effect with the last missing part. If size or SHA-256 differ, or if a part is missing after 24 h, then the file is refused and its parts are deleted.
- Until it is scanned, a file lies in quarantine (`ARC-089`, `SCR-060`), and no other operation gives it out.
- An operation that gives out a file takes a `position` and answers with one part of at most 1 MiB; the first part names kind, media type, whole size and SHA-256. No operation answers with a web address of a file.

## 6. Repeats and concurrent changes

- An operation that changes state requires the header `Idempotency-Key`: a UUID made by the caller for one intention of a person.
- The scope of a key is the principal and the operation. The same key with the same content returns the stored first answer. The same key with other content is refused with `WLT-0007`.
- Keys of movements are kept for as long as the movement. Other keys are kept for 7 days, longer than the longest offline period of the app's outbox.
- While the first request is still running, a repeat waits up to 5 s for its answer and otherwise receives `WLT-0008` with a retry time.
- An operation that changes an existing entity carries the version it has seen (`etag`). If the entity has changed, the answer is `WLT-0006` and nothing is changed.

## 7. Principals

Every request is handled for one principal. Each part builds it itself from sources it has checked itself, never from a field another part has filled in:

| Field | From |
|---|---|
| `cell_id` (institution and environment) | The address at which the request arrives; compared with the cell in every statement |
| `party_id` | Session token in the pass of the request ([proofs](proofs.md) §2.4); empty before sign-in |
| `staff_id` | Session token of the staff person, with the signature of the browser key |
| `acting_for` | Party or outlet for which the person acts: a company, a merchant, an agent outlet, a child account; checked with `party.CheckRight` |
| `role` | `customer`, `agent`, `merchant`, `business`, `partner`, `staff`, `system` |
| `phone_key` | Thumbprint in the session token; the pass is signed with this key |
| `device_id`, `assurance` | Assertion of the platform (`sub`, `al`); a hint, never proof of a person. For a new phone also the thumbprints of the keys whose hardware proof the platform has checked |
| `channel` | `app`, `ussd`, `ops`, `business`, `partner`, `system`; from the part of the edge that received the request |
| `approval` | Evidence that the person confirmed this exact content ([proofs](proofs.md) §2) |
| `purpose` | For jobs and events without a person: one of the purposes of the module (`ARC-088`) |

## 8. Requirements

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `ARC-050` | Amounts, rates and percentages **MUST** use the types of §1 in every interface, table and event. The build **MUST** fail when a floating-point type is used in a crate that handles money. | U | High | WIP |
| `ARC-051` | Splitting an amount **MUST** always give parts whose sum is the amount, for every amount, currency and number of parts. | P | High | WIP |
| `ARC-052` | Conversions between `Money` and the decimal text used in confirmations and files **MUST** be exact in both directions and **MUST** refuse text with more decimals than the currency has. | P | High | WIP |
| `ARC-053` | An ID with a wrong prefix, length or character **MUST** be refused before any look-up. | U | Low | WIP |
| `ARC-054` | A movement reference with one wrong character or two swapped neighbours **MUST** be reported as mistyped and never as another movement. | P | Medium | WIP |
| `ARC-055` | The rules for repeats in §6 **MUST** be implemented once, used by every operation that changes state, and hold for concurrent repeats on different instances. | P, I, F | High | WIP |
| `ARC-056` | Masked values **MUST** be computed on the server. An operation **MUST NOT** return a full value together with an instruction to hide it, except for the owner's own data on a page marked secure. | S | High | WIP |
| `ARC-057` | Every code made for a camera **MUST** have a form of §2.1. A page **MUST** accept only the forms named for it and refuse every other with the error of its module. The app **MUST NOT** open a web address that it has read from a code. | U, S, E | High | WIP |
| `ARC-058` | An answer of an operation, an event and the content of a confirmation **MUST** hold codes, typed values, names and references, never a sentence that a program has written for a person. The words **MUST** come from the translations of the plugin, from an approved text pack or from the language files of the portal. A text written by a person, such as a note, an article, a notice or a contract, is a value and **MUST** be marked as one. | U, C | Medium | SPEC |

## 9. Acceptance examples

| ID | Given | When | Then |
|---|---|---|---|
| `ARC-051/a` | 100 minor units and three equal receivers | The amount is split | The parts are 34, 33 and 33 |
| `ARC-052/a` | The text `12.505` and the currency ETB | It is converted to money | It is refused with `WLT-0002` |
| `ARC-057/a` | The receive code `WR:DEMO:471930582684:50000:ETB` | It is read in `send`, in `pay` and by an agent | `send` offers ETB 500.00 to this number after the name check, `pay` refuses with `WLT-1868`, the agent sees the masked name |
| `ARC-058/a` | An operation whose declaration has a field with a finished sentence for the customer | The interfaces are checked in CI | The check refuses it and names the field |
| `ARC-055/a` | Two identical transfer requests with one key reach two instances in the same millisecond | Both are processed | One movement exists and both callers receive the same movement ID |
| `ARC-055/b` | A key was used for a transfer of ETB 100 | The same key arrives with ETB 200 | The answer is `WLT-0007` and no second movement exists |
