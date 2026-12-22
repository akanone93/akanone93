# CR-0007 Early contracts of the USSD delegates

| | |
|---|---|
| From | wallet, `claude/cool-cerf-suik3f` |
| To | platform (USSD) |
| Date | 2026-12-22 |
| State | open |
| Needed before | USSD in the wallet system (package W7-04) |

## Need

The plan for USSD lets the institution verify the PIN and store the data of the channel, through two delegates. The wallet system is that institution's side. Requirements `PLT-040` to `PLT-043`.

## Proposal

1. The contract files of both delegates (sign-in, storage) are merged before their implementation, with example messages, error codes, time limits and the rules for signatures.
2. The sign-in delegate has two steps. `Start` gets the phone number confirmed by the operator and answers without a PIN, so that the menu opens at once. `Verify` gets the PIN, either for private pages of this session or for one action with the hash of its summary. Both answer with: result, token, lifetime, user context (`roles`, `active_role`, `level`, `language`, `features`), remaining attempts, time of unlock, and a text key for the refusal.
3. The PIN travels encrypted to the institution (HPKE to a public key of the institution), so that the platform's memory holds it only between keypad and encryption.
4. The storage delegate has versions, size limit, expiry per entry, and an operation that deletes everything of one person.
5. An operation with which the institution ends running USSD sessions of a person (emergency stop, blocked access).
6. An example adapter of the platform's side in its test kit, so that both sides can be tested without an operator.

## Not asked

No change of the menu model.

## Until then

The wallet system builds against an own simulator with the expected contract, and adapts when the final files are merged.

## Acceptance

The contract suite of the wallet system passes against the platform's test kit.

## Answer

—

## History

| Date | By | Entry |
|---|---|---|
| 2026-12-22 | wallet | Written |
