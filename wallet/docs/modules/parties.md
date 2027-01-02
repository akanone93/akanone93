# Parties and Personal Data (`PTY`)

One register of persons and organisations. A real person is one party for ever and holds several roles through relations. This module is the only place that keeps names, contact data, identity numbers, dates of birth, addresses, tax data and references to photographs; every other module knows the opaque ID `pty_` only. Personal values are encrypted with a data key per party, so that destroying the key erases the person.

| | |
|---|---|
| Module | `parties` · prefix `PTY` · risk High |
| Depends on | `configuration` |
| Used by | `identity`, `consent`, `onboarding` and every service |
| Package and schema | `wallet/backend/modules/parties`, package `party`, schema `party` in `vault` |
| Errors | `WLT-1300` to `WLT-1349` |

## 1. Scope

**In:** persons, organisations, names, contacts, identity documents, identity numbers, addresses, tax data, relations and the rights they give, beneficial owners, nominees, field history, duplicates and merging, phone number changes and reassigned numbers, matching of phone contacts, death, encryption of personal values, rules for reading them, details of outside accounts and private texts kept for other modules.
**Out:** the identity check itself and level decisions (`onboarding`), sign-in, PIN and approval (`identity`), consents, privacy requests and retention periods (`consent`), screening (`risk`), delivery of messages (`messages`), document images (object storage; only the reference is kept here).

## 2. Data

Fields marked `personal` are encrypted with a data key of the party (§4): names, phone numbers and email addresses with the contact key, everything else with the protected key. Fields named `*_hash` are keyed hashes and are marked `secret`. Every entity carries `etag`, `created_at` and `updated_at`.

### 2.1 Party

| Field | Type | Notes |
|---|---|---|
| `id` | `pty_` | Never reused |
| `kind` | `person`, `organisation` | Never changes |
| `state` | state of §3.1 | |
| `level` | `level0`–`level3` | Set only through `party.SetLevel` |
| `language` | BCP 47 | Preferred language of messages |
| `segment` | code | Set by the institution; used by pricing conditions |
| `residence_country`, `residence_region` | ISO 3166-1, ISO 3166-2 | `personal`; the place that decides ([country packs](../countries/README.md) §2.1). The region only where the pack has values for regions |
| `date_of_birth` | calendar date | `personal`; persons only |
| `birth_date_precision` | `day`, `month`, `year` | For records without a full date; the latest possible date is used for age rules |
| `gender` | code of the country pack or empty | `personal` |
| `tax_residence`, `tax_number` | list, text | `personal` |
| `face_ref` | text | `personal`; reference returned by the identity check, never an image |
| `photo_ref` | object reference | `personal` |
| `findable` | boolean | Whether phone contacts may find the person |
| `contacts_matching_allowed` | boolean | Copy of the consent `contacts_matching`, kept from events of `consent` |
| `contact_key_wrapped`, `protected_key_wrapped`, `key_version` | bytes, bytes, integer | `secret` |
| `dob_hash` | bytes | `secret` |
| `created_at` | instant | |

### 2.2 Person name

| Field | Type | Notes |
|---|---|---|
| `party_id`, `script` | `pty_`, `latin` or `local` | One row per script |
| `given`, `fathers`, `grandfathers`, `family` | text | `personal`; only the parts the country uses; no part except `given` is required |
| `display` | text | `personal`; composed by the server from the parts |
| `preferred` | text | `personal`; chosen by the customer; never used for identity |
| `verified` | boolean, source | |
| `part_hashes` | set of bytes | `secret`; hashes of normalised parts |

### 2.3 Organisation

| Field | Type | Notes |
|---|---|---|
| `party_id` | `pty_` | |
| `legal_name`, `trade_name` | text | `personal` |
| `registration_number` | text | `personal`; with `registration_hash` `secret` |
| `legal_form` | code of the country pack | |
| `registration_date` | calendar date | `personal` |
| `activity_code` | code | |
| `verified` | boolean, source | |

### 2.4 Contact

| Field | Type | Notes |
|---|---|---|
| `id`, `party_id` | | |
| `type` | `phone`, `email`, `address` | |
| `value` | phone in E.164, email, or address parts | `personal` |
| `value_hash` | bytes | `secret`; phone and email only |
| `state` | `pending`, `verified`, `replaced`, `removed` | §3.3 |
| `added_at` | instant | From it `party.contactProofLifetime` counts |
| `verified_at`, `method` | instant, `otp`, `link`, `staff_document`, `register`, `import` | |
| `primary` | boolean | At most one primary per type |

### 2.5 Identity document

| Field | Type | Notes |
|---|---|---|
| `id`, `party_id` | | |
| `type` | code of the country pack | Card, passport, licence, registration certificate |
| `number`, `number_hash` | text, bytes | `personal`, `secret` |
| `issuing_country` | ISO 3166-1 | |
| `issued_on`, `expires_on` | calendar date | `personal`; `expires_on` may be empty |
| `source` | `verification`, `register`, `staff`, `import` | With `ver_` where one exists |
| `image_ref` | list of object references | `personal` |
| `state` | `valid`, `expiring`, `expired`, `replaced` | §3.4 |

### 2.6 Identity number

| Field | Type | Notes |
|---|---|---|
| `party_id`, `register` | code of the country pack | National ID, tax register, company register |
| `number`, `number_hash` | text, bytes | `personal`, `secret` |
| `verified` | boolean, time, source | |

### 2.7 Relation

| Field | Type | Notes |
|---|---|---|
| `id` | `rel_` | |
| `kind` | `owner_of`, `director_of`, `operates_outlet`, `assistant_of`, `cashier_of`, `business_user_of`, `guardian_of`, `joint_holder_of`, `member_of`, `nominee_of`, `super_agent_of`, `trusted_person_of`, `helper_of` | |
| `from`, `to` | `pty_` or outlet ID | `from` holds the role towards `to` |
| `rights` | set of codes | Given by the owning service, for example `view`, `operate`, `approve`, `manage`; `trusted_person_of` has only `confirm_payment`, `helper_of` only those of §15.1 |
| `valid_from`, `valid_to` | instant | `valid_to` may be empty |
| `evidence` | references | `personal` |
| `state` | state of §3.2 | |
| `end_reason` | code | |
| `help` | money, up to 20 entity IDs | Only for `helper_of`: the largest sum of a calendar month and the payees that the owner has named |

### 2.8 Beneficial owner

| Field | Type | Notes |
|---|---|---|
| `organisation_id`, `person_id` | `pty_` | |
| `share` | `Ppm` | Direct and indirect share added |
| `path` | list of `pty_` | The chain of organisations |
| `control` | `share`, `other_control`, `senior_manager` | |
| `evidence`, `checked_at` | references, instant | `personal` |

### 2.9 Nominee

| Field | Type | Notes |
|---|---|---|
| `relation_id` | `rel_` of kind `nominee_of` | The nominee is a party |
| `order`, `share` | integer, `Ppm` | Shares of the active nominees add up to 1 000 000 |
| `relationship` | code | `personal` |

### 2.10 Field history

| Field | Type | Notes |
|---|---|---|
| `party_id`, `field` | | |
| `old_value` | bytes | `personal` |
| `source`, `evidence`, `actor`, `at` | | `actor` is a party ID or staff ID |

### 2.11 Alias

| Field | Type | Notes |
|---|---|---|
| `alias_id`, `surviving_id` | `pty_` | `surviving_id` is never itself an alias |
| `merged_at`, `proposed_by`, `approved_by`, `reason` | | |

### 2.12 Phone change

| Field | Type | Notes |
|---|---|---|
| `party_id`, `new_value`, `new_hash` | | `personal`, `secret` |
| `state` | state of §3.5 | |
| `approval_id`, `proof_at`, `effective_at` | | |

### 2.13 Number claim

| Field | Type | Notes |
|---|---|---|
| `number_hash` | bytes | `secret` |
| `holder_id`, `claimant_id` | `pty_` | Claimant is a party in `prospect` or an existing party |
| `state`, `deadline_at` | state of §3.6, instant | |
| `decision`, `decided_by`, `reason` | | |

### 2.14 Duplicate case

| Field | Type | Notes |
|---|---|---|
| `party_a`, `party_b` | `pty_` | |
| `signals` | set of `name_birth`, `face`, `document`, `reported` | |
| `state` | `open`, `distinct`, `merge_proposed`, `merged` | §3.7 |

### 2.15 Outside account

Details of a person or company that is not a customer: a payee at another bank, a supplier, a receiver abroad. They belong to the customer who entered them.

| Field | Type | Notes |
|---|---|---|
| `id`, `owner_id` | `xac_`, `pty_` | Encrypted with the data key of the owner |
| `kind` | `bank_account`, `wallet_abroad`, `cash_pickup`, `alias`, `biller_reference` | |
| `name`, `address`, `country` | text, address parts, ISO 3166-1 | `personal`; the parts that the network or the law asks for |
| `institution_code` | code | Bank, network or biller |
| `number` | text | `personal`; account number, IBAN, alias, meter or customer number |
| `number_hash` | bytes | `secret`; for comparison within the institution |
| `display` | text | Masked by the server (ARC-056); may be stored by other modules |
| `purpose` | code | The module that stored it |

### 2.16 Private text

| Field | Type | Notes |
|---|---|---|
| `id`, `owner_id` | `nte_`, `pty_` | Encrypted with the data key of the owner |
| `kind` | `transfer_note`, `reason`, `case_text`, `invoice_text`, `label` | |
| `text` | text | `personal`; at most `party.textMaxLength` characters |
| `purpose` | code | The module that stored it |
| `expires_at` | instant or empty | Set by the owning module from its retention rule |

## 3. States

### 3.1 Party

```mermaid
stateDiagram-v2
  [*] --> prospect
  prospect --> active
  prospect --> erased
  active --> restricted
  restricted --> active
  active --> deceased
  restricted --> deceased
  active --> closed
  restricted --> closed
  prospect --> closed
  closed --> active
  closed --> deceased
  deceased --> closed
  closed --> erased
  erased --> [*]
```

| From | To | When |
|---|---|---|
| — | `prospect` | `party.Create` |
| `prospect` | `active` | `onboarding` completes registration |
| `prospect` | `erased` | Registration abandoned and the retention rule asks for erasure |
| `prospect` | `closed` | Registration refused |
| `active` | `restricted` | A decision of `risk`, staff or a court order |
| `restricted` | `active` | Every restriction reason is lifted |
| `active`, `restricted`, `closed` | `deceased` | Death confirmed (§5.10) |
| `active`, `restricted` | `closed` | The relationship ended |
| `closed` | `active` | The same person registers again and passes the identity check |
| `deceased` | `closed` | The estate is settled |
| `closed` | `erased` | `party.Erase` by `consent` |

`erased` is final.

### 3.2 Relation

```mermaid
stateDiagram-v2
  [*] --> proposed
  [*] --> active
  proposed --> active
  proposed --> ended
  active --> suspended
  suspended --> active
  active --> ended
  suspended --> ended
  ended --> [*]
```

| From | To | When |
|---|---|---|
| — | `proposed` | The kind needs acceptance or a check |
| — | `active` | The owning service created it with evidence and no acceptance is needed |
| `proposed` | `active` | Accepted or checked, and `valid_from` reached |
| `proposed` | `ended` | Declined, withdrawn, or older than `party.relationProposalLifetime` |
| `active` | `suspended` | Staff, the owning service, or a restricted party on either side for kinds that act |
| `suspended` | `active` | The cause is removed |
| `active`, `suspended` | `ended` | Ended, `valid_to` reached, majority of the ward, or death of either side |

`ended` is final. A renewed relation is a new relation.

### 3.3 Contact

| From | To | When |
|---|---|---|
| — | `pending` | Added without proof |
| — | `verified` | Added with proof |
| `pending` | `verified` | Proof received |
| `pending` | `removed` | Removed, or no proof within `party.contactProofLifetime` |
| `verified` | `replaced` | A new verified contact takes its place |
| `verified` | `removed` | Removed; never the only verified phone of a person who signs in by phone |

`replaced` and `removed` are final.

### 3.4 Identity document

| From | To | When |
|---|---|---|
| — | `valid` | Recorded |
| `valid` | `expiring` | `party.documentReminderDays` before `expires_on` is reached |
| `valid`, `expiring` | `expired` | The day after `expires_on` |
| `valid`, `expiring`, `expired` | `replaced` | A newer document of the same type is recorded |

`replaced` is final.

### 3.5 Phone change

| From | To | When |
|---|---|---|
| — | `requested` | Approved by the customer or prepared by staff |
| `requested` | `cooling_off` | The new number is proven |
| `requested` | `cancelled` | No proof within `party.contactProofLifetime`, or cancelled |
| `cooling_off` | `completed` | The cooling-off period has passed |
| `cooling_off` | `cancelled` | Cancelled by the customer, staff or a security event |

`completed` and `cancelled` are final.

### 3.6 Number claim

| From | To | When |
|---|---|---|
| — | `waiting_holder` | A person proves possession of a number held by another party |
| `waiting_holder` | `kept` | The holder signs in and confirms the number before `deadline_at` |
| `waiting_holder` | `checking` | `deadline_at` passed, or the holder states that the number is no longer theirs |
| `checking` | `waiting_decision` | The claimant passed the identity check |
| `checking` | `expired` | The claimant did not pass it within `party.claimCheckLifetime` |
| `waiting_decision` | `transferred` | Staff give the number to the claimant |
| `waiting_decision` | `rejected` | Staff refuse |

`kept`, `expired`, `transferred` and `rejected` are final.

### 3.7 Duplicate case

| From | To | When |
|---|---|---|
| — | `open` | Signals found |
| `open` | `distinct` | Staff find two different persons |
| `open` | `merge_proposed` | One member of staff proposes the merge |
| `merge_proposed` | `merged` | A second member of staff approves |
| `merge_proposed` | `open` | The second member of staff refuses |

`distinct` and `merged` are final.

## 4. How personal values are protected

1. At creation the module makes two data keys for the party: the **contact key** for names, phone numbers and email addresses, which are needed at every payment, and the **protected key** for everything else, which is needed seldom. The key service wraps both with the master key of persons ([security](../security.md) §3.2, K-08), and only the wrapped forms are stored. The key service counts how often each kind is opened and refuses above the registered rate.
2. A personal value is encrypted with AES-256-GCM. The additional data is the party ID, the table and the column name, so that a value moved to another party or column does not decrypt.
3. Look-ups use HMAC-SHA-256 with a separate key of the institution over the normalised value and a label of its kind: phone, identity number with register, email, document number with issuing country and type, bank account.
4. Names are normalised (Unicode NFKC, lower case, marks and punctuation removed, spaces joined) and each part is hashed. A search matches only exact parts, together with the date of birth.
5. A new key of the institution re-wraps data keys. Data is not read.
6. Erasure destroys both wrapped data keys and every hash of the party. Copies in backups can then not be read.

## 5. Requirements

### 5.1 The register

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PTY-001` | The module **MUST** be the only store of names, contacts, identity numbers, dates of birth, addresses, tax data and photograph references; a build check **MUST** fail when a column of another module is marked `personal` outside the schemas of `vault`. | U, S | High | WIP |
| `PTY-002` | Each person **MUST** have at most one party that is not an alias or `erased` per institution; further roles **MUST** be relations, never further parties. | I, P | High | WIP |
| `PTY-004` | If a value does not fit its format (phone not E.164, unknown country, date in the future, age above 130 years), then the module **MUST** refuse the whole request with `WLT-1301` and name the field; no name part except `given` **MUST** be required. | U | Medium | WIP |
| `PTY-005` | Every change of state, level or relation **MUST** follow §3; any other change **MUST** be refused with `WLT-1302`, also for staff and migration. | M, I | High | WIP |
| `PTY-006` | The level **MUST** be changed only through `party.SetLevel` called by `onboarding`; a call from any other caller **MUST** be refused with `WLT-1303`. | S | High | WIP |
| `PTY-007` | While a party is `restricted`, `deceased`, `closed` or `erased`, `party.CheckRight` **MUST** refuse every right of the party to act for others, and **MUST** publish the state so that other modules refuse new actions. | I, E | High | WIP |
| `PTY-008` | `party.SetStatus` with `restricted` **MUST** record a reason code and the source; the party returns to `active` only when no restriction reason remains. | I | High | WIP |

### 5.2 Encryption and look-up

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PTY-010` | Every field marked `personal` **MUST** be encrypted with the contact key or the protected key of its party, as its declaration says, and bound to party ID, table and column; a moved ciphertext **MUST** fail to decrypt. | U, S | High | WIP |
| `PTY-011` | Look-ups by phone, identity number, email, document number and bank account **MUST** use keyed hashes with a key separate from the encryption keys; no plain or unkeyed hash of these values **MUST** be stored. | U, S | High | WIP |
| `PTY-012` | A search by name **MUST** need at least one exact normalised name part and the full date of birth, **MUST** return at most `party.searchMaxResults` masked entries, and **MUST** refuse partial or wildcard text with `WLT-1304`. | U, S | High | WIP |
| `PTY-013` | A change of the key of the institution **MUST** re-wrap every data key without decrypting any personal value, **MUST** continue after a crash from the last party done, and **MUST** keep reading possible with old and new key versions meanwhile. | I, F | High | WIP |
| `PTY-014` | If the key service does not answer within `party.keyTimeout`, then an operation that needs a personal value **MUST** fail with `WLT-1305`; it **MUST NOT** return stored ciphertext, empty values or a stale copy older than the cache allows. | F | High | WIP |
| `PTY-015` | An unwrapped data key **MUST** be kept only in memory, for at most `party.dataKeyCache`, and **MUST** be dropped at once on every replica when the party is erased. | S, F | High | WIP |
| `PTY-016` | `party.Erase` **MUST** destroy the wrapped data key, all hashes and all contact and name rows of the party, set `erased`, and keep only the ID, kind, state, relations without evidence and alias links. | I, S | High | WIP |
| `PTY-017` | If `party.Erase` is asked for a party that is not `closed` or `prospect`, or that `consent` holds under a legal hold, then the module **MUST** refuse with `WLT-1306`. | I | High | WIP |
| `PTY-018` | The key service **MUST** open at most the registered number of protected keys (`party.protectedRate`) and of contact keys (`party.contactRate`) in a minute. A task that needs more persons (screening, statements, migration) **MUST** have a purpose, a rate and a time window of its own, signed as a change of class `S2`. | S, L | High | WIP |

### 5.3 Phone numbers

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PTY-020` | A verified phone number **MUST** belong to at most one party that is not `closed` or `erased` in an institution, also when two requests arrive at the same time. | I, P | High | WIP |
| `PTY-021` | If a person proves possession of a number verified for another party, then the module **MUST** open a number claim, answer `WLT-1307`, and give neither person any new access. | I, S, E | High | WIP |
| `PTY-022` | While a number claim is open, the module **MUST** leave the number with the holder, publish `party.numberClaimed` so that the holder is informed by other channels, and wait `party.claimHolderPeriod` for a confirmation by sign-in. | I, E | High | WIP |
| `PTY-023` | The number **MUST** pass to the claimant only when the holder did not confirm it, the claimant passed the identity check and a member of staff decided it with a reason; the holder's contact then becomes `replaced` and `party.phoneChanged` is published for both. | I, E | High | WIP |
| `PTY-024` | A change of number **MUST** need an approval by the customer, or staff with a new identity check where the old number is lost, and a proof of the new number (`WLT-1319` without it); `party.phoneChangeStarted` **MUST** be published so that the old number is told. | S, E | High | WIP |
| `PTY-025` | A change of number **MUST** take effect only after the period `identity.coolingOff`, during which the old number stays the verified phone and the customer or a security event can cancel it; a second request meanwhile **MUST** be refused with `WLT-1308`. | I, F | High | WIP |

### 5.4 Duplicates and merging

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PTY-030` | If `party.Create` or `party.SetIdentityNumber` gives a verified identity number held by another party that is not `erased`, then the module **MUST** refuse with `WLT-1309`; the customer text asks to sign in, and the existing party ID **MUST NOT** be shown to an unauthenticated caller. | I, S | High | WIP |
| `PTY-031` | If name parts and date of birth, or the face reference, equal those of another party, then the module **MUST** create the party, open a duplicate case in the queue `identity_review` and tell the caller `suspected_duplicate`. | I | High | WIP |
| `PTY-032` | While a duplicate case is `open` or `merge_proposed`, the module **MUST** refuse `party.SetLevel` above `level1` for the newer party with `WLT-1310`. | I | High | WIP |
| `PTY-033` | A merge **MUST** need one member of staff to propose and another to approve (`WLT-1311` otherwise); of two concurrent merges of one party exactly one **MUST** succeed, the other receiving `WLT-0006`. | S | High | WIP |
| `PTY-034` | A merge **MUST** keep both rows, make one an alias and move relations, contacts and documents in one transaction with field history, and no operation **MUST** reverse it; a wrong merge is corrected only by a recorded four-eyes procedure that creates a new party. | I, F | High | WIP |
| `PTY-035` | Every operation called with an alias ID **MUST** act on the surviving party and return the surviving ID; aliases of an alias **MUST** be re-pointed at the merge, so that one step always suffices. | P, I | High | WIP |

### 5.5 Reading personal data

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PTY-040` | `party.Get` **MUST** require a purpose code and a field list, and **MUST** return only fields registered for the calling module and purpose (§15); any other field **MUST** refuse the whole call with `WLT-1312` and raise an alert. | U, S | High | WIP |
| `PTY-041` | `party.GetMasked` **MUST** return values masked by the server (ARC-056) and no date of birth, identity number or address. | U, S | High | WIP |
| `PTY-042` | Staff **MUST** see masked values by default; a full value **MUST** need the permission and a reason, **MUST** be recorded with staff ID, party, fields and time, and **MUST** expire from the screen after `ops.customerViewLifetime`. | S, E | High | WIP |
| `PTY-043` | If a member of staff reads full values of more than `party.staffRevealDailyMax` parties in a day, or an export exceeds `party.exportMaxRecords` records or lacks a second person, then the module **MUST** refuse (`WLT-1313`, `WLT-1311`) and alert; every export **MUST** be counted. | S, I | High | WIP |
| `PTY-045` | Personal values **MUST NOT** appear in logs, traces, events, error texts, metrics or test data. | S | High | WIP |
| `PTY-046` | A masked read **MUST** answer within 20 ms at the 95th percentile on the reference installation when the data key is cached. | L | Medium | WIP |

### 5.6 Changing data

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PTY-050` | A verified name, date of birth or identity number **MUST** be changed only with new evidence by staff or by a register answer; a customer request **MUST** be refused with `WLT-1314`. | S, U | High | WIP |
| `PTY-051` | An unverified field, the language, the preferred name and `findable` **MUST** be changeable by the customer in `party.Update`. | E | Low | WIP |
| `PTY-052` | Every change **MUST** write field history with old value, source, evidence, actor and time, readable only with `wallet.party.history`. | I, S | High | WIP |
| `PTY-054` | After a change the module **MUST** publish `party.changed` with the names of the fields and never their values, in the same transaction as the change. | I, F | High | WIP |

### 5.7 Relations and rights

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PTY-060` | `party.CheckRight` **MUST** answer yes only for a relation that is `active`, within its validity, between parties neither `deceased`, `closed` nor `erased`, and whose rights include the asked right; otherwise the action **MUST** be refused with `WLT-1318`. | U, P | High | WIP |
| `PTY-061` | `identity` calls `party.CheckRight` at every switch of role, and every service calls it at every approval made for another party; the answer **MUST** be read from current data and **MUST NOT** be cached longer than 5 s. | I, S | High | WIP |
| `PTY-062` | When a relation is ended or suspended, the module **MUST** publish `party.relationEnded` or `party.statusChanged` in the same transaction, and `party.CheckRight` **MUST** refuse from that moment. | I, F | High | WIP |
| `PTY-063` | A relation that carries rights to act **MUST** need evidence, and for `joint_holder_of`, `member_of`, `nominee_of` and `trusted_person_of` the acceptance of the other party; without them it stays `proposed`. | I | High | WIP |
| `PTY-064` | If a relation would give a party rights to itself, a second active relation of the same kind between the same two, or an ownership cycle, then the module **MUST** refuse with `WLT-1315`. | U, P | Medium | WIP |
| `PTY-065` | A guardian relation **MUST** end at the start of the birthday on which the ward reaches `party.majorityAge`, in the time zone of the institution, and `party.guardianshipEnding` **MUST** be published once, `party.majorityNoticeDays` before. | U, F | High | WIP |

### 5.8 Organisations and documents

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PTY-070` | For an organisation the module **MUST** compute beneficial owners as all persons whose direct and indirect share reaches `party.ownerThreshold`; where none does, a senior manager **MUST** be recorded. | P, U | High | WIP |
| `PTY-071` | A representative of an organisation **MUST** be a relation with evidence of authority; if the evidence has expired, then `party.CheckRight` **MUST** refuse. | I | High | WIP |
| `PTY-073` | A daily job **MUST** publish `party.documentExpiring` once per document and, when an expired identity document has not been replaced after `party.documentGrace`, `party.documentExpired`, so that `onboarding` lowers the level with `party.SetLevel`. | I, E | High | WIP |

### 5.9 Contacts of a phone

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PTY-080` | `party.MatchContacts` **MUST** be refused with `WLT-1316` unless the consent `contacts_matching` of the caller is in force. | S, I | High | WIP |
| `PTY-081` | A match **MUST** be answered only for persons who are `active`, `findable` and have a verified phone equal to the number, with the number and masked name alone; all other numbers **MUST** give the same empty answer. | S | High | WIP |
| `PTY-082` | A principal **MUST** be able to send at most `party.contactMatchRequestMax` numbers per call and `party.contactMatchDailyMax` distinct numbers per day, across devices; above this the answer is `WLT-1317`. | S, I | High | WIP |
| `PTY-083` | Submitted numbers **MUST NOT** be stored or logged; only a counter of distinct keyed hashes for the day is kept and deleted after the day. | S | High | WIP |

### 5.10 Death and heirs

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PTY-090` | A death **MUST** be recorded only by staff with a document, or be reported by an active nominee and then confirmed by staff with a document; a report alone **MUST NOT** change the state. | I, S | High | WIP |
| `PTY-091` | When death is confirmed, the module **MUST** set `deceased`, end every relation that gives rights to or from the party except `nominee_of`, and publish `party.statusChanged` so that other modules block. | I, E | High | WIP |
| `PTY-092` | Heirs **MUST** get access to data or property only through a staff case with evidence; no relation **MUST** be created for an heir automatically. | S | High | WIP |
| `PTY-093` | A death recorded in error **MUST** be reversible only by two members of staff with a reason; the party returns to `restricted` until a new identity check. | I | High | WIP |

### 5.11 Outside accounts and private texts

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PTY-100` | A module of `core` **MUST** store the name, number and address of an outsider only with `party.PutExternalAccount`, and free text written by or about a person only with `party.PutNote`; it keeps the ID, the masked display value and the keyed hash. | S, I | High | WIP |
| `PTY-101` | Both **MUST** be encrypted with the data key of the owner, so that the erasure of the owner makes them unreadable without a further step. | S, I | High | WIP |
| `PTY-102` | The same details given again by the same owner **MUST** return the existing ID. | P, I | Medium | WIP |
| `PTY-103` | Full values **MUST** be returned only to the module and purpose of §15; every other caller receives `WLT-1312`. | S | High | WIP |
| `PTY-104` | `party.GetExternalAccount` **MUST** serve the instruction that `movement` sends to a connector; the values **MUST NOT** be written to a step, event, log or trace of the caller. | S, I | High | WIP |
| `PTY-105` | `party.PutExternalAccount` and `party.PutNote` **MUST** accept up to 500 entries in one call and answer it within 250 ms at the 95th percentile on the reference installation. | L | Medium | WIP |
| `PTY-106` | A text longer than `party.textMaxLength`, or with control characters other than line breaks, **MUST** be refused with `WLT-1301`; text **MUST** be returned exactly as stored and be shown as plain text only. | U, S | Medium | WIP |
| `PTY-107` | An entry **MUST** be deleted when its owning module calls `party.DeletePrivate` or `expires_at` is reached; a missing or deleted entry **MUST** be answered with `WLT-1320`, and the caller **MUST** then show the masked value alone. | I, E | Medium | WIP |
| `PTY-108` | Where the pack names `names.paymentScript`, a person **MUST** have a payment name in this script besides the official one, and networks, name checks and receipts of transfers **MUST** use it. | U, E | Medium | WIP |
| `PTY-109` | A person **MUST** be able to state, and staff with the consent of the person to enter, that more care is needed: a code from the list of the institution, the wished way of contact and an end. The system **MUST NOT** ask for a diagnosis or a cause. The person **MUST** see and be able to remove the mark at any time. | E, S | High | WIP |
| `PTY-110` | The mark **MUST** be readable only for `support` and `trust` with a purpose of their own, and **MUST NOT** reach prices, loans, insurance, advertising or a report about single persons. It **MUST** lead to clearer warnings, the offer of a longer waiting time and a human contact, and **MUST NOT** lead to a refusal or a worse condition. | S, U | High | WIP |

### 5.12 An adult who acts for another adult

For example a daughter who pays the bills of her father. The function is off by default ([W-0035](../adr/w-0035-answers-and-four-products.md)).

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PTY-120` | An adult **MUST** be able to let another adult see the own wallets, or see them and act, until a chosen end. The relation **MUST** become `active` only after `approve+` of the owner and the acceptance of the other; both **MUST** be identified persons. | E, S | High | WIP |
| `PTY-121` | The rights **MUST** be chosen one by one from a closed list: see, pay named payees, pay up to an amount. Rights to change PIN, phones, contacts, limits or relations **MUST NOT** be on it. | S | High | WIP |
| `PTY-122` | Where a court or a signed document gives the right to act, staff **MUST** enter it with the document by two persons, and the rights and the end **MUST** be those of the document. | S, I | High | WIP |
| `PTY-123` | The acting person **MUST** use the own sign-in and the own approval for every action. Record, receipt and message **MUST** name both persons. | S, E | High | WIP |
| `PTY-124` | The owner **MUST** be told of every payment made for them, **MUST** see everything the other has done, and **MUST** be able to end the relation at once with a session only. | E | High | WIP |
| `PTY-125` | The acting person **MUST NOT** be able to pay themself or a party they hold a role in, unless the owner has named exactly this payee. | S | High | WIP |
| `PTY-126` | When the relation ends, one of both dies or is restricted, or the document expires, every right **MUST** end at once and every open approval of the acting person **MUST** become void. | I, F | High | WIP |
| `PTY-127` | Payments of the acting person **MUST** count in the limits of the owner and in the amount of the relation, also when several arrive at the same moment. | P | High | WIP |


## 6. Operations

| Operation | Caller | Purpose | Approval |
|---|---|---|---|
| `party.Create` | `system` | Create a person or organisation in `prospect` | `none` |
| `party.Get` | `system`, `customer`, `staff` | Full values of registered fields for a purpose | `session`, `permission+reason` |
| `party.GetMasked` | `system`, `customer`, `agent`, `merchant`, `business`, `staff` | Masked view | `session`, `permission` |
| `party.CompareName` | `system` (`transfers`) | Compare a typed name with the registered one (`TRF-011`, `TRF-012`): the same, nearly the same with the right name, or another one without it | `none` |
| `party.GetHistory` | `staff` | Changes of a field with source, evidence, person and time; old values masked | `permission` |
| `party.FindByValue`, `party.SearchByName` | `system`, `staff` | Look up by keyed hash | `permission+reason` |
| `party.Update` | `customer`, `staff`, `system` | Change fields | `session`, `permission+reason`, `four-eyes+reason` for verified data |
| `party.AddDocument`, `party.SetIdentityNumber`, `party.AddContact` | `system`, `staff` | Record verified data | `permission` |
| `party.ChangePhone`, `party.CancelPhoneChange` | `system`, `staff`, `customer` | Change of number; `identity` calls after approval | `approve`, `four-eyes+reason` |
| `party.ClaimNumber`, `party.ConfirmNumber` | `system`, `customer` | Reassigned number | `session` |
| `party.DecideNumberClaim` | `staff` | Give or keep the number | `four-eyes+reason` |
| `party.ListCases` | `staff` | Open duplicates, number claims and reports of death with their deadline | `permission` |
| `party.AddRelation` | `system`, `customer`, `business`, `agent`, `staff` | Offer or record a relation | `approve`, `approve+` for `helper_of`, `permission+reason`, `four-eyes+reason` for `helper_of` |
| `party.AcceptRelation` | `system`, `customer`, `business`, `agent`, `staff` | Accept a relation | `approve`, `permission+reason` |
| `party.EndRelation` | `system`, `customer`, `business`, `agent`, `staff` | End a relation | `session`, `approve` for every kind but `helper_of`, `permission+reason` |
| `party.ListRelations` | `system`, `customer`, `business`, `agent`, `staff` | Relations | `session`, `permission` |
| `party.CheckRight` | `system` | Whether a party may act for another | `none` |
| `party.SetOwnership`, `party.PutNominee` | `system`, `customer`, `staff` | Owners and nominees | `approve`, `permission` |
| `party.SetLevel` | `system` (`onboarding`) | Level | `none` |
| `party.SetStatus` | `system`, `staff` | State | `permission+reason`, `four-eyes+reason` for everything except a restriction |
| `party.Merge`, `party.DecideDuplicate` | `staff` | Duplicates | `four-eyes+reason` |
| `party.MatchContacts` | `customer` | Which contacts are customers | `session` |
| `party.ReportDeath` | `customer`, `staff` | Nominee reports, staff confirm | `session`, `permission+reason` |
| `party.CancelDeath` | `staff` | Correct an error | `four-eyes+reason` |
| `party.Export`, `party.Erase` | `system` | Copy and erasure for `consent` | `none` |
| `party.PutExternalAccount`, `party.GetExternalAccount` | `system` | Details of an outside account | `none` |
| `party.PutNote`, `party.GetNote` | `system` | Private text | `none` |
| `party.SetCare`, `party.EndCare` | `customer`, `staff` | State and remove that more care is needed (`PTY-109`) | `session`, `permission+reason` |
| `party.GetCare` | `system` (`support`, `trust`), `customer` | The mark in force, for the purpose `more_care` | `session` |
| `party.DeletePrivate` | `system` | Delete an outside account or a private text | `none` |

## 7. Events

| Event | When | Content |
|---|---|---|
| `party.created` | A party was made | Party ID, kind |
| `party.changed` | Fields changed | Party ID, field names |
| `party.phoneChangeStarted`, `party.phoneChanged` | A change started or took effect | Party ID, effective time |
| `party.numberClaimed` | A claim was opened | Holder ID, claimant ID, deadline |
| `party.relationAdded`, `party.relationEnded` | A relation became active or ended | Relation ID, kind, the two IDs, reason code |
| `party.statusChanged` | State of a party or relation changed | ID, old and new state, reason code |
| `party.levelChanged` | Level changed | Party ID, old and new level |
| `party.guardianshipEnding` | Notice before majority | Relation ID, ward ID |
| `party.documentExpiring`, `party.documentExpired` | Before expiry; after the grace period | Party ID, document type code |
| `party.merged` | Two parties became one | Alias ID, surviving ID |
| `party.erased` | Data key destroyed | Party ID |

## 8. Errors

| Code | Reason | When | Customer sees |
|---|---|---|---|
| `WLT-1300` | `PARTY_NOT_FOUND` | Unknown or erased party | The person was not found |
| `WLT-1301` | `FIELD_INVALID` | Format or range wrong | Check the marked field |
| `WLT-1302` | `STATE_NOT_ALLOWED` | Change outside §3 or action not allowed in the state | This is not possible at the moment |
| `WLT-1303` | `CALLER_NOT_ALLOWED` | Level set by another caller | — (fault) |
| `WLT-1304` | `SEARCH_TOO_BROAD` | Partial name or no date of birth | — (staff) |
| `WLT-1305` | `KEY_SERVICE_UNAVAILABLE` | Data key cannot be unwrapped | The service is not available at the moment. Try again later |
| `WLT-1306` | `ERASURE_NOT_ALLOWED` | State or legal hold | — (staff) |
| `WLT-1307` | `NUMBER_IN_USE` | Number belongs to another party | This number needs a check. The bank will contact the applicant |
| `WLT-1308` | `CHANGE_ALREADY_OPEN` | A change of number is open | A change is already waiting, with its date |
| `WLT-1309` | `IDENTITY_ALREADY_REGISTERED` | Identity number held by another party | A registration exists. Sign in or use account recovery |
| `WLT-1310` | `DUPLICATE_UNDER_REVIEW` | Level blocked by an open case | The application is being checked |
| `WLT-1311` | `SECOND_PERSON_REQUIRED` | Same person proposes and approves | — (staff) |
| `WLT-1312` | `FIELD_NOT_PERMITTED` | Field or purpose not registered | — (fault) |
| `WLT-1313` | `REVEAL_LIMIT_REACHED` | Daily limit of full views | — (staff) |
| `WLT-1314` | `VERIFIED_FIELD_LOCKED` | Customer changes a verified field | This detail can be changed only with a new document, at a branch or in the identity check |
| `WLT-1315` | `RELATION_NOT_VALID` | Self, double or cycle | This link cannot be made |
| `WLT-1316` | `CONTACT_MATCHING_NOT_ALLOWED` | No consent | Allow contact matching in Data and consents |
| `WLT-1317` | `CONTACT_MATCHING_LIMIT` | Daily or call limit | Too many contacts were checked today. Try again tomorrow |
| `WLT-1318` | `NO_RIGHT_TO_ACT` | No active relation with the right | This account cannot be used for this action |
| `WLT-1319` | `PROOF_MISSING` | Phone or evidence not proven | The number or document has not been confirmed |
| `WLT-1320` | `PRIVATE_VALUE_NOT_FOUND` | Outside account or text is deleted, erased or unknown | The details are no longer stored |

## 9. Settings

| Key | Default | Bounds | Set by | Change |
|---|---|---|---|---|
| `party.nameParts` | given, father's, grandfather's | any subset with `given` | Country | Four-eyes |
| `party.ownerThreshold` | 25% | 5–50% | Country, Institution | Four-eyes |
| `party.majorityAge` | 18 | 14–25 | Country | Dated |
| `party.majorityNoticeDays` | 30 d | 7–90 d | Country, Institution | Live |
| `party.dataKeyCache` | 5 min | 0–5 min | Installation | Restart |
| `party.contactRate` | 60 per minute | 60–100 000 | Institution | Four-eyes |
| `party.protectedRate` | 60 per minute for each 100,000 customers | 10–600 | Institution | Four-eyes |
| `party.customersSigned` | 100 000 | 1–100 000 000 | Institution | Four-eyes |
| `party.keyTimeout` | 2 s | 0.2–10 s | Installation | Restart |
| `party.searchMaxResults` | 20 | 1–100 | Institution | Four-eyes |
| `party.staffRevealDailyMax` | 200 | 10–2 000 | Institution | Four-eyes |
| `party.exportMaxRecords` | 1 000 | 1–100 000 | Institution | Four-eyes |
| `party.contactProofLifetime` | 24 h | 10 min–7 d | Institution | Live |
| `party.claimHolderPeriod` | 14 d | 3–90 d | Country, Institution | Four-eyes |
| `party.claimCheckLifetime` | 30 d | 7–90 d | Institution | Four-eyes |
| `party.relationProposalLifetime` | 30 d | 1–180 d | Institution | Live |
| `party.helperMaxDays` | 0 | 0–1 825 d | Institution | Four-eyes |
| `party.documentReminderDays` | 30 d | 7–180 d | Country, Institution | Live |
| `party.documentGrace` | 30 d | 0–180 d | Country, Institution | Four-eyes |
| `party.contactMatchRequestMax` | 500 | 1–2 000 | Institution | Four-eyes |
| `party.contactMatchDailyMax` | 2 000 | 1–10 000 | Institution | Four-eyes |
| `party.textMaxLength` | 2 000 | 140–10 000 | Installation | Restart |
| `party.careNeeds` | `more_time`, `clearer_words`, `read_aloud`, `trusted_person` | list of codes that name help, never a cause | Institution | Four-eyes |
| `party.careContacts` | `app`, `call`, `branch` | list of codes | Institution | Four-eyes |
| `party.careMaxDays` | 365 d | 30–1 095 d | Country, Institution | Live |
| `party.findableDefault` | off | on, off | Country | Four-eyes |

## 10. Permissions

| Permission | Allows | Operations |
|---|---|---|
| `wallet.party.view` | Read masked records and relations | `party.GetMasked`, `ListRelations`, `ListCases` |
| `wallet.party.reveal` | Read full values with a reason | `party.Get` |
| `wallet.party.search` | Look up by value or name | `party.FindByValue`, `SearchByName` |
| `wallet.party.edit` | Change data with evidence | `party.Update`, `AddDocument`, `SetIdentityNumber`, `AddContact`, `ChangePhone`, `CancelPhoneChange`, `AddRelation`, `AcceptRelation`, `EndRelation`, `SetOwnership`, `PutNominee`, `SetCare`, `EndCare` |
| `wallet.party.history` | Read field history | `party.GetHistory` |
| `wallet.party.merge` | Propose or approve merges and duplicate decisions | `party.Merge`, `DecideDuplicate` |
| `wallet.party.status` | Change state | `party.SetStatus`, `ReportDeath`, `CancelDeath` |
| `wallet.party.claim` | Decide number claims | `party.DecideNumberClaim` |
| `wallet.party.export` | Prepare or approve exports | Needed as well for `ops.RequestExport` with personal columns |

## 11. App pages

None. The module has no plugin of its own; the pages of `onboarding`, `security` and `home` call its operations.

## 12. Portal pages

Customer record with masked values and reveal, relations and owners, duplicate cases and merging, number claims, death reports, exports: [operations portal](../ui/operations-portal.md).

## 13. Acceptance examples

| ID | Given | When | Then |
|---|---|---|---|
| `PTY-012/a` | A staff search with the part `Abe` and no date of birth | `party.SearchByName` is called | `WLT-1304`; nothing is returned |
| `PTY-020/a` | Two registrations prove the number `+251900000001` in the same second | Both add the contact | One contact is `verified`; the other request receives `WLT-1307` and one number claim exists |
| `PTY-023/a` | A claim is `waiting_holder` and the holder does not sign in for 14 d | The claimant passes the check and staff decide | The number is `transferred`, the old contact is `replaced`, two events `party.phoneChanged` exist |
| `PTY-025/a` | A change of number is in `cooling_off` | The customer reports fraud before the period ends | The change is `cancelled` and the old number stays verified |
| `PTY-030/a` | A party holds the verified identity number `A123` | An unauthenticated registration gives `A123` | `WLT-1309`; no party ID appears in the answer |
| `PTY-033/a` | A merge is proposed by one member of staff | The same member approves it | `WLT-1311`; the case stays `merge_proposed` |
| `PTY-035/a` | Party B was merged into A | `party.GetMasked` is called with the ID of B | The answer carries the ID of A |
| `PTY-040/a` | The module `insight` asks for `date_of_birth` with purpose `spending` | `party.Get` is called | `WLT-1312` and an alert; no field is returned |
| `PTY-043/a` | A member of staff has revealed 200 parties today | The 201st reveal is asked | `WLT-1313` and an alert |
| `PTY-050/a` | A verified date of birth | The customer sends `party.Update` with another date | `WLT-1314`; history has no new row |
| `PTY-061/a` | A cashier relation is ended at 10:00:00 | The cashier approves a refund at 10:00:06 | `WLT-1318` |
| `PTY-065/a` | A ward reaches 18 on 2027-03-10 | The day begins in the zone of the institution | The guardian relation is `ended`; on 2027-02-08 one `party.guardianshipEnding` was published |
| `PTY-070/a` | A person owns 50% of a company that owns 60% of the organisation | Owners are computed with 25% | The person is a beneficial owner with 30% |
| `PTY-082/a` | 1 900 distinct numbers were checked today | A call sends 200 new numbers | `WLT-1317`; no answer for any of them |
| `PTY-091/a` | A nominee reports a death without a document | Staff have not confirmed it | The state stays `active` |
| `PTY-014/a` | The key service does not answer | A full read is asked and the key is not cached | `WLT-1305` after 2 s; no value is returned |
| `PTY-018/a` | A cell with 1,000,000 customers; an intruder in `people` | All protected values are asked for | 600 persons are opened, the key service refuses the rest of the minute, and the watch replaces the instance |
| `PTY-101/a` | A customer saved the outside account `xac_` with a name, was closed and then erased | `party.GetExternalAccount` is called | `WLT-1320`; the backup of the day before holds only ciphertext without its key |
| `PTY-102/a` | The same customer enters the same bank and account number twice | `party.PutExternalAccount` is called the second time | The first ID is returned; one row exists |

## 14. Decisions taken here

| Decision | Reason | How to change it |
|---|---|---|
| The keys opened in a minute are signed values: `party.contactRate`, and `party.protectedRate` for each begun 100,000 of `party.customersSigned`. The operator renews the first from three times the highest minute of 28 days; the program raises neither by itself, and a new value does not forget what the minute has opened | W-0037, Q-22. A rate that follows the use follows an attacker too | ADR |
| Two data keys per party, erasure by destroying them | Deletion also reaches backups and leaves the ledger complete | ADR |
| Name search only by exact parts plus date of birth | Encrypted names cannot be searched partially without leaking them | ADR |
| A verified phone passes to a new person only after a holder period, an identity check and a staff decision | Operators reassign numbers; automatic transfer would hand over accounts | `party.claimHolderPeriod` |
| The module learns the consent `contacts_matching` from events of `consent` | The module may not call other modules | Module map |
| The level is lowered by `onboarding` after `party.documentExpired` | Only `onboarding` sets levels | — |
| A person who returns after erasure becomes a new party | The erased data cannot be matched any more | — |
| A wrong merge is not undone by an operation | Later movements and relations depend on the surviving ID | ADR |
| An address without a proof stays `pending` and does not end by time; only a phone number and an email address do. A value that is proven takes the place of the same value that waited | Most addresses are never proven, and a service needs them | §3.3, `party.contactProofLifetime` |
| Persons are not findable by phone contacts until they allow it | Nothing is switched on for a person without a choice | `party.findableDefault` |
| `party.SetStatus` with `active` on a restricted party lifts the open reasons of the named source only | A lift by one source must not end the block of another | ADR |
| A legal hold is kept in this module from what `consent` tells | The module may not call other modules | Module map |
| A key above the registered rate is refused also for a task; windows for bulk tasks are not built | Stricter than `PTY-018` allows | With the first bulk task |
| A search refuses wildcard characters, a trailing full stop or hyphen, and a missing or incomplete date of birth; a part that is merely short is a part | Names can be one character long | ADR |
| Only a date of birth known to the day can be searched | A search needs the full date | — |
| Character classes for names come from `icu_properties`, a component of the listed `icu` | Marks and punctuation of every script | W-0013 |
| Nominees are parties | One person is one party, also when only named | — |
| Details of outsiders belong to the customer who entered them | One place for personal data, and one act of erasure reaches all of it | ADR |
| Each replica drops the keys of erased parties itself, at latest one second after the erasure | No message reaches every replica | With a broadcast |
| A proof of a number is checked by what the program gives the module; without such a check every proof is refused with `WLT-1319`, also from staff | The module cannot judge a proof | With `identity` |
| For another person only these modules act: `identity` (change, claim, confirmation), `onboarding` (claim), `risk` (cancellation). A customer acts for itself only | The operations are open to every module; fewer is stricter | Module map |
| A party with a verified phone gets another verified phone only by a change with its waiting time | `party.AddContact` must not pass by `identity.coolingOff` | ADR |
| Waiting times are measured by the clock of the database, with floors there: change 1 h, holder period 3 d, identity check 7 d | A caller cannot shorten them | The settings |
| A block or death of the party cancels its open change of number | A security event | ADR |
| The identity check of a claimant counts only if `onboarding` set a level above `level0` after the claim was opened | An older check says nothing about who holds the number now | ADR |
| One open claim for each number and for each claimant | No flood of claims | — |
| Name and date of birth are equal also when the name parts of one contain those of the other; face references are not compared, none is stored yet | More cases are seen, not fewer | With `face_ref` |
| Only an open duplicate case can be merged; a merge needs both parties free of open number claims and dead persons never merge | Nothing is moved while its owner is in doubt | ADR |
| A merge that meets another one of the same party answers `WLT-0006` at once | `PTY-033` | — |
| The survivor takes the open restrictions and legal hold of the alias; a second verified phone arrives unproven | A merge gives no new access and lifts no block | ADR |
| A death is recorded by staff with a document through `party.ReportDeath`; an active nominee can only report; `party.CancelDeath` is the one way from `deceased` to `restricted` (§3.1 does not draw it): the first member of staff asks, a second confirms; ended relations stay ended | `PTY-093` is a MUST | Maintainer draws it in §3.1 |
| The restriction after `party.CancelDeath` is lifted only by the next `party.SetLevel` of `onboarding`, taken as the new identity check | No other module checks identity | Module map |
| A person reads and changes only itself; the masked view also reaches the party it acts for, and a change needs the right `manage` there | Stricter than the operation table | ADR |
| An update with a verified field, name, organisation or `verified: true` needs evidence, and from staff two persons; of the modules only `onboarding` updates | A register answer arrives there | Module map |
| Date of birth and gender count as verified from level `level1` or with any verified name; a customer never changes them then | No flag is stored for them | With a flag |
| The history shows old names and language masked or plain and every other old value as `••••`; a change by a module carries the institution as actor and the module as source | Evidence of identity is not shown again | ADR |
| Each kind of relation is created by named modules; a person offers a role only towards itself or a party it manages, and never `owner_of`, `director_of`, `guardian_of`, `super_agent_of` | Nobody gives himself a right | ADR |
| Kinds with acceptance are accepted only by the person who receives the role; persons never end `guardian_of`, `owner_of`, `director_of` | A check by a module or staff must not replace the consent | ADR |
| `party.CheckRight` answers only for parties that are both `active`; an organisation needs a relation with evidence, and `valid_to` is the day its evidence expires | §3.2 and `PTY-071`, stricter reading | ADR |
| The day of majority, of the notices of a document and of the daily limit of staff is the day in the time zone of the institution; the days on which a document is noticed stand in clear | The daily job cannot open every key | ADR |
| `party.SetOwnership` takes direct holdings with evidence and computes through ten organisations; nominee shares never exceed the whole, a smaller sum is incomplete | One nominee is put at a time | ADR |
| `party.guardianshipEnding` carries no day: it gives away the date of birth, so the receiver asks for it | §11 | §11 |
| The check of `PTY-001` takes a table to be in `vault` only where its module is wholly in `vault` or its heading says so | Stricter reading | State it in the heading |
| Outside accounts and texts are stored and read only by the module that stored them; `movement` reads accounts with `instruction`; only accounts are stored once | §15 lists no other reader | §15 |
| A contact match needs a consent noted from `consent`; numbers outside E.164 refuse the call | Nothing is matched by guess | ADR |
| The mark of `PTY-109` is one per person, sealed with the key of the person, and removing it leaves no copy; the history does not name it | It says nothing about a cause, but a reader could guess one | ADR |
| Staff who enter the mark give the reference of the consent; staff may remove it without one, because removing never harms | `PTY-109` | New requirement |
| `party.GetCare` is open to the person, `support` and `trust` only; every other module is refused by the contract, and a wrong purpose raises an alert | `PTY-110` | ADR |
| A helper (`helper_of`) is offered by the owner with `approve+` or entered by two of the staff from a document, which is active at once. Sum, payees, rights and end never change afterwards: another agreement is another relation. Without `party.helperMaxDays` nobody gets one; the end of a document is not bounded by it | `PTY-120` to `PTY-122`: what the owner has approved is what counts | `party.keep_help` |
| The rights of a helper have names of their own (`help.…`), and no other kind may carry them | `view` or `manage` would open to a helper what was made for guardians and companies | ADR |
| A helper pays no bill and sends nothing to an account outside | Nobody can tell whose account at a biller or another institution it is, so `PTY-125` could not be kept | A confirmed holder of the account |
| The owner and the helper end the relation with a session; every other kind needs an approval as before | `PTY-124` | — |

## 15. Fields registered for modules

The table is configuration of the release. A module reads no field that is not listed for it. `name_display` is the display name; `phone` and `email` are the primary verified contacts.

| Module | Fields | Purpose |
|---|---|---|
| `identity` | `phone`, `email`, `language`, `name_display`, `date_of_birth`, `face_ref` | `sign_in`, `recovery` |
| `onboarding` | all fields of the applicant | `identity_check` |
| `consent` | all fields through `party.Export`; `name_display`, `date_of_birth` | `privacy_request`, `guardian_consent` |
| `message` | `phone`, `email`, `language`, `name_display` | `delivery` |
| `risk` | `name_display`, all name parts, `date_of_birth`, `residence_country`, `identity_number`, `address`, beneficial owners | `screening`, `case` |
| `account` | `name_display`, `address`, `language` | `statement` |
| `transfer`, `payment` | masked `name_display`; own outside accounts and texts | `payee_confirmation`, `own_records` |
| `movement` | outside account of the instruction | `instruction` |
| `card` | `name_display`, `address`, `phone` | `card_issue` |
| `lending` | name parts, `date_of_birth`, `identity_number`, `address`, `phone`, `segment` | `credit_application` |
| `agent`, `merchant`, `business` | masked `name_display`; for their organisation legal name, registration number, activity code, `address`; own outside accounts and texts | `counterparty`, `agreement`, `own_records` |
| `savings`, `market`, `insight` | masked `name_display`, `language`, `segment`; own texts | `membership`, `offer`, `own_records` |
| `support` | masked values; `phone` to call back; own texts; the mark that more care is needed | `support_case`, `own_records`; `more_care` for the mark alone |
| `trust` | the mark that more care is needed | `more_care` |
| `report` | fields named in a regulatory report, through an export job | `regulatory_report` |

### 15.1 What an adult who acts for another adult may do

A closed list. An operation that is not in it refuses such a person, also one that only reads. The program of each part holds the list (`OF_HELPERS`) and asks `party.CheckRight` for every call.

| Right of a helper | What it opens | Which |
|---|---|---|
| `help.view` | See the wallets of the owner with balance and entries; every relation has it | `wallet.List`, `wallet.Get`, `wallet.GetBalance`, `wallet.ListEntries`, `movement.Get` |
| `help.pay_named` | Pay the payees that the owner has named, within the sum of the calendar month | `transfer.Prepare`, `movement.Quote`, `movement.Submit` |
| `help.pay` | Pay any payee within the same sum, except the acting person and parties in which that person holds a role | The same |

Payments of these rights are transfers to another wallet and payments to a merchant. Everything else stays with the owner: cash, exchange, money to an institution outside, bills, standing orders and money between the own wallets.
