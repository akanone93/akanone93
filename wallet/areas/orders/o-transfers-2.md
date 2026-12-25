@w /home/user/wt/w3-04
# ORDER: transfers: Schedules; Requests and splits; Sending back, blocking, recalls and notes (W3-04.6, W3-04.7, W3-04.8). Side A
Worktree /home/user/wt/w3-04, branch work/w3-04, workspace folder wallet/backend.
OWNS: wallet/proto/wallet/v1/transfers*.proto, wallet/backend/modules/transfers, wallet/backend/fakes/transfers-fake, registers and samples of this module, migrations 0200 to 0209, wallet/docs/modules/transfers.md (status, "Decisions taken here"), wallet/notes/w3-04.md.
DO all, one commit each:
1. Schedules (TRF-040..050).
2. Requests and splits (TRF-060..068).
3. Sending back, blocking, recalls and notes (TRF-070..077, TRF-083).
Everything is green. Read the note first. Schedules and recalls move money only through a quote and a submission of `movement`; a schedule rests on a mandate of `movement` (`PutMandate`). Which right of `party.CheckRight` an operation needs is not said: acting for somebody else stays refused. A row that needs a movement type that is not there (`fx_conversion`, `claim_transfer`, `account_transfer`) stays SPEC and is named.
ATTACK in the tests:
- one date of a schedule paid twice: two jobs at once, a stop after each step, an unknown answer of `movement`, a change, pause or cancel in the same moment; a date missed for days; the amount, receiver or rhythm raised after the approval; a schedule of another person by its ID
- a request or a split paid twice, by somebody it was not sent to, after its end, with another amount; requests used to flood a person or to find out who has a wallet or has blocked whom
- a recall for a payment of somebody else, twice, above the amount, after its time; money taken back without the yes of the receiver; two answers at once
- the text of a note or request with links, control characters or too long; names, numbers and notes in logs, errors and events
LEAD (wins over everything above it in this order): edit only inside wallet/. Commit on the branch of the worktree, do not push. End each commit message with exactly these two lines: `Co-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>` and `Claude-Session: https://claude.ai/code/session_014sqvrY5pZg9L7JvvD7kxH9`. Limits and time limits come from settings or registers, never from constants. Money rules stand in the database and are tested as the role of the module, with direct SQL writes that must be refused. Mark a row WIP only if its code exists and runs; a row that is built in part stays SPEC and is named in the note. Access rights, signing, PIN, sessions, approvals, a new library: do not decide; keep it refused, name the question in the report. PTY-093, the purpose `permit` of IDN-078 and callers of consent.SubmitPart stay refused. Never retry a test into green, never `--no-verify`. Another module is hostile: check every answer of a port (owner, currency, amount, identity of the thing asked for). At most 130 calls; do not stop while a part of the order can still be built; if the end comes earlier, commit what is green and say which parts are open.
@pack modules/transfers.md --sec 2.1,2.2,2.3,2.4,2.5,2.6,2.7,2.8,3.1,3.2,3.3,3.4,3.5,3.6,4 --req TRF-040..050,TRF-060..068,TRF-070..077,TRF-083 --ops transfer.CreateSchedule,transfer.ChangeSchedule,transfer.ListSchedules,transfer.PauseSchedule,transfer.ResumeSchedule,transfer.CancelSchedule,transfer.CreateRequest,transfer.ListRequests,transfer.AnswerRequest,transfer.RemindRequest,transfer.CancelRequest,transfer.CreateSplit,transfer.CloseSplit,transfer.BlockSender,transfer.UnblockSender,transfer.RequestRecall,transfer.AnswerRecall,transfer.EscalateRecall,transfer.ListRecalls
@api wallet/backend/modules/transfers
@api wallet/backend/modules/movement
@note wallet/notes/w3-04.md
