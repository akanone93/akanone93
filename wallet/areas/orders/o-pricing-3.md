@w /home/user/wt/w0-12-5
# ORDER: the interface of pricing-limits, and prices that can be released. Side A
Branch work/pricing-3, workspace folder wallet/backend. No survey. 110 calls; a handover costs more than going on. Commit each point.
OWNS: wallet/backend/modules/pricing-limits, its interface and fake, wallet/proto/wallet/v1/{pricing,pricing_events}.proto (new), wallet/registers (generated, samples of pricing), wallet/backend/modules/configuration/src/{owner,prices}*.rs, migrations 0424 is taken: 0425, 0426, 0428, the status columns and "Decisions taken here" of pricing-limits.md, wallet/notes/pricing-3.md. Not wallet/backend/kit and parts: another helper works there. `movement` calls the crate directly and goes on doing so: no function that it uses changes its meaning.
DO:
1. The interface as all other modules have it (pattern: modules/wallets, the smallest): all operations of §6 with caller and approval exactly from the table, types from §3 and §4, events of §7, errors of the module, samples, the fake, `make wallet-registers`, `make wallet-errors-gen`, tests of the interface (`suite`). Personal fields into modules/consent/register.tsv.
2. The operations behind it, with the tables that exist: GetRemainingLimits (own person only; staff with permission), GetFeeList and GetRates (public, from the active snapshot, with the instant from which they hold, cacheable, no trace of a customer), SetOwnLimit and CancelLimitRaise (a lower limit at once, a raise after `pricing.limitRaiseDelay`, once for a repeat), GrantTemporaryLimit, ListRates, ConfirmRate, EnterRate, TrialRules.
3. `pricing_limits::Surroundings` from the snapshot of `configuration` and the reference data, `configuration::Prices` registered where the module is built, so that a release with a price can go from draft through check and trial to active in one test.
4. A higher exchange margin, and a new or higher charge of any kind that a customer pays, counts as a fee increase for the notice (PRL-052, the stricter reading; correct the row under "Decisions taken here").
ATTACK in the tests: remaining limits of another person; a raise and a payment at the same moment; a raise cancelled and asked for again to get around the delay; two raises in parallel; a rate entered by hand with a jump, with a wrong scale, confirmed by the person who entered it; a temporary limit without an end; a fee list asked for a thousand times; a price that is active before its notice.
@note wallet/notes/controls-3.md
@pack modules/pricing-limits.md --sec 3,4,6,7,8 --req PRL-020..035,PRL-040..053
@lines wallet/backend/modules/pricing-limits/src/owner.rs 60,200
@lines wallet/backend/modules/pricing-limits/src/lib.rs 1,140
@api wallet/backend/modules/pricing-limits
@api wallet/backend/modules/wallets
