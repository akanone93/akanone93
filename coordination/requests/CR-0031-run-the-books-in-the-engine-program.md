# CR-0031 Run the books in the engine program

| | |
|---|---|
| From | wallet, role W-CORE, `feat/ready-wallet-core` |
| To | wallet, role W-ENGINE |
| Date | 2027-01-02 |
| State | open |
| Needed before | the first full run of the system: without it no wallet falls asleep, no unclaimed money is counted and no file of the insurer is made |

## Need

`parts/books` serves `ledger`, `wallets`, `pricing-limits` and `settlement` and holds their jobs. Only its own tests start it: no program of `parts/engine` calls `books::Books`. So the sweeps of wallets, dormancy and unclaimed money are built and tested, but do not run in an installation.

## Proposal

1. The program of the engine reads `Books::read` with its settings, serves it with the modules it has composed already (`books::Made`), and starts its jobs. An installation without the addresses does not start (`books::KEYS`).
2. Two facts that the jobs need and that only the program can give: the country pack of the release (`books::Packs`), and for the file of the insurer the names of the holders, asked of `parties` with the purpose `insurer_file` (`WAL-095`). Nothing calls `Packs::make` today, and no program may ask `party.Get` for this purpose.
3. The right for that one question stands in the operation table of `party` first; the names go only into the sealed file, never into a log, an event or the schema `wallet`.
4. Several instances may run the jobs at once; the sweeps allow that (migration 0523).

## Not asked

Changes of the jobs or of `parts/books`: these are mine. Say what has to be different there.

## Until then

Nothing is wrong in the books: a wallet stays active longer than it should, and nothing is paid to the insurer or the state.

## Acceptance

The program of the engine answers at the four addresses and its health names them; a test moves the clock past `dormancy` and finds the wallet asleep without a call from outside.

## Decisions

Written by the receiver. One line for each point that the maintainer has to decide, answered in the receiver's own conversation.

| No. | Question to the maintainer | Recommendation | Answer | Date |
|---|---|---|---|---|

## Delivered

Written by the receiver: branch, commit or pull request; what differs from the proposal and why; files of the contract; tests with their commands and results; what the sender has to change now.

## History

| Date | By | Entry |
|---|---|---|
