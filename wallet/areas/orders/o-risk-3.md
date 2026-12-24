@w /home/user/wt/w2-04
# ORDER: risk: Rating and monitoring; Cases; Release, refusal, kept amounts, requests for information (W2-04.7, W2-04.8, W2-04.9). Side A
Worktree /home/user/wt/w2-04, branch work/w2-04, workspace folder wallet/backend.
OWNS: wallet/proto/wallet/v1/risk*.proto, wallet/backend/modules/risk, wallet/backend/fakes/risk-fake, registers and samples of this module, migrations 0140 to 0149, wallet/docs/modules/risk.md (status, "Decisions taken here"), wallet/notes/w2-04.md.
DO all, one commit each:
1. Rating and monitoring (RSK-070..086).
2. Cases (RSK-090..092, RSK-097).
3. Release, refusal, kept amounts, requests for information (RSK-093..096, RSK-098, RSK-099).
FIRST, own commit, faults of the last part: `risk.releaseLimit` (above it a second person decides; without a readable limit nobody releases alone); deadlines of cases and every other number from the settings (LIM-001), not from constants; the clearance of all hits of a screening in one query; `ReceiveScreeningResult` reads the person before its transaction and checks inside that nothing changed; a rule that refuses everything for a whole type is refused as before (the check was made looser: take that back); a call answered with WLT-1700 can be repeated with the same key. Tests for: deciding a screening case to match and no match, WLT-1709, a late release, the restriction of a party, the notice to the owner. Then `suite::run` against the real module.
`GetSuspicionReport` refuses every module as caller; its list of callers is not yours to change.
ATTACK in the tests: the customer learns that a report of suspicion exists, also through error, time, status or an event; staff without the right reads or lists a report; a rating lowered by one person or by the person who raised it; a case closed by somebody it is not assigned to or by the person it is about; an amount released twice, partly or after its deadline; an amount kept without an end; two persons decide the same case at the same moment; a request for information answered by somebody else.
@note wallet/docs/module-howto.md
@note wallet/notes/w2-04.md
@api wallet/backend/modules/risk
@pack modules/risk.md --sec 2.6,2.7,2.8,2.9,2.10,3.2,3.3,3.5,4.6,4.7,4.8 --req RSK-070..086,RSK-090..092,RSK-097,RSK-093..096,RSK-098,RSK-099 --ops risk.GetPartyRating,risk.SetRating,risk.ApproveSuspicionReport,risk.GetSuspicionReport,risk.ListSuspicionReports,risk.OpenCase,risk.ListCases,risk.GetCase,risk.AssignCase,risk.ReturnCase,risk.LinkCases,risk.AddEvidence,risk.DecideCase,risk.KeepAmount,risk.ReleaseAmount,risk.RequestInformation,risk.CloseInformationRequest,risk.GetInformationRequest,risk.AnswerInformationRequest
