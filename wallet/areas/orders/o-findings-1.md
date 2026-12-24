@w /home/user/wt/w1-07
# ORDER: open findings of configuration, messages and parties. Side A
Worktree /home/user/wt/w1-07, workspace folder wallet/backend. The three modules are built; you close what their notes and wallet/notes/open-findings.md name.
OWNS: wallet/backend/modules/{configuration,messages,parties} with their fakes, protos, registers and samples, migrations 0106 to 0109, 0126 to 0129 and 0099, wallet/docs/modules/{configuration,messages,parties}.md (status, "Decisions taken here"), wallet/notes/{w1-07,w2-05,w2-01}.md, the rows of these modules in wallet/notes/open-findings.md. Who may call an operation, and with which approval, is not yours to change.
DO all, one commit each:
1. Configuration, evidence. Clearing the emergency switch carries the signatures of the two staff persons over its exact content (feature, scope, number, time), and every part checks them itself in the same way as those of a release; switching it on stays possible at once by one person. "Active in test" is signed too and never counts in a live cell. A repeated call with the same key and content gives the stored answer, with other content `WLT-0007`.
2. Configuration, missing: the result of a silent run (CFG-031, `WLT-1702`), `GetEffective` for one person, the differences of a newer country pack.
3. Configuration, need of the area money: fees and limits reach a part as released settings through the `Reader`, checked by the part, typed, with currency and exponent, by institution, country, level and product; a missing, unknown or contradicting value is refused, never replaced by a default. Close the line in wallet/areas/money.md.
4. Messages, MSG-022 in every language: the words for a secret and for asking stand as data of each language next to the translations, are matched after normalisation (case, marks, width, look-alike letters, words without spaces between them); a language without such data cannot release a template. Links also without a scheme and with look-alike letters. A stop reaches calls that are under way: no further attempt leaves after it, and an attempt whose outcome is unknown is not repeated by itself.
5. Parties: `party.guardianshipEnding` carries IDs only; name and level of a person by ID for `movement` as an operation that already stands in the document, with masked names where the document says so; close the line in wallet/areas/money.md. If the document names no such operation, build nothing and say so in the report.
6. PTY-001: a build check that fails when a column of another module is marked `personal`, with a test that shows it. If columns of other modules fail it today, list them in the note and in the report; do not change them.
ATTACK in the tests: a cleared switch with one signature, with two of the same person, with those of another feature, cell or number, or replayed after a new stop; a release that is only active in test inside a live cell; a limit with another currency, a negative one, or one of another country; a request for a PIN hidden by letters of another alphabet, by zero-width characters, by full-width digits or split over two placeholders; a name asked for by somebody without the right, or by trying IDs one after the other.
@note wallet/docs/module-howto.md
@note wallet/notes/w1-07.md
@note wallet/notes/w2-05.md
@note wallet/notes/w2-01.md
@pack modules/configuration.md --sec 5.5,6,14 --req CFG-031,CFG-040..048
@pack modules/messages.md --sec 6 --req MSG-020..032,MSG-040..048
@pack modules/parties.md --sec 6 --req PTY-001,PTY-065
@api wallet/backend/modules/configuration
@api wallet/proofs
