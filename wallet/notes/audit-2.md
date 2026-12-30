<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# Comparison of the documents with the running programs, 2026-12-29

Repeat it with `python3 -B scripts/loose_ends.py` in `wallet/`. The script searches for names, so an entry
is a question: a value can be used under another name. The proof is a test that changes the value
(`CFG-113`).

| What | Result |
|---|---|
| Programs with code that delivers events | 0. `kit/events` can do it; only its tests start it |
| Programs with code that runs jobs | 0. `kit/jobs` can do it; only its tests start it |
| Events that no source outside their module names | 284 of 330. Many need only a message to the customer, but `messages` gets its events in tests alone |
| Keys of a country pack without a reader | 80 of 134, and the new ones of [W-0028](../docs/adr/w-0028-one-running-system.md) |
| Settings that no source names | 53 of 595 |
| Programs with ports that answer "down" | `people`, `identity`, `connector`, `service` (`reporting`, `operations`, `insights`, `support` and others) |
| Parts of [architecture](../docs/architecture.md) §4 without a program | `business`, `portal`, `callback`; `service` for eleven modules |

## Keys of a country pack without a reader

They are checked and stored, and change nothing. Some are laws: cooling-off periods, deadlines for
complaints, thresholds of reports, unused accounts, contact hours for loans.

| Group | Keys |
|---|---|
| `money` | `currencies`, `decimals`, `replacement` |
| `services` | `forbidden` |
| `languages` | `default`, `legalMinimum`, `scripts` |
| `calendar` | `system`, `dayClose`, `businessHoursCutoff` |
| `holidays` | `list`, `movingConfirmedUntil` |
| `networks` | `holidays`, `instant`, `switch`, `qrStandard`, `identityLookup`, `batchTimes` |
| `phone` | `countryCode`, `nationalLength`, `mobilePrefixes` |
| `licences` | `types` |
| `agents` | `exclusive`, `locationBound`, `approvalForMove`, `minAge`, `moveNoticeDays`, `records`, `settlement`, `publication` |
| `fees` | `freeServices` |
| `complaints` | `ackHours`, `deadlines`, `deadlineUnit`, `refundDays`, `reversalHours`, `fraudNotifyMinutes`, `escalationBody` |
| `liability` | `reportDays` |
| `disclosure` | `required` |
| `texts` | `required` |
| `authentication` | `pinRequired`, `secondFactorAbove`, `liveCheck` |
| `devices` | `maxActive`, `instantOptOut` |
| `loans` | `yearlyCostMax`, `coolingOffDays`, `reviewDays`, `keyFactsRequired`, `rateChangeNoticeDays`, `licence`, `contactHours` |
| `access` | `standard`, `required` |
| `recalls` | `holdDays` |
| `data` | `location`, `transferRule`, `law`, `authority` |
| `incidents` | `dataBreachHours`, `supervisorHours` |
| `retention` | `transactions`, `identity`, `logs`, `complaints` |
| `aml` | `strHours`, `cashReportThresholdPerson`, `cashReportThresholdBusiness`, `cashReportDays` |
| `dormancy` | `inactiveMonths`, `dormantMonths`, `unclaimedYears`, `transferTo`, `noticeRule` |
| `reporting` | `calendar` |
| `registers` | `identity` |
| `ages` | `customerMin`, `minorProductsAllowed` |
| `notices` | `customerChangeDays` |

## Settings that no source names

| Module | Settings |
|---|---|
| `agent` | `classes` |
| `card` | `limitDefaults` |
| `config` | `country`, `timeZone`, `languages`, `currencies`, `minAppVersion`, `suspendedFunctions` |
| `connector` | `retry`, `enquirySchedule`, `healthInterval`, `refusalLimit`, `translations` |
| `identity` | `objectionLifetime` |
| `ledger` | `retention` |
| `lending` | `products`, `cancellationDays`, `penaltyCap` |
| `message` | `channels`, `lockScreenDetail` |
| `migration` | `batchSize` |
| `movement` | `approvalLifetime`, `sendWindow`, `pendingNoticeAge` |
| `ops` | `auditRetention` |
| `party` | `nameParts`, `contactRate`, `exportMaxRecords`, `contactProofLifetime`, `findableDefault` |
| `pricing` | `feeNotice` |
| `reach` | `lightMode`, `simpleMode`, `slowSpeed`, `ussdSessionCost` |
| `report` | `syncMaxRows`, `warehouseOverlap` |
| `risk` | `rescreenTime` |
| `savings` | `groupGraceDefault` |
| `settlement` | `schedules`, `delayDays`, `minimumPayout`, `reserveShare`, `reserveDays`, `supplyReserve`, `partialRun` |
| `trust` | `firstPaymentWait`, `outdatedAfter` |
| `wallet` | `providerSync`, `proofDeadline` |
| `watch` | `proofWait`, `inboundSingle`, `inboundOpen` |
