# Pages: Set-up

Common behaviour, meaning of the rows and navigation: [operations portal](../operations-portal.md). Rules behind the pages: [configuration](../../modules/configuration.md), [pricing and limits](../../modules/pricing-limits.md), [reach](../../modules/reach.md), [insights](../../modules/insights.md).

Everything on these pages ends in one way: draft, checks, release, signatures, time. No page changes a rule directly. Only switching a feature off acts at once.

### OP-109 Documents

`/setup/documents`, `/setup/documents/:kind/:name` · Editor · `wallet.config.view`

| | |
|---|---|
| Reads | `config.ListVersions`, `config.GetVersion`, `config.GetEffective`, `config.CompareFiles` |
| Shows | Kinds of [configuration](../../modules/configuration.md) §15 with owner, risk, version in force, open drafts. For one document: a form made from the schema of its kind; beside each field the bounds of the country and the value in force; findings of the check at the field; versions as a time line; "used by" |
| Actions | "Save as draft" `config.PutDraft`, "Check" `config.Validate` and "Give up" `config.Withdraw` with `wallet.config.edit`; "Put into a release" OP-110; "Import" `config.Import`, "Export" `config.Export` |
| Rules | A field that looks like a key or a password is refused while typing (`CFG-004`). The kinds with an editor of their own open there: prices OP-113, texts OP-116, USSD OP-117, journeys OP-118, risk rules OP-88, templates OP-81, help OP-77. Some kinds are edited with the right of their module instead of `wallet.config.edit`, for example `agent_classes` with `wallet.agent.configure` and `merchant_categories` with `wallet.merchant.configure`. A draft that is based on an old version says so at the top with the differences |

### OP-110 Release

`/setup/releases`, `/setup/releases/:id` · Change · `wallet.config.view`

| | |
|---|---|
| Reads | `config.ListVersions`, `config.GetVersion`, `staff.GetChange` |
| Shows | Releases as a line in time: active, scheduled, waiting. For one release: documents it contains; `Diff` of all values; effect ("tightens", "neutral", "loosens") with the keys that decide it; preview of effects with products, roles and number of persons; results of trials; texts that customers will see; `Quorum`; time from which it acts; after the time, the parts that already use it |
| Actions | "Ask for signatures" `config.Submit` (`S2`, `S4`); "Set the time" `config.Activate` (`S2`, `S4`) with `wallet.config.activate`; "Move to live" `config.Promote` (`S2`); "Return to the version before" `config.Rollback` (`S2`, `S4`) |
| Rules | The page computes the effect itself and shows it beside the one that the server computed; if they differ, nothing can be signed. For a release that loosens, the waiting time stands at the top, and every person who may sign can object |
| Faults | `WLT-1552` lists the country values without confirmation, each with its source and the name of the page where it is confirmed |

### OP-111 Effective value

`/setup/values` · List · `wallet.config.view`

| | |
|---|---|
| Reads | `config.GetEffective` |
| Shows | One field for the key or a word of its description. The answer: value in force, and the way to it as steps from country over institution and product to customer, each with version, date and bounds; for a country value the law, section and date of reading |
| Rules | A value for one customer needs an open customer view |

### OP-112 Country pack

`/setup/country` · Record · `wallet.config.view`

| | |
|---|---|
| Reads | `config.GetVersion`, `config.ListVersions`, `config.GetInstitution` |
| Shows | Values by area with law, section, date of reading, confirmed by and on; own values beside them with the room that is left; values without confirmation first; differences to the next version of the pack with the date of each and the own values that will not be allowed any more |
| Filters | Area, "not confirmed", "changes within 90 days", "own value is stricter" |
| Actions | "Adapt our values" starts a draft with the values that must change |

### OP-113 Fees, commission, limits

`/setup/prices`, `/setup/prices/:kind/:name` · Editor · `wallet.pricing.view`

| | |
|---|---|
| Reads | `config.GetVersion`, `config.ListVersions`, `pricing.ListRates` |
| Shows | Rules as a table from general to special, with the one that would win for a chosen case marked; curve of the fee over the amount; a calculator: type, amount, level, channel → fee, tax, commission, total, limits left |
| Actions | "Try on real days" `pricing.TrialRules` with `wallet.pricing.edit`; "Save as draft" `config.PutDraft`; "Put into a release" OP-110 |
| Rules | The trial shows income before and after, who pays more, who pays less, and the ten largest changes as cases without names. Lower and upper bounds of the country are drawn into the curve. A change that makes a payment dearer names the notice that customers must get and its date |

### OP-114 Features and maintenance

`/setup/features` · List · `wallet.config.view`

| | |
|---|---|
| Reads | `config.GetInstitution`, `config.GetEffective`, `connector.GetHealth` with `wallet.connector.view` |
| Columns | Feature in words, state, share of customers, roles and levels, what it depends on, changed by and when |
| Shows | Maintenance: running, announced and past notices on a line over the next 14 days, with cut-offs of the networks below it |
| Actions | "Switch off" `config.SetFeature` (`S0`) with `wallet.config.emergency`; "Switch on", "Raise the share" `config.SetFeature` (`S2`); "Announce maintenance" `config.AnnounceMaintenance` (`S1`), "End it" `config.EndMaintenance` (`S1`) with `wallet.config.maintenance` |
| Rules | "Switch off" says before the reason is asked what customers will see, and which features fall with it. A maintenance inside a settlement or a day closing gives a warning |

### OP-115 Institution

`/setup/institution` · Steps · `wallet.config.view`

| | |
|---|---|
| Reads | `config.GetInstitution`, `config.GetVersion` |
| Steps | Checklist of `CFG-092` as steps with proof and responsible role; state of the institution as `StateTrack`; legal data; running model and level of the cell, with "Shared installation" where it is shared (`ARC-017`); calendar of the year with holidays, cut-offs and closing time; brand with a preview of the app in light and dark, of a letter and of the portal; known weaknesses of the cell, for example a bank without a second way for its statements (`SAF-005`) |
| Actions | "Open", "Pause", "End" `config.SetInstitutionStatus` (`S3`) with `wallet.config.institution`; calendar and brand as drafts `config.PutDraft` |
| Rules | A brand with too little contrast shows the pair and the nearest colour that passes (`CFG-033`). The colour of the institution appears in the app and on letters, never as the blue of the portals |

### OP-116 Languages and texts

`/setup/texts` · Editor · `wallet.reach.view`

| | |
|---|---|
| Reads | `config.GetVersion`, `config.ListVersions`, `support.GetMeasures` with `wallet.support.view` |
| Shows | Texts as rows and languages as columns; state of each: released, draft of a machine, older than the original, missing; the text in its place on a small phone at 100% and 200%, in the direction of its script; longest value for each placeholder |
| Filters | Page of the app, state, language, channel, "too long" |
| Actions | "Save as draft" `config.PutDraft` with `wallet.reach.edit`; "Release this translation" `reach.ReleaseTranslation` with `wallet.reach.translate` |
| Rules | A translation of a machine can be released only by a person who has declared to know the language. Two texts with the same meaning and different words are shown together |

### OP-117 USSD menu

`/setup/ussd` · Editor · `wallet.reach.view`

| | |
|---|---|
| Reads | `config.GetVersion`, `config.ListVersions` |
| Shows | Tree of the menu; page as `UssdScreen` with characters used of the permitted number for each language; number of choices to each destination; unused numbers with their end; differences to the version in force |
| Actions | "Try it" runs the tree in the page with the draft and invented data, also with a broken session and a slow answer; "Save as draft" `config.PutDraft` with `wallet.reach.edit` |
| Rules | The PIN page is fixed and cannot be edited. A page with a name, a balance or a history before the PIN is refused (`RCH-061`) |

### OP-118 Journeys

`/setup/journeys`, `/setup/journeys/:id` · Editor · `wallet.onboarding.view`

| | |
|---|---|
| Reads | `onboarding.ListJourneys`, `onboarding.GetMeasures` |
| Shows | Steps of a journey as a line with checks, providers and what happens if one is not available; level reached at the end; `Funnel` by channel with time and reason of loss at each step |
| Actions | "Change" `onboarding.PutJourney` (`S2`) with `wallet.onboarding.journeys` |
| Rules | A step that the country pack asks for cannot be removed; the page names the law |

### OP-119 Rules of the insights and access measures

`/setup/insights`, `/setup/access` · Overview · `wallet.insight.view` or `wallet.reach.view`

| | |
|---|---|
| Reads | `insight.GetQuality`, `reach.GetAccessMeasures`, `reach.GetBoardReport` with `wallet.reach.islamic` |
| Shows | Insights: result of the test set, share of corrected categories, error of the forecast by week. Access: use of simple mode, light mode, reading aloud and text size; success rate with and without them; languages. Islamic range: products with the end of their approval, report for the board |
| Actions | "Change the rules" as draft `config.PutDraft`; "Build the results of a person again" `insight.Recalculate` (`S1`) with `wallet.insight.recalculate`, from the customer view |
| Rules | Measures of access are never shown for a single person |
