# Pages: Service and Messages

Common behaviour, meaning of the rows and navigation: [operations portal](../operations-portal.md). Rules behind the pages: [support](../../modules/support.md), [messages](../../modules/messages.md).

### OP-72 Conversations

`/conversations`, `/conversations/:id` · Workbench · `wallet.support.reply`

| | |
|---|---|
| Reads | `support.ListConversations`, `support.GetConversation` |
| Shows | Queue of the own team by waiting time; conversation with the page from which the customer asked, the movement or error concerned as a card, language, and the part answered by the assistant marked as automatic; surroundings with earlier cases, known service notices and fitting articles |
| Actions | "Answer" `support.ReplyConversation`; "Hand over" `support.HandOver`; "Make it a complaint" OP-75; templates with placeholders filled from the case; for the lead "Quality" `support.MarkQuality` with `wallet.support.lead` |
| Rules | A value that looks like a PIN, a code or a card number is removed while typing and on arrival, and its place says so. An address in a message of a customer is text. The customer's record opens only with the reason "case" (OP-11) |
| Phone | Conversation in full width; queue one step back |

### OP-73 Complaint

`/complaints/:id` · Record · `wallet.support.view`

| | |
|---|---|
| Reads | `support.GetComplaint`, `movement.Get` with `wallet.movement.view` |
| Shows | Deadline by law as the first line, with its calculation as `Explain`; words of the customer; movement with its `MoneyPath`; `StateTrack`; steps with persons and times; answers so far; similar complaints of the last 30 days as a number with their root cause |
| Actions | "Answer" `support.AnswerComplaint` (`S1`) with finding, reason, root cause and the way to the authority; "Raise" `support.Escalate`; "Root cause" `support.RecordRootCause`; "Prepare a compensation" OP-36 |
| Rules | The answer is written beside a preview in the customer's language, on the letter of the institution. It cannot be sent without reason and root cause (`WLT-2311`). A complaint about a person is not shown to this person or the team (`SUP-049`) |

### OP-74 Dispute

`/disputes/:id` · Record · `wallet.support.view`

| | |
|---|---|
| Reads | `support.GetDispute`, `movement.Get` with `wallet.movement.view`, `transfer.ListEvidence` with `wallet.transfer.evidence`, `agent.GetHandOver` with `wallet.agent.view`, `card.ListAuthorisations` with `wallet.card.view` |
| Shows | Question of the dispute in one sentence; both sides in two columns on one time line; evidence that the system collected, each with source and time; what the rule for this kind asks; provisional credit; deadlines of the law and of the scheme |
| Decisions | Result, amount, reason, text: `support.DecideDispute` (`S1`, `S2`). An appeal opens the same page with the first decision folded and another person as decider |
| Rules | The page names which part of the evidence is missing before a decision is possible. What the other side may read is marked |

### OP-75 New complaint

`/complaints/new` · Steps · `wallet.support.complaints`

| | |
|---|---|
| Reads | `ops.SearchCustomers`, `movement.List`, `support.ListCases` |
| Steps | Who complains, or a person without an account; how it arrived and on which day; what it is about; words of the person; what the person wants; files; `support.RegisterComplaint` |
| Rules | The day of receipt decides about the deadline, not the day of entry; the page shows the resulting date before saving. An open complaint about the same movement is named (`WLT-2310`) |

### OP-76 Complaints and disputes

`/service/cases` · List · `wallet.support.view`

| | |
|---|---|
| Reads | `support.ListCases` |
| Filters | Kind, category, state, level, team, deadline, source, card scheme |
| Columns | Number, kind and category, amount, deadline, state, team, who works on it |
| Shows | Head: cases by days left as a histogram, so that a wave is seen a week before |
| Actions | Opens OP-73 or OP-74; "Register a complaint" OP-75 |

### OP-77 Help content

`/help-content`, `/help-content/:code` · Editor · `wallet.support.content`

| | |
|---|---|
| Reads | `config.GetVersion`, `config.ListVersions`, `support.GetMeasures` |
| Shows | Articles with languages as a grid: released, older than the original, missing; for one article the text beside a preview for app, USSD and speech; "helped" share; searches without a result, most frequent first |
| Actions | "Save as draft" `config.PutDraft`; "Send for release" `config.Submit` (`S2`) through OP-110 |
| Rules | A search without a result opens a new article with these words as the title |

### OP-78 Service notices

`/service/notices` · List · `wallet.support.notices`

| | |
|---|---|
| Reads | `config.GetInstitution`, `support.GetMeasures` |
| Shows | Published notices with services, channels, since when, expected end, number of customers who have read them; notices of the past |
| Actions | "Publish" `support.PublishNotice` (`S1`) with a preview for each language and channel; "Over" `support.EndNotice` (`S1`) |
| Rules | A notice needs a text in every language (`WLT-2330`). When a connector or a biller is paused, the page offers a prepared notice with the services concerned |

### OP-79 Deliveries

`/messages`, `/messages/deliveries` · Overview · `wallet.message.view`

| | |
|---|---|
| Reads | `message.GetReport`, `message.GetStatus`, `connector.GetHealth` with `wallet.connector.view` |
| Shows | Messages by channel and provider: delivered, failed, time to delivery as `BandChart`; security messages apart from the others, because they must arrive; cost today against the usual day; reasons of failure in words |
| Filters | Channel, provider, topic, template, period |
| Actions | "Send again" `message.SendAgain` (`S1`) with `wallet.message.resend`, from the messages of an open customer view; "Pause the provider" leads to OP-124 |
| Rules | The page holds no telephone number and no text of a sent message |

### OP-80 Document

`/documents/:id` · Record · `wallet.message.document`

| | |
|---|---|
| Reads | `message.GetDocument` |
| Shows | `DocumentView` with watermark; number, date, code by which anybody can check the document, state of its signature |
| Rules | Opens with a reason, from the customer view only. The file comes from the separate address for documents (`SCR-061`). "Download" does not exist; "Send to the customer again" does |

### OP-81 Message rules

`/messages/templates`, `/messages/templates/:key` · Editor · `wallet.message.template`

| | |
|---|---|
| Reads | `config.ListVersions`, `config.GetVersion`, `message.PreviewTemplate` |
| Shows | Rules as a grid of events and template keys with topic, channels and "can be switched off"; for one key its text in the approved and in a proposed text pack, as a preview for push, inbox, SMS with number of parts and cost, e-mail and letter, each in every language |
| Actions | "Send a test to me" `message.TestTemplate`; for the rules "Save as draft" `config.PutDraft` and "Send for release" `config.Submit` (`S2`) |
| Rules | The texts can be read here and not changed; they come with the release of the plugin `inbox` (OP-116). A security message with an address or a telephone number, or a rule whose text is missing, is marked as an error. The longest value of each placeholder is used in the preview |

### OP-82 Campaigns

`/messages/campaigns`, `/messages/campaigns/:id` · Record · `wallet.message.campaign`

| | |
|---|---|
| Reads | `message.ListCampaigns`, `message.GetCampaign` |
| Shows | List with state, audience, result. For one campaign: audience as a sentence with its size, excluded persons by reason, trial with result, cost, complaints and "no more offers" against the usual value, progress |
| Actions | "Calculate" `message.PrepareCampaign`; "Try with a small part" `message.StartTrial`; "Release the rest" `message.ApproveCampaign` (`S2`) with `wallet.message.approve`; "Pause", "Continue", "Stop" `message.PauseCampaign`, `message.ResumeCampaign`, `message.StopCampaign` (`S1`) |
| Rules | The release is offered only after the trial with 1% has its result, and not to the person who prepared the campaign (`MSG-061`). A campaign that paused itself says which value was passed (`MSG-049`, `MSG-064`) |

### OP-83 Measures of the service

`/service/measures` · Overview · `wallet.support.view`

| | |
|---|---|
| Reads | `support.GetMeasures`, `ops.GetQueueStats` with `wallet.ops.queue.manage` |
| Shows | Time to the first answer and to the solution, solved at the first contact, reopened, complaints per 10,000 movements by type, root causes over twelve weeks with their change, answers of customers to the one question |
| Rules | Numbers of teams, never of persons (`OPS-051`). A root cause that grows names the page where it can be changed, for example a biller or a text |
