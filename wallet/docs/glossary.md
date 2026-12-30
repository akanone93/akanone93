# Glossary

Words are used in this meaning in every document, interface, text and name in the code.

| Word | Meaning |
|---|---|
| Agent | Person or business that takes in and pays out cash for customers under contract with the institution |
| Alias | Name for an account that people can remember, such as a phone number |
| Approval (customer) | Proof that a person agreed to an exact content: amount, payee, charges, or a change. Made by a confirmation on the phone or with the PIN |
| Approval (staff) | Signature of a second staff person, given with a security key, on a change prepared by the first |
| Approval key | Key in the secure hardware of a phone that signs only after a check of finger or face. Belongs to the runtime of the platform |
| Approved list | Signed list of the plugin releases that the institution has approved, each with its text pack |
| Archive | Store of the safety zone in which proofs, records, roots and backups can only be added |
| Assertion | Short-lived signed statement of the platform's gateway about device and app. A hint for the wallet system, never proof of a person |
| Assurance level | Trust in a device, `AL0` (none) to `AL3` (hardware-backed and verified) |
| Available balance | Booked balance minus holds, plus a permitted overdraft |
| Booked balance | Sum of all ledger lines of an account |
| Breach test | Test in which an intruder with all abilities of one part tries to do harm |
| Business date | Day of the institution to which a journal belongs |
| Business portal | Web workspace for companies and merchants |
| Cap | Largest amount that the guard lets out in a time, whatever everyone else says. Not a product limit |
| Case | Collected work on one suspicion, complaint or dispute |
| Cash-in, cash-out | Paying cash to an agent for wallet money, and the reverse |
| Cause | Entry that says which operation, on whose word, changed a row of data |
| Cell | Everything that serves one institution in one environment: own programs, databases, keys and network |
| Challenge | Request for stronger proof before an action continues |
| Commission | Share of income paid to agents and partners |
| Confirmation | Act of a person who reads a content and agrees with finger, face or PIN. The platform's runtime shows and signs it without knowing what it means |
| Connected mode | Balances are held by the bank's own wallet system |
| Connector | Program that translates between the wallet system and one external system |
| Consent | Agreement of a person to a named use of personal data, which can be withdrawn |
| Content | What a confirmation is about, in codes and values without words of a language: an act, its rows, a reference and an end |
| Cooling-off | Period with reduced limits after a new device or a recovery |
| Core | The bank's core banking system |
| Country pack | Signed set of rules and values for one country |
| Cover | Amount of an account that is proven by the watch's own count, and may therefore leave |
| Customer | Person who holds a relationship with the institution |
| Damage report | Answer to the question what a taken part has done, read, changed and signed |
| Decoy | Customer, file, key or address that nobody uses. Whoever touches it is an intruder |
| Dormant | Without activity by the owner for a set time |
| Edge | The parts that can be reached from outside. They own nothing |
| Evidence | Confirmed content together with the signature or PIN proof that belongs to it |
| Exit | Way on which money leaves the system: bank, network, abroad, biller, partner, card, cash, settlement |
| Fake | Stand-in for a module that answers from a script; used by the tests of other modules and never delivered |
| Float | Wallet money an agent keeps in order to serve customers |
| Four-eyes | Two different people are needed: one prepares, one approves |
| Gate | Small program that holds the credential of one external system and lets a payment out only with a fitting permit. In "merge gate", "gate of a wave" and "gate Release" the word means the conditions before the next stage ([testing](testing.md) §14.1) |
| Guard | Separate program without whose permit no money leaves |
| Hold | Amount reserved for a movement that is not finished |
| Installation | One running system with one or many cells |
| Institution | Bank or licensed payment provider that offers the product |
| Instruction | Statement of the engine that says which payment shall leave |
| Journal | Balanced set of ledger lines that is posted as a whole |
| Ledger | Record of all accounts and journals |
| Level | Degree to which a customer is identified; decides limits and services |
| Line | One debit or credit in a journal |
| Mandate | Consent once given for repeated payments, with largest amount, rhythm and end |
| Merchant | Person or business that accepts payments for goods or services |
| Mini app | Service of a partner that runs inside the super-app under the institution's control |
| Movement | One instruction to move money, with one life cycle |
| Movement reference | Eleven characters that people use to name a movement |
| Native mode | Balances are held in the wallet system's own ledger |
| Operations portal | Web workspace for staff who serve customers, control money and configure the institution |
| Outlet | Place where an agent works |
| Package | In the [build plan](build-plan.md): one subject with one result that can be shown. In names: the first word of an operation, as in [module-map](module-map.md) |
| Part | Program with one identity, one set of rights and one set of secrets. What an attacker owns after a break-in |
| Party | Person or organisation known to the system |
| Pass | Session token and signature of the phone over one request; valid for 60 s and one operation |
| Payee | Saved receiver of a customer |
| Permit | Statement of the guard that exactly one instruction may be carried out |
| Phone key | Key in the secure hardware of a phone that signs every request without a prompt. Belongs to the runtime of the platform, which calls it request key |
| PIN service | The only program that can open and check a PIN |
| Platform | The plugin platform in the same repository. It builds, delivers, runs and protects plugins and does not know what they do |
| Plugin | Screens, flows and logic of one service, delivered as signed data |
| Point of trust | Last minute up to which all roots, chains and verdicts of a cell fit |
| Pot | Part of a customer's money set aside under a name |
| Proof | Independent recalculation of the ledger |
| Quote | Binding offer for one movement with all charges, valid for a short time |
| Reconciliation | Comparison of movements, ledger and statements of external systems |
| Record | What a part tells the watch about its own work, while it does it |
| Refund | Payment back by the receiver |
| Release line | The two builders and the signatures without which no program starts |
| Replay | Rebuilding of the state after a break-in from proofs instead of from the database |
| Return | Payment back by a network because it could not be delivered |
| Reversal | Undoing of a movement by the institution |
| Root | Last hash of all chains of a cell in one minute, signed by the watch |
| Runtime | The platform's package in the app: shows the plugins, holds keys and session, takes the PIN, shows and signs confirmations |
| Safeguarded account | Bank account that holds the money of all customers, separate from the institution's own money |
| Safety console | Web workspace of the watch, apart from every other portal |
| Screening | Comparison of names with sanction and other lists |
| Seal | Signed, linked block over journals that makes later changes visible. Not to be confused with a sealed call |
| Sealed call | Request and answer that only the app and the cell can open |
| Second look | Approving signature given in the safety console, which takes the content from the change stream and shows it with its own code. It is given by the person who may approve the action, not by the safety staff |
| Service level | What a cell still offers: `normal`, `tightened`, `safe`, `read_only`, `closed` |
| Settlement | Payment of what is owed between the institution and agents, merchants, billers and networks |
| Side | Group of authors in the [build plan](build-plan.md) §4.1. Programs that check each other come from different sides ([testing](testing.md) §13.1) |
| Staff | Employee of the institution with access to the portal |
| Step | In the [build plan](build-plan.md): the work of one session and one pull request |
| Step-up | Fresh proof of identity for a sensitive action |
| Stop order | Signed order of the watch that takes an ability away. Software may give it; only two people can lift it |
| Studio | Web workspace of the platform in which plugins are designed and released |
| Super-agent | Agent who recruits and supplies other agents |
| Super-app | The institution's app with all services |
| Tap | The watch's eye in a cell: reads the change stream and can do nothing else |
| Template | Text of a message for one channel and language, from a text pack |
| Text pack | Translations of one plugin release, exported and signed by the platform, for messages, documents and USSD |
| Trusted person | Person chosen by a customer to confirm large or unusual payments |
| Unknown outcome | An external system may or may not have acted; nothing is assumed |
| USSD gateway | Small program of the platform on the operator's line that writes the pages for a PIN and seals the PIN. The institution runs it as the part `ussd` |
| Vault | Database with personal data |
| Verdict | Result of the watch's own check of a movement: `waiting`, `proven`, `unproven`, `false` |
| Wallet | Store of money of one owner in one currency |
| Watch | Separate installation that counts the money again, keeps the evidence and stops what is wrong |
| Wave | Group of packages of the [build plan](build-plan.md) that ends with something to show and a decision |
| Witness | Second place under another administration that signs every root |

Words that are not used: "e-money account" (say wallet), "transaction" for a money movement (say movement; "database transaction" is allowed), "user" for a customer (say customer), "admin" (name the role), "tenant" (say institution or cell), "role" for a program (say part), "gateway" for a part of the wallet system (the gateway belongs to the platform), "blacklist" (say block list).
