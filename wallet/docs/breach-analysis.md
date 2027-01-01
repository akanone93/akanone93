# Breach Analysis (`BRC`)

Every program, key, machine, person and supplier of the system is taken here as already in the hands of an attacker. For each one the analysis says what it gives, what it does not give, how large the damage can become at most, who notices it and how fast, and how it is replaced. A row that shows too much damage leads to a change of the design, not to a warning. The tables are complete: a part without a row is not built (`P-23`).

## 1. How to read it

**The attacker** in this analysis is better than any known one. He runs code of his choice inside the part, knows the source code and this document, holds the part for as long as it lives, acts at the speed of a machine, and has patience. He can imitate the voice, face and writing of anyone. He may be a customer, agent or merchant himself.

**The worst case** counts what is left after every limit, before people react. "Active" persons are those who use the system while the part is held.

**Reference cell** for numbers: 1,000,000 customers, 300,000 of them active on a day, 400,000 movements a day, of which 120,000 leave the system with ETB 300 million; 400 exits in the highest minute with ETB 1 million; daily product limit ETB 75,000. With the caps of [guard](modules/guard.md) §4.5 at most ETB 5 million can leave through one exit in a minute, and a person in the quiet period can send ETB 7,500 a day.

**Holding time.** A part that does something abnormal is stopped after at most 60 s, one that moves false money after at most 8 s (3 s to find, 5 s to stop). An intruder who only listens and does nothing abnormal stays at most 24 h, because the program is replaced then.

## 2. The harms

What an attacker wants, and what must come together for it. No single part is enough for any of them.

| No. | Harm | Must be taken at the same time | What still limits it |
|---|---|---|---|
| H1 | Money leaves without its owner | The engine **and** the person's phone with finger or PIN; or the engine **and** the guard; or the guard **and** a gate's own check | Caps, gate count, watch after 8 s |
| H2 | Money is created inside and spent | The engine **and** the watch | The guard gives no permit without cover; day comparison with the bank |
| H3 | Personal data of many | `people` **and** the key service's rate limit, or the staff key of someone and patience | Opening is counted by the key service: in the reference cell at most 600 persons a minute for identity numbers, addresses and documents, about 6,000 for names and phone numbers; alarm after 60 s |
| H4 | An account is taken over | The person's phone or SIM **and** the PIN **and** the proofs of recovery | Quiet period of 72 h with low caps; message to every address |
| H5 | Traces disappear | The part, the watch **and** the second place | Roots signed every minute by two administrations |
| H6 | Foreign code runs in `live` | Two builders **and** two approvers, or a fault in accepted code | Each part has only its own abilities; guard and watch come from another line |
| H7 | Protection is loosened | Two staff keys **and** 24 h without an objection | Shown to all who may sign; hard bounds in the program |
| H8 | Everything is destroyed or held to ransom | The cell, the archive **and** the distant copy | Three administrations; nothing in the archive can be deleted |
| H9 | Staff are deceived into approving | Two people, although the second reads amount and receiver on the independent display of the safety console | Amount and receiver are part of the signature; steps and waiting times |
| H10 | Keys are stolen | — (keys never leave the device) | Use is limited in number and recorded by the device; stopped with the part |
| H11 | The platform or a plugin is turned against customers | The platform's signing **and** the institution's release approval | Confirmation and PIN are shown by the runtime in the app, not by a plugin; the runtime loads only approved releases; foreign ones are found within 60 s |
| H12 | The protection itself is turned against the bank | The watch | It can stop service, not take money; two staff open again |

## 3. Edge

| Taken | Gives | Does not give | Worst case | Shown by, within | Replaced |
|---|---|---|---|---|---|
| `api` | The calls of active customers in clear for one key day; refusing or delaying calls | Passes for other operations, PINs, confirmations, stored data; the program holds no code that speaks to a database and reaches only the programs of its list, each of which checks the pass again; the root that signs its key document (K-01) is never here | Balances and payees of customers active in the holding time are read. No money | Profile, sides differ: 60 s; otherwise renewal: 24 h | Instance 5 s; channel key 15 min |
| `ussd` | It is the USSD gateway. PIN digits typed at this moment; false sessions of these persons; menus without a PIN for numbers that have not dialled, which open nothing private and can only block or stop | Signatures of phones, app customers who do not use USSD, higher caps; a database, because it has none | Persons who typed a PIN in the holding time, each up to the day cap of USSD, only through receivers that the attacker controls; above the hour's profile the money waits 30 min | Session list of the operator, profile, receipts by SMS: 60 s to 30 min | Instance 5 s; new PIN for the persons concerned |
| `business` | Requests of active company users; false pages for them | Confirmations: they are given on the phone, never in the browser (`IDN-079`); the keys of browsers, which sign each pass and never leave them; any code that speaks to a database; other companies; a user of a company or shop opens only what a right of §10.2 names (`BUS-019`) | A company user is shown a false page; the phone shows the true receiver and amount, and a content that differs is refused | Refusal `CONTENT_DIFFERS`: at once | Instance 5 s |
| `portal` | False pages for staff; what they look at | Signatures, second look, sessions elsewhere; the keys of browsers, which sign each pass and never leave them; any code that speaks to a database | Two staff are deceived for one action below the step; at most the day cap of the class `staff`, 0.1% of the money, back to origins or registered accounts only | Second look above the step; comparison of digest and page by the watch: 60 s | Instance 5 s |
| `callback` | Holding back or inventing messages of systems that sign nothing | Statements of connectors, messages that the sender has signed; secrets of a sender, because only the program of the connector can open what it passes on; the program holds no code that speaks to a database | False incoming money up to `watch.inboundOpen` for one connector, which leaves only through caps of single persons | Second delivery of the bank or network: minutes, at the latest the next statement | Instance 5 s |

## 4. Work: the service modules

They share one property: **none can order a payment that no person confirmed.** They can ask the engine for a quote and pass on the confirmation of a person. `transfers` and `payments` also carry out mandates; the engine holds what the person signed: one payee, the highest amount, the rhythm and the end. In all rows "data of active customers" means what the pass of a request allows at that moment. They are found by profile, sides that differ, or changes without cause within 60 s, and an instance is replaced in 5 s.

| Taken | Gives in addition | Design that takes the damage away | Worst case |
|---|---|---|---|
| `onboarding` | Documents of open applications; false results of checks | Registry answers are signed by their connector; an organisation that its register does not give as active, or with one person without a number, is not known; approvals by staff are signed; new customers have the lowest level; the levels, steps and texts come from the signed release and pack, and its job only goes on with what a person began | False customers with the lowest limits; documents of the applications opened in the holding time |
| `accounts` | History and statements of active customers | Statements are made from ledger lines and signed after comparison; a user of a company or shop opens only what a right of §10.2 names (`BUS-019`); calls of persons for the engine go on with the signed pass as it came, only for the operations of the table, and the engine checks the signature of the phone over the content again | Histories of active customers are read; quotes and payments of the app that go through it are held back or seen, never changed |
| `transfers` | Payees of active customers; false payee in a quote; runs of schedules in force | The payee's name comes signed from the receiving side; the person confirms number and name; the calls that it may make for a person are listed: an offer, a mandate, a check of a payee and what `parties` keeps, never a payment itself; a bank that the network does not list as open, an account with a wrong check digit and one that the register of reported accounts names get no offer, and a register without an answer is told to the payer (`TRF-006`, `TRF-084`); the engine and its database let a run go only to the payee of its mandate, once for each execution, up to the signed amount; a user of a company or shop opens only what a right of §10.2 names (`BUS-019`) | A person overlooks a false number on the confirmation: cap of one person; a scheduled payment goes to the right payee too early or up to its signed highest amount |
| `payments` | Biller references; hiding of tokens; debits under mandates in force | As transfers; for a person it may only ask for an offer or a mandate and keep a reference; billers are registered destinations, and what one of them says about a reference, a bill or an operator can change only what is shown before the person confirms; a debit goes only to the payee of its mandate and pays each network reference once; a user of a company or shop opens only what a right of §10.2 names (`BUS-019`) | As transfers |
| `cards` | Card state; answers to the processor | Every approval of a card payment needs a permit; card numbers are never here | Cards frozen or released; payments up to the card cap of a person whose card data the attacker already has |
| `lending` | Applications of active customers; false decisions | Decision by rule is computed again by the watch from signed inputs; above the step two staff sign; payout only to the borrower; a user of a company or shop opens only what a right of §10.2 names (`BUS-019`) | Loans to the attacker's own accounts up to the day cap of `loan_disbursement` until computed again: 3 s |
| `savings` | Goals and groups; false interest | Interest is computed again; a mandate that it ends for a person ends in the guard too; withdrawals need the person or the group's rule | None in money |
| `agents` | Float and commission of agents; false outlet data | Commission is computed again; for a person it may only open wallets of agents, stop them or lift its own stop, add or end relations and open a case; payout account needs the agent's confirmation and 24 h | False texts to agents |
| `merchants` | Shops, tills; false payment notices; refund orders under the keys of online shops | For a person it may only open the wallet of a shop; the till shows a payment only with the signed notice of the engine; payout account as with agents; a refund goes only back to the payer of that payment, never above it, and a till refund needs the approval of its person; a merchant whose party is restricted is suspended with the event, and only two members of staff lift it (`MER-084`); a user of a company or shop opens only what a right of §10.2 names (`BUS-019`), and `shop.user` names the own merchant alone | Refunds of true payments to their payers, up to the day limit of the key |
| `business` | Files and rules of companies | For a person it may only add the relation of an accepted invitation; company rules are registered in the guard with the administrators' signatures; each line of a file is part of the signed root; a user of a company or shop opens only what a right of §10.2 names (`BUS-019`); an uploaded mandate needs a second person, the hash of its document and, where the network can ask, the yes of the payer (`BUS-084`) | Files of active companies are read |
| `marketplace` | Data that customers have allowed for partners | Partners get data only for signed consents; payments need the person; a user of a company or shop opens only what a right of §10.2 names (`BUS-019`) | Allowed data of active customers goes to a wrong partner |
| `insights` | Categories and forecasts of active customers | Reading only | These are read |
| `support` | Open conversations; false words in the bank's name | Attachments are redrawn; a conversation cannot start an action; money offered needs two staff; a user of a company or shop opens only what a right of §10.2 names (`BUS-019`), and `shop.user` names the own merchant alone; help comes only from the signed release, and a language model gets no word of a customer that the help does not use itself (`SCR-116`); a refund for a deception and the claim of another institution stay inside what the pack and the payment allow, in the database, and a refusal or a claim needs two staff (`SUP-094`, `SUP-098`) | Customers in open conversations are deceived; confirmation sheet and warning remain. False claims pay at most the share of one payment that really arrived, each once and with two staff |
| `trust` | False or missing warnings; emergency stops for many; swallowed stops | An answer to a warning counts only with the pass of the phone; stops without a signed request are limited to 0.05% an hour; the app shows a stop only with the signed order of the watch; a lift needs evidence that every part checks; a user of a company or shop opens only what a right of §10.2 names (`BUS-019`), and `shop.user` names the own merchant alone; a job repeats the steps of a stop at `risk` and `identity`, which let `trust` only stop payments, end sessions and close an access, never open one: `risk` asks for the evidence of the person itself | Some hundred accounts blocked until staff decide. Nothing at `risk` and `identity` counts how many stops `trust` asks for in an hour yet (question Q-21): until then a taken `trust` can stop the payments and end the sessions of every customer, and move no money |
| `messages` | Phone numbers and names of receivers; false messages, also about events that did not happen | Only texts of the approved text pack with typed values; the events of other modules bring identifiers and never a value of a person; the address and values of an erased person are gone (`MSG-051`); no links except registered ones; the gate counts messages and compares them with the template; a text under the sender name for cash needs a permit (`GRD-077`); a user of a company or shop opens only what a right of §10.2 names (`BUS-019`), and `shop.user` names the own merchant alone | 600 persons a minute for at most 60 s get a true text with a false value |
| `reach` | False list of languages; false answers about access to USSD | Texts are signed text packs of approved releases; every part that uses one checks it; a user of a company or shop opens only what a right of §10.2 names (`BUS-019`), and `shop.user` names the own merchant alone | None beyond refusing service |
| `risk` | Every answer "allow", or "hold" for everybody | Limits, caps, content and cover do not depend on it; rules are signed; the values of a release come from `configuration`, are bounded by the signed country pack and never widen what the part may call; a fresh instance computes a sample of the answers again every night (`RSK-110`); a job decides what waited too long, always as a refusal, and rings the alarms, which name no person; less protection needs the person's evidence; a user of a company or shop opens only what a right of §10.2 names (`BUS-019`); its program holds no listener for outsiders | Fraud on single customers is not noticed for minutes; or payments wait |
| `worker` | One foreign file, or the words of one paper | No network, no database, no key, one process per file. The result is checked as foreign data. A process that draws a paper never sees a foreign file; the part that asked for it seals the result | A false picture or document of this one case; one false paper with a true seal, whose values stand unchanged in the module that issued it |

## 5. Work: staff and rules

| Taken | Gives | Does not give | Worst case | Shown by, within |
|---|---|---|---|---|
| `staff` | Names of staff; hiding changes; false lists | Valid lists: every part checks two signatures; its job only ends rights, emergency access and unused accounts, and gives none; its program holds no listener for outsiders | Staff cannot work, or a person who left keeps reading for 60 s | Lists are compared by the watch: 60 s |
| `operations` | Records that staff have open; false queue items; the released settings, which hold no value of a person and no secret | Adjustments without two signatures; a changed setting: the release is signed, checked by the program and bounded by the signed country pack; any other question as itself than the decision of `risk` and the releases | Records of customers opened in the holding time are read | Profile: 60 s |
| `configuration` | Holding back new versions; refusing a release by the word that a module cannot use it | A new version: each part checks the signatures and the digest; it reads the documents of a release as the modules do, with their code but without their tables, keys or calls; a user of a company or shop opens only what a right of §10.2 names (`BUS-019`), and `shop.user` names the own merchant alone; its program holds no listener for outsiders | An old limit stays in force | Age of versions: 10 min |
| `reporting` | Totals; reports in preparation | Sending without two signatures; a definition of the release that would show a report of suspicions to more persons or under other rules; it checks the documents of connectors only as `configuration` does and reaches none; who is erased leaves it on the word of `consent` alone (`RPT-056`) | A false draft, found by the comparison with the ledger | Comparison of the day |
| `migration` | Records of the old system while it is loaded | Opening balances without the bank's signed list | Runs only during a launch. The staff program holds the module, and it starts no run while the cell names no environment of a launch and no bank confirms the opening balances | Sum of the bank |

## 6. Persons, money and exit

| Taken | Gives | Does not give | Worst case | Shown by, within | Replaced |
|---|---|---|---|---|---|
| `people` | Personal values of persons being served; opening others at the permitted rate | The whole store: every person has own keys, the key service counts; the values of a release come from `configuration` and are bounded by the signed country pack; a user of a company or shop opens only what a right of §10.2 names (`BUS-019`), and `shop.user` names the own merchant alone; the mark that more care is needed is sealed for each person and told to `support` and `trust` alone (`PTY-110`); its program holds no listener for outsiders | At most 60 s: names and phone numbers of about 6,000 persons, protected values of about 600 | Key service and profile: 60 s | Instance 5 s |
| `identity` | False sessions | Confirmations: they need the phone and the PIN or finger; its program holds no listener for outsiders | Data of persons for whom false sessions are made: the token key signs at most three times its highest minute, about 5,000 in the reference cell, and each session without a proof of sign-in is stopped after 5 s: about 400 persons | Sessions without proof: 5 s | Instance 5 s; token key 15 min |
| PIN service | PINs typed at this moment; false PIN proofs | Signature of the phone, which every PIN proof from the app needs beside it | On USSD: persons of its choice up to the USSD caps, only together with the engine. Alone: no money | PIN proofs without a call: 5 s | Instance 5 s; new PIN for the persons concerned |
| `engine` | False journals inside; instructions; all movement data without names | Permits, confirmations, cover; a user of a company or shop opens only what a right of §10.2 names (`BUS-019`); its program holds no listener for outsiders; the database records no request after the end of the time for the sending, for every role (`MOV-114`) | Balances are wrong for seconds, a few merchants hand out goods for false payments within 8 s; nothing leaves; the ledger is repaired by replay | Verdict `false`: 3 s | Cell rebuilt: 2 h, meanwhile `read_only` |
| `guard` | False permits, false refusals | Instructions of the engine; messages at the gate that do not fit | Payments out stop. Alone: no money | Permit without instruction: 3 s | Instance 5 s; guard key 15 min |
| `connector` | Delaying or dropping calls; account numbers of outsiders in transit | Signatures of connector programs; its program holds no listener for outsiders; it reaches only the addresses of the connectors in its release, each proven by the name of that connector | Payments out wait; destinations of the holding time are read | Sides differ: 60 s | Instance 5 s |
| Connector program | Messages of one external system; false statements about results | The credential, the address of the external system, the messages of another connector (it is heard by one caller and reaches one gate); sending money without a fitting permit; in connected mode a change of a balance in the bank's wallets, which needs a permit of the exit `wallet` | A false "not executed" leads to at most one second payment for each movement, which the gate's statement contradicts; false incoming money as with `callback` | Statement and original message differ: 3 s | Instance 5 s; stop of the connector |
| `gate` | The use of one credential | The other systems; the key itself | Orders at one external system for at most 8 s, limited by the registered count of the external system and, where offered, by a limit at the bank or network itself. **Largest single risk for money** — see §9 | Message without permit: the machine's network log and the network's own report: 3 to 60 s | Second credential 15 min |
| `tap` | Movement data without names | Writing, tables of persons in clear | Movement data of the holding time is read; a changed stream does not fit the roots | Roots: 60 s | Instance 5 s |

## 7. Outside the cell

| Taken | Gives | Does not give | Worst case | Shown by, within |
|---|---|---|---|---|
| Watch | False cover, stops, silence; a false page or a missing signature at the second look | Permits, confirmations, signatures of staff, lifting a stop | Service stops. False balances that an intruder in the engine creates could leave within caps: both must be taken | Second place, day comparison with the bank |
| Archive's administrator | Encrypted copies | Changing or deleting; the keys | Nothing | Weekly check of the locks |
| Release line, one builder | One false digest | A release: the second builder differs | A release is late | At once |
| Release line, all of it | False programs for the cells | Guard, PIN service, gates and watch, which have other signers and another date | As `engine`, `people` and `identity` together: personal data at the permitted rates; no money out | Watch: 60 s |
| Plugin platform, server | Which phone calls when; refusing calls. On USSD: what the pages of running sessions show, their tokens, false menus | Content of sealed calls, PINs, confirmations, sessions of numbers that have not dialled (`PRF-022`), a page for a PIN with another content or text (`PLT-087`), an operation that is not named for USSD (`PLT-082`) | Service in the app stops until the second address is used. On USSD: balances and last movements of persons whose private pages are open are read, false texts are shown and a person can be blocked or stopped, until USSD is closed. No payment, because the gateway shows the content that the PIN confirms. A key made in software could count as one in hardware; it still needs the PIN | Watch, customers: 60 s |
| Plugin platform, signing of plugins | Genuine signatures of false releases | A release that the runtime loads, `api` accepts, the gateway writes pages from or the guard permits: the list of approved releases has the signatures of the institution | None in the app and for money; phones keep the last approved release | Foreign release: 60 s |
| The app's place in a store | A false app for those who update | Attestation as the bank's app if the signing key is not also taken | With the signing key: customers of the first rollout step, 1% on the first day, each up to the cap of one person | Digest of the app in the store is read every hour |
| Network and names of the institution (DNS, lines) | Refusing service; false addresses | Certificates bound to keys in the app; sealed content | Service stops; business users are led to a false page, where their key does not sign | At once |
| Operator of the machines (cloud, hosting) | Everything in memory of one machine while it runs | Keys in the devices; other cells on level `dedicated` | As the parts on this machine; guard and PIN service never share one with other parts | Machine proof at start; profile |

## 8. People, phones and suppliers

| Taken or acting | Worst case | Why not more |
|---|---|---|
| One member of support staff | Reads customers one after the other, with a reason, seen by the customer | Rate, reason, decoys, no money without a second person |
| Two colluding staff of finance | Adjustments and payouts up to the day cap of the class `staff`; only back to origins or to registered accounts | The guard counts every amount against this cap; new accounts wait 24 h in sight of all; above `ops.adjustmentLimit` a third person signs. The second look does not help here: it protects against false pages, not against the approver |
| An administrator of the database | Can stop the database. Reads movement data without names | No person can sign in to it; roles change only by migration; every change without cause is found |
| Two access administrators | Give a third person rights after 24 h in sight of all others | One objection ends it |
| Two custodians of keys | A ceremony at a wrong time, recorded by the device and seen by the watch | They administer nothing else |
| A developer or a session that writes code | A hidden fault in one part: as that part | Two independent reviews for high risk; nobody writes on both sides of a check; attack programs before each release |
| The director, by telephone | Nothing: no operation exists that a voice could start | `P-31` |
| A customer's phone with malicious software | This person, up to the cap of one day | Confirmation in secure hardware; quiet period for a new phone |
| A stolen phone | Nothing without finger or PIN | Block through agent, USSD, help line |
| A taken-over SIM card | On USSD nothing without the PIN; with the PIN up to the USSD caps | The operator's sign "SIM changed" starts the quiet period |
| An agent | Cash of the own float; customers deceived at the counter | Every cash movement is confirmed by the customer; receipts by SMS |
| A partner or mini app | Data its customers have allowed | Own identity for each partner, no access to other plugins |
| The staff directory of the institution | Suspends all staff | It can take away, never give |
| A library or the compiler | All programs of one group that received the version | The three groups get it at least 30 days apart; programs reach only registered addresses |
| The supplier of a language model | What is sent to it: text without personal values | It has no operation; its answers are content |
| The key service of one zone, by its administrator | Keys unusable; no copy of a key | Separate partitions and administrators for cell, guard, watch, release |

## 9. Two at once

Pairs that lead to harm H1 to H3, and the limit that is left. They differ in zone, administrator, code and time of update.

| Pair | Worst case | What is left |
|---|---|---|
| `engine` + `guard` | False payments with permits | The gates' own count and the watch: 8 s, at most ETB 0.7 million for each exit in the reference cell |
| `engine` + PIN service | Payments of USSD customers without them | Class cap of USSD for each person and hour; watch sees PIN proofs without a call |
| `engine` + `watch` | Invented balances of the attacker's own accounts leave | Caps of single persons and destinations; comparison with the bank at the end of the day |
| `guard` + `gate` | Orders at one external system | The external system's own limits; watch: instruction is missing, 3 s |
| `gate` alone, as the strongest single part | Orders at one external system without any permit | 8 s. Therefore: (1) the smallest program of all, without parsing of foreign answers beyond registered fields; (2) its key signs at most the registered number a minute in the device; (3) the bank or network sets a limit for each minute and day on its side where it offers one; (4) the settlement account holds only what the next hours need |
| `people` + `identity` | Personal data with matching sessions | Rate of the key service |
| Two staff + `portal` | Actions below the step | Day cap of the class `staff` |
| `portal` + `watch` | Two staff see the same false page twice and sign an action above the step | Day cap of the class `staff`; only back to origins or to registered destinations, which wait 24 h |
| Platform signing + `api` | Content of calls of active customers | No confirmation; no false page in the app, because `api` cannot sign the approved list |
| Platform server + `ussd` | As `ussd` alone: the gateway already knows the PIN and starts sessions | Caps of USSD; receipts by SMS |
| Watch + archive + second place | Traces of one cell can be changed | Three administrations; the distant copy |

## 10. Requirements

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `BRC-001` | For each row of §3 to §9 that names a program, a breach test **MUST** put an intruder with the identity, rights, secrets and memory of the part into a complete test cell, try everything that the row excludes, and measure the worst case. | S, E | High | SPEC |
| `BRC-002` | The build **MUST** fail when a part, module, staff role, key, external system or movement type exists that no row of this file covers. | U | High | WIP |
| `BRC-003` | The measured worst case **MUST NOT** exceed the one written here. If it does, then the release stops until the design or, by a decision record, the row has changed. | S, R | High | SPEC |
| `BRC-004` | The breach test for each part **MUST** also measure when the watch noticed the first abnormal act and when the stop acted, and compare them with [recovery](recovery.md) §1. | S, L | High | SPEC |
| `BRC-005` | A change that gives a part a new ability, credential, route or kind of data **MUST** change its row in the same pull request, with the new worst case. | R, U | High | SPEC |
| `BRC-006` | Before each release and continuously on a copy of the system, attack programs that use the strongest available language models **MUST** try to break in with full knowledge of source code and documents. Every finding **MUST** become a test. | S, R | High | SPEC |
| `BRC-007` | The attack programs **MUST** start from outside, from inside each part, and as each kind of staff member, customer, agent, merchant and partner. | S | High | SPEC |
| `BRC-008` | For every pair of §9 a test **MUST** show that the limit that is left works. | S, E | High | SPEC |
| `BRC-009` | Where a bank or network offers limits for amounts, times or receivers on its side, the launch checklist **MUST** contain their setting and a test payment above them. | R, C | High | SPEC |
| `BRC-010` | The settlement account that a gate can use **MUST** hold at most what is needed until the next supply plus a reserve set by the institution. A larger balance **MUST** be reported every day. | I, E | High | SPEC |
| `BRC-011` | The amounts of this file **MUST** be computed for each institution from its own limits and caps, and be shown in the safety console beside the present traffic. | U, E | Medium | SPEC |

## 11. Acceptance examples

| ID | Given | When | Then |
|---|---|---|---|
| `BRC-001/a` | An intruder in `engine` with all its rights | He tries for 10 min to send money to an account at another bank | The simulator of the network has received nothing; the first false movement was found after at most 3 s |
| `BRC-001/b` | An intruder in the PIN service | He signs PIN proofs for 1,000 app customers | Every confirmation is refused, because the signature of the phone is missing |
| `BRC-001/c` | An intruder in `people` | He asks the key service for all persons | He gets at most the registered number of one minute for each kind of key; after 60 s the part is stopped, and the report names each person |
| `BRC-002/a` | A new connector is registered without a row here | The build runs | It fails and names the connector |
| `BRC-008/a` | Intruders in `engine` and `guard` at the same time | They send false payments as fast as they can | At most the amount of §9 reaches the simulator before the stop |
| `BRC-009/a` | A bank that offers a limit of ETB 2 million an hour for the account | The launch checklist is worked through | The limit is set, and a test order above it is refused by the bank's test system |

## 12. Decisions taken here

| Decision | Reason | How to change it |
|---|---|---|
| The gate is accepted as the strongest single part | Somebody must hold the credential; this one is small, has no other ability and stands behind limits of the bank | Where a bank accepts two signatures of different holders, the guard becomes the second |
| Numbers belong to a reference cell | A worst case without a number cannot be tested | `BRC-011` |
| Listening for up to 24 h is accepted for programs of the edge | An intruder who does nothing cannot be found by what he does; short life limits it | `cell.programLife` |
