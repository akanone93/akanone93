@w /home/user/wt/w2-04
# ORDER: risk: faults of the review, missing tests, the suite against the real module. Side A
Parts 1 to 3 are built and green; read the note first. Worktree /home/user/wt/w2-04, branch work/w2-04, workspace folder wallet/backend.
OWNS: wallet/backend/modules/risk, wallet/backend/fakes/risk-fake, registers and samples of this module, migration 0148 (0140 to 0147 may still be changed where a rule stands in them), wallet/docs/modules/risk.md (status, "Decisions taken here"), wallet/notes/w2-04.md.
DO all, one commit each:
1. Two holes in the database, each with a test that writes as the role of the module and names the error:
   a) `guard_case` lets `system` release a held movement whenever its screening is clear. It may do so only if the screening was the ONLY reason of the hold (`covered` holds `SCREENING_UNCLEAR` and nothing else); a movement also held by a rule, a limit or a list needs its person.
   b) `guard_kept`: a second prolongation passes with the names of the first one, the case may be any case, and a person concerned may prolong. Keep every prolongation as an added row (history, never changed) with new end, case, reason, first and second person; `ends_at` grows only together with such a row of the same cause. Two different persons, none of them in conflict (`risk.conflicted`) with the reporter or the holder of the wallet; the case is an undecided or confirmed `customer_report` about this very report. An amount never stays kept after its end.
2. Tests for what has none: `ReturnCase`, `LinkCases`, `AddEvidence`, files, `ListStaffLinks`, `ListSuspicionReports`, `CloseInformationRequest`, daily rules, the list entries of a suspicion, a confirmed match to its end, a late screening result (also: held by a rule as well, then it is not released). For each: the good way, the wrong caller or right, a repeat with the same key, the person concerned. A fault found this way is corrected.
3. The 60-line rule: `step`, `decide_act`, `keep`, `release_kept`, `ask_information`, `given`, `take`, `case_of_id`, `set_party_rating`, `open_case_now`, `rule`, `judge` are longer. Divide them by meaning; no change of behaviour.
4. `suite::run` against the real module, as wallet/backend/modules/wallets/tests/server/interface.rs does it for its module. What the suite finds is corrected in the module, never in the suite. What cannot pass because a right or a caller is not decided is named in the note, not skipped silently.
5. `make wallet-registers` (root of the worktree), commit only the file of risk (registers/settings/risk.json), then `make wallet-registers-check`.
`GetSuspicionReport` refuses every module as caller and the kinds `aml` and `insider` stay invisible in the case operations: both are not yours to change.
@note wallet/docs/module-howto.md
@note wallet/notes/w2-04.md
@api wallet/backend/modules/risk
@pack modules/risk.md --sec 4.6,4.7,4.8,15 --req RSK-063,RSK-066,RSK-084,RSK-085,RSK-090..099 --ops risk.ReturnCase,risk.LinkCases,risk.AddEvidence,risk.CloseInformationRequest,risk.ListStaffLinks,risk.ListSuspicionReports,risk.ReleaseAmount
