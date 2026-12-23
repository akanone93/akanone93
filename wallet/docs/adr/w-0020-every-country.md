# W-0020 Usable in every country: places, collections and rights set by law

**Status:** Accepted, 2026-12-23 (goal set by the maintainer: usable in Africa, America, Asia and Europe).

## Context

The rules of a country are already data: a country pack fixes currencies, limits, deadlines, taxes and texts, and no program tests for a country ([country packs](../countries/README.md), `CFG-061`). The two real packs and Testland show this for two African markets and an invented one. A comparison with markets on four continents ([markets](../countries/markets.md)) showed demands that are not a value but a function, or that contradict a silent assumption:

- one country has one set of rules, one time zone and one tax;
- money leaves only when the payer starts it;
- a payment that the customer never made is a complaint, and staff decide when to give the money back;
- a currency lives for ever, and every amount can be paid in cash;
- every service and every channel exists everywhere.

## Decision

1. **Place.** A cell has one home country, the country of the licence. It may serve further **places**: other countries under the same licence, and regions with rules of their own, for example states or provinces (ISO 3166-2). A pack may hold values for its regions, may rest on a base that several countries share, for example a monetary union, and a cell may load several packs. Each key says whether the home country decides or the place, and whose place: of the customer, of the outlet or shop, or of the seller. Where both bind, the stricter value holds. An institution with licences in several countries runs one cell for each; a payment between them is a payment to another institution.
2. **Collections.** An account may be charged by a payee (direct debit), and companies, shops and lenders of the institution may charge accounts elsewhere. The function is off until pack and institution switch it on. The normal form is a mandate that the payer has confirmed before the first charge, checked by the guard like every mandate. Where the scheme or the law obliges the institution to execute on a mandate that only the payee holds, a class of its own exists with a ceiling, a message at once, a block by the customer and the right to take the money back.
3. **Rights set by law.** The pack fixes until when an unauthorised payment may be reported, how much of it the customer bears, and after how many days the money must be credited for the time being. The credit then follows by rule at the date and waits for nobody. Reports of an incident are a list of steps with receiver, start and deadline, not one number of hours.
4. **Life of money.** Each currency has a smallest amount payable in cash. A currency can be replaced by another at a rate set by law, with both amounts shown for the time that the law names.
5. **Papers of the tax authority.** A connector type registers invoices and receipts with the authority and brings back number, signature and code for the paper.
6. **Nothing is a precondition.** Agents, USSD, cash, loans, cards, collections and every customer level above the first can be absent. A pack can forbid a service; it then cannot be switched on, and no page mentions it.
7. **Access by law for third parties.** Where a law fixes the form of the interface for third parties, a translator in front of the partner interface speaks this form. The modules do not change.
8. **Cryptography.** One set of methods holds everywhere ([security](../security.md) §3.1). The library has an edition with a certificate under FIPS 140-3; a release can be built with it. Every signed form names its method (`PRF-014`), so that a further method is an addition.
9. **Proof.** A second invented country, [Unionland](../countries/xu.md), takes the opposite of Testland in every point above. The end-to-end suite runs with both.

## What is prepared but not built

| Subject | Prepared by | Built when |
|---|---|---|
| Networks that take the PIN with their own component in the app (for example in India) | The evidence names its method; a further one is an addition | An institution in such a market is found |
| Identity wallets of states (for example in the European Union) | The statement `person` of an identity check names its way; a further one is an addition | As above |
| National methods of cryptography (for example in China) | Point 8 | As above; the secure hardware of common phones offers only the method of today |
| Cheques, crypto-assets, revolving credit cards | Not prepared | Only by a new decision |

## Consequences

- A new market is a pack, its connectors, its languages, and the confirmation of the values by the compliance officer of the institution. It is not a change of program.
- The guard gets a second way out without a confirmation of this one payment. It is off by default, has a ceiling of its own, reaches only the settlement account of one network, and every such payment can be taken back.
- No values of further countries are written now. A pack without an institution that confirms it would age unread.

## Alternatives considered

| Alternative | Reason against |
|---|---|
| One cell for each region | A customer who moves would become a new customer; fifty cells for one bank |
| Rules for regions in code | Breaks P-14 |
| Leaving out collections | Rent, energy and loans are paid this way in Europe and North America; without it the account is not a full account there |
| Packs for many countries now | Values that nobody confirms and that age |
