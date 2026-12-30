@w /home/user/wt/w6-05
# ORDER: marketplace: Referrals; Partner pages: partner, mini apps, versions (W6-05.10, W6-05.11). Side A
Worktree /home/user/wt/w6-05, branch work/w6-05, workspace folder wallet/backend.
OWNS: wallet/proto/wallet/v1/marketplace*.proto, wallet/backend/modules/marketplace, wallet/backend/fakes/marketplace-fake, registers and samples of this module, migrations 0338 and 0339, wallet/docs/modules/marketplace.md (status, "Decisions taken here"), wallet/notes/w6-05.md.
DO all, one commit each:
1. Referrals (MKT-110..114).
2. Partner pages: partner, mini apps, versions (MKT-120..124).
0. First, own commit, what the part before left open: (a) `MKT-082`: a redemption for the own wallet, a fee or a partner coupon, by an added field of the request that the approval covers; an unknown target is refused; (b) a sweep asks `movement` again for redemptions, takes and rewards without an answer (same movement ID, longest untried first), so that no points are held for ever because the customer does not repeat; (c) a marketing message that fails is tried again, with a bound and after a new `consent.Check`; (d) a stop at every boundary of the jobs for links, expiry, report and marketing.
3. MKT-125 (translator for licensed third parties), and what is missing of MKT-060 (categories, paid places marked as such), MKT-061 (contact and complaint way in the list) and MKT-065 (service levels stored, an alert at a missed one). Fields are only added to the messages, never changed.
4. The end of a partnership (MKT-123): accesses end, mandates end, open payments and refunds are carried to their known end, an ended partner can still refund for the time the document names and nothing else.
A private key of a partner never reaches this module; a key is known by its public part and fingerprint, two at a time as the document says; an ended key is refused at once.
What other modules answer comes through traits of ports with a stand-in in the tests; the real side refuses until it is joined, and an absent answer is never a yes. Never change another module.
Every change has one answer for each key and `step_boundary` before every commit and every call outside (RULES, STOPS); one test stops each flow of several steps at every boundary and repeats it.
Personal data only as vault references, masked values and keyed hashes, as section 2 says; never in a log, error, Debug or event. Work fast: a whole part (SQL, code, tests) before its first run; no exploring beyond this file.
The list `LATER` of tests/server/interface.rs is empty at the end.
ATTACK in the tests: a referral of oneself, by the same phone or device, paid twice or before the condition holds, more than the limit of a person; a key added by one user without `company.partner.approve`, used after its end, or of another partner; a call signed with a replayed or old signature; a partner who asks for a customer by number and learns who exists; a closing while refunds are open; an ended partner who reads data, charges a mandate or refunds more than was paid; the module role writing a key or a referral reward past the guards.
@note wallet/notes/w6-05.md
@pack modules/marketplace.md --req MKT-082,MKT-060,MKT-061,MKT-065,MKT-125,MKT-030..038
@pack modules/marketplace.md --sec 2.1,2.8,3.1,3.6,5.7,6,7,8,9,10,14 --req MKT-110..114,MKT-120..124 --ops market.CreateReferral,market.RotateKey,market.ListObligations,market.Close
