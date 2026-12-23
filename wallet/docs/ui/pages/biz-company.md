# Pages: Team, Rules, Company

Common behaviour, meaning of the rows and navigation: [business portal](../business-portal.md). Rules behind the pages: [business](../../modules/business.md), [onboarding](../../modules/onboarding.md), [guard](../../modules/guard.md).

### BP-74 Team

`/team` · List · `company.manage`

| | |
|---|---|
| Reads | `business.ListUsers`, `business.GetAccount`; `party.GetMasked` with `company.user` |
| Shows | Mode of the company in one sentence: "Payments need a second person" or "One person decides alone"; users; invitations that are open; changes that wait |
| Filters | State, right, group, outside accountant |
| Columns | Person, rights in words, group, own ceiling, last sign-in, state |
| Actions | "Invite" BP-76; "Yearly review" BP-77 when it is due; a row opens BP-75 |
| Rules | A user without a sign-in for 90 days is marked. The number of persons who can approve stands beside each group, and is red when a rule cannot be met (`BUS-017`) |

### BP-75 User

`/team/:id` · Dossier · `company.manage`

| | |
|---|---|
| Reads | `business.ListUsers`, `business.ListSignIns`, `business.GetAudit` |
| Sections | Rights: a table of services and actions, with accounts and ceiling · What this person can do alone, and what with one other person, in sentences · Substitute with days · Sign-ins: time, city, kind of device · Actions of the last 90 days |
| Actions | "Suspend now" `business.SuspendUser` (`phone`); "Change the rights" `business.ChangeUser` (`phone+`); "Remove" `business.RemoveUser` (`phone+`); "Name a substitute" `business.SetSubstitute` (`phone+`) |
| Rules | "Suspend now" needs one administrator and acts within 10 s; giving rights needs two, and the page says who can confirm. A change shows as `Diff` what is added and taken away, and the sentences "What this person can do alone" before and after. An outside accountant is offered only reading and exports (`BUS-006`). Suspending never makes a rule easier (`BUS-003`) |
| Faults | `WLT-2152`: "The last administrator cannot be suspended or removed". `WLT-2158`: the change that waits, in place of the action |
| Phone | "Suspend now" first |

### BP-76 Invite

`/team/new` · Steps · `company.manage`

| | |
|---|---|
| Reads | `business.GetAccount`, `business.ListUsers` |
| Steps | Person: phone number, and whether an outside accountant · What the person does here, chosen from models: prepares payments, approves payments, writes invoices, wages, reads only, administers; then single rights, accounts, ceiling, group · What this makes possible (`business.TryRules`) · Invitation |
| Actions | "Invite" `business.AddUser` (`phone+`) |
| Rules | A model fills the rights in and is not stored. The third step names in words if somebody could now pay a supplier entered by the same person (`BUS-025`). The person sees nothing of the company before accepting (`BUS-005`) |

### BP-77 Yearly review

`/team/review` · Workbench · `company.manage`

| | |
|---|---|
| Reads | `business.ListUsers`, `business.ListSignIns` |
| Shows | Users one after the other: rights in words, last sign-in, what was done with each right in the last year, rights that were never used |
| Decisions | "Still right" `business.ConfirmUsers` (`phone`); "Take away what was not used" BP-75; "Suspend" `business.SuspendUser` (`phone`) |
| Rules | Users confirmed one by one are handed in together with one question to the phone, which lists all of them. The own access is confirmed by another administrator (`BUS-115`). The page says when users who are not confirmed will be suspended (`BUS-113`) |

### BP-78 Approval rules

`/rules` · Editor · `company.manage`

| | |
|---|---|
| Reads | `business.GetAccount`, `business.ListUsers` |
| Shows | The rules as steps over the amount: for each band how many persons, from which group, in which order; beside it a field "Who has to agree to …" that answers for one payment |
| Sections | Bands and numbers · New suppliers and files · Single accounts · Company software |
| Actions | "Try" `business.TryRules`; "Propose" `business.SetRules` (`phone+`) |
| Rules | "Propose" stands only after "Try". The answer shows payments of the last 90 days that would have asked for more or fewer persons, the smallest number of persons who can release a payment in each band, and everybody who could enter a supplier and pay it alone (`BUS-025`). The page says that every matching rule counts and the strictest wins. In a company with one owner a new rule acts after `business.ownerChangeDelay`, and the page names the time |
| Faults | If the guard has not taken over a version, then the page says "The old rules stay in force" (`BUS-018`) |

### BP-79 Changes

`/rules/changes`, `/rules/changes/:id` · Change · `company.manage`

| | |
|---|---|
| Reads | `business.ListChanges` |
| Shows | Changes of users, rules, suppliers, delivery and software: those that wait, then those of the last 90 days. One change: who proposed it and when, `Diff`, what the trial of BP-78 said, who can confirm it, when it acts |
| Filters | Kind, state |
| Decisions | "Confirm" `business.DecideChange` (`phone+`); "Refuse" `business.DecideChange`; "Take back" `business.WithdrawChange` |
| Rules | The page works out old and new values from the content and marks a rule that becomes easier. Whoever proposed a change can take it back but not confirm it, except in a company with one owner |

### BP-80 Company software

`/software` · Dossier · `company.manage`

| | |
|---|---|
| Reads | `business.ListTechnicalUsers` |
| Sections | Programs: name, rights, accounts, ceiling, permitted addresses, fingerprint of the key, last use · What a program may pay without a person, with limit and use of today · Interface description with examples |
| Actions | "New program" `business.CreateTechnicalUser` (`phone+`); "End now" `business.RevokeTechnicalUser` (`phone`) |
| Rules | A program can prepare and never approve (`BUS-101`). The page takes only a public key (`PRT-550`). Payments without a person stand in red words until an administrator has read the sentence that names limit, receivers and rule (`BUS-102`) |

### BP-81 Record of actions

`/record` · List · `company.manage`

| | |
|---|---|
| Reads | `business.GetAudit` |
| Shows | Everything that users and programs have done, newest first, as `History` |
| Filters | User or program, kind, period |
| Columns | Time, who, what, subject |
| Actions | "Export" `business.RequestExport`, `business.GetExport` with `company.statements.export` |
| Rules | Nothing here can be changed or deleted, also not by the institution (`BUS-114`). Reading a salary file is an action too |

### BP-82 Company

`/company` · Dossier · `company.user`

| | |
|---|---|
| Reads | `business.GetAccount`; `pricing.GetRemainingLimits` with `company.payments.view` |
| Sections | Details: name, registration number, owners, address, as proven by the institution · Limits as `LimitRows` · Own values: how long an approval holds, reminders, waiting time of a new supplier, reminder plan of invoices, scenario "late" · State with its reason |
| Actions | "Change the own values" `business.SetOptions` (`phone+`) with `company.manage`; "Close the account" BP-83 with `company.owner` |
| Rules | Beside each own value stand the value of the institution and the bounds. A value that protects less is a change that another administrator confirms (`BUS-016`); one that protects more needs one person. Details that are proven are changed by the institution, and the page says with which paper |

### BP-83 Close the company account

`/company/close` · Steps · `company.owner`

| | |
|---|---|
| Reads | `business.GetAccount` with `company.user` |
| Steps | What has to be settled first, with amounts and a way for each: payments that wait, files, open invoices, balances, standing orders, shops, loans · Where the money goes · What ends and what is kept, and for how long · Ask for the closing |
| Actions | "Close" `business.RequestClosure` (`phone+`) |
| Rules | While something is open, the last step cannot be reached (`WLT-2185`). The page offers all statements as files before the end. Until everything is settled the request can be taken back |

### BP-84 Open a company account

`/apply`, `/apply/:id` · Steps · signed in

| | |
|---|---|
| Reads | `onboarding.GetRequirements`, `onboarding.GetApplication` |
| Steps | Kind of organisation, and what will be needed · Registration number; the entry in the public register appears as `MatchTable` · Papers as `FileCheck` · Owners and representatives, each of whom proves the own identity in the app · Who administers · Conditions · Check, with the day until which an answer comes |
| Actions | "Begin" `onboarding.Start`; "Save" `onboarding.SubmitStep`; "Go on" `onboarding.Resume`; "Give up" `onboarding.CancelApplication` |
| Rules | The person who applies has an own proven account first. The step of the owners shows for each only "done" or "open", never what an owner has sent. Papers can be loaded here, a face or a document of a person only in the app |
| Faults | If the register does not answer, then the application goes on and the page says what is checked later |
