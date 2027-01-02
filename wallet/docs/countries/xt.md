# Country pack: Testland (`xt`)

Testland does not exist. The pack is built to break assumptions that hold in real countries by accident. Every value has the evidence `defined`. The pack is used only in test environments; activation in `live` is refused. Its sources are this file, so no address is given.

A programme that passes its tests with this pack contains no fixed currency, no fixed number of decimals, no fixed weekend, no fixed time zone and no fixed name structure.

## 1. Basic data

| Key | Value | Evidence | Source and section | Remark |
|---|---|---|---|---|
| `money.currencies` | `XTS`, `XTT` | `defined` | this file | `XTS` is the ISO 4217 test code. `XTT` is an invented code |
| `money.decimals` | `XTS` 0; `XTT` 3 | `defined` | this file | |
| `money.cashStep` | `XTS` 1; `XTT` 1 | `defined` | this file | Every amount can be paid in cash |
| `money.replacement` | none | `defined` | this file | |
| `services.forbidden` | none | `defined` | this file | |
| `languages.list` | `ar-x-testland`, `de-x-testland` | `defined` | this file | First: Arabic script, right to left. Second: long words |
| `languages.default` | `ar-x-testland` | `defined` | this file | |
| `languages.legalMinimum` | both | `defined` | this file | |
| `languages.scripts` | Arabic (right to left); Latin | `defined` | this file | |
| `calendar.timeZone` | `Test/Testland`: standard UTC+05:45, summer UTC+06:45 | `defined` | this file | 2027: forward 2027-03-26 02:00 to 03:00; back 2027-10-29 02:00 to 01:00 |
| `calendar.system` | 13-month display calendar: 12 months of 30 days and a 13th of 5 or 6 days; Gregorian stored | `defined` | this file | Year starts on 1 September |
| `calendar.weekend` | Friday, Saturday | `defined` | this file | |
| `calendar.dayClose` | 18:00 local | `defined` | this file | A movement at 18:00:00 belongs to the next business day |
| `calendar.businessHoursCutoff` | 15:00 | `defined` | this file | |
| `phone.countryCode` | +999 | `defined` | this file | |
| `phone.nationalLength` | 6 to 12 digits | `defined` | this file | |
| `phone.mobilePrefixes` | 0, 5 | `defined` | this file | A leading 0 belongs to the number and is not removed |
| Names | one part only; no family name; up to 80 characters | `defined` | this file | |

Testland has no regions with own values, names no base pack, and is the only place that its institution serves.

## 2. Regulator and licence types

| Key | Value | Evidence | Source and section | Remark |
|---|---|---|---|---|
| `licences.types` | Harbour bank; lantern issuer | `defined` | this file | Regulator: Testland Monetary Office |

## 3. Customer levels

The codes `level0` to `level3` are shared by all modules and are not changed. The names are words. Amounts are in `XTS`; `XTT` counts with the reference rate of the business day (`PRL-035`).

| Key | Value | Evidence | Source and section | Remark |
|---|---|---|---|---|
| `levels.used` | `level0`, `level1`, `level2`, `level3` | `defined` | this file | |
| `levels.0.name` / `.1.name` / `.2.name` / `.3.name` | Shell / Reef / Harbour / Open Sea | `defined` | this file | |
| `levels.1.bankData` | the class `full`; none for the other levels | `defined` | this file | |
| `levels.0.documents` | phone number | `defined` | this file | |
| `levels.1.documents` | one-part name, live photo | `defined` | this file | |
| `levels.2.documents` | level 1 and a register number | `defined` | this file | |
| `levels.3.documents` | level 2, proof of residence, approval by two staff | `defined` | this file | |
| `levels.<n>.checks` | screening | `defined` | this file | |
| `limits.level0.balanceMax` / `.dayMax` / `.paymentMax` | 0 / 0 / 0 | `defined` | this file | No money at this level |
| `limits.level1.balanceMax` / `.dayMax` / `.paymentMax` | 20,000 / 15,000 / 12,000 | `defined` | this file | |
| `limits.level2.balanceMax` / `.dayMax` / `.paymentMax` | 200,000 / 100,000 / 50,000 | `defined` | this file | |
| `limits.level3.balanceMax` / `.dayMax` / `.paymentMax` | none / 1,000,000 / 500,000 | `defined` | this file | |
| `limits.level<n>.monthMax`, `.p2pDayMax`, `.merchantDayMax` | none | `defined` | this file | |
| `limits.cashInDayMax`, `.cashOutDayMax`, `.billDayMax` | 8,000 | `defined` | this file | |
| `limits.cashInWeekMax`, `.cashOutWeekMax`, `.billWeekMax` | 30,000 | `defined` | this file | |
| `limits.contactlessPaymentMax` / `.contactlessDayMax` / `.ussdDayMax` | 500 / 1,500 / 5,000 | `defined` | this file | |
| `limits.windows` | none | `defined` | this file | Limits do not depend on the hour |

## 4. Agents

| Key | Value | Evidence | Source and section | Remark |
|---|---|---|---|---|
| `agents.exclusive` | false | `defined` | this file | |
| `agents.locationBound` | false: travelling agents on boats | `defined` | this file | |
| `agents.approvalForMove`, `agents.moveNoticeDays` | false; 0 | `defined` | this file | |
| `agents.minAge` | 21 | `defined` | this file | |
| `agents.cashOutDayMax` / `.cashInDayMax` | 300,000 / 300,000 | `defined` | this file | |
| `agents.records` | every transaction, 12 years | `defined` | this file | |
| `agents.settlement` | with the next network batch | `defined` | this file | |
| `agents.publication` | list at every outlet in both languages | `defined` | this file | |

## 5. Payment networks

| Key | Value | Evidence | Source and section | Remark |
|---|---|---|---|---|
| `networks.instant` | none | `defined` | this file | |
| `networks.switch` | Testland clearing, batch only | `defined` | this file | |
| `networks.batchTimes` | 11:00 and 16:00 on business days | `defined` | this file | Money arrives with the batch |
| `networks.holidays` | none | `defined` | this file | The network rests on the holidays of section 13 only |
| `networks.qrStandard` | none | `defined` | this file | |
| `networks.identityLookup` | register number | `defined` | this file | |
| `names.paymentScript` | none | `defined` | this file | |
| `recalls.holdDays` | 0 | `defined` | this file | Nothing is held back |
| `networks.fraudRegister` | none | `defined` | this file | | |
| `transfers.partyData`, `transfers.partyDataMissing` | none | `defined` | this file | | |
| `safeguarding.packHours`, `safeguarding.bankShareMax`, `safeguarding.insurerFile` | 72; none; none | `defined` | this file | | |
| `access.standard`, `access.required` | none; false | `defined` | this file | |

## 6. Fees, taxes and duties

| Key | Value | Evidence | Source and section | Remark |
|---|---|---|---|---|
| `fees.max` (transfer) | 200 per payment | `defined` | this file | |
| `fees.freeServices` | balance enquiry | `defined` | this file | |
| `fees.notAbove` | none | `defined` | this file | |
| `fees.yearlyStatement` | false | `defined` | this file | | |
| `fees.increaseNoticeDays` | 45 | `defined` | this file | |
| `taxes.list`: tide tax on the amount | 0.2% of the amount of a transfer, paid by the source | `defined` | this file | |
| `taxes.list`: service tax on the fee | 17.5% of every fee, paid by whoever pays the fee | `defined` | this file | |
| `taxes.list`: lighthouse levy | 25 on a transfer whose amount is above 10,000; not at exactly 10,000 | `defined` | this file | |
| `taxes.documents` | none | `defined` | this file | |
| `taxes.residenceReports` | none | `defined` | this file | |
| Receiver fee | merchant payment: fee 1% of the amount, paid by the receiver | `defined` | this file | |

Worked example. A transfer of `XTS` 12,000 with a fee of 150 paid by the source: tide tax 24, service tax 26 (26.25 rounded half to even), levy 25. The source pays 12,225.

## 7. Customer protection

| Key | Value | Evidence | Source and section | Remark |
|---|---|---|---|---|
| `complaints.ackHours` | 48 | `defined` | this file | |
| `complaints.deadlineUnit` | calendar days | `defined` | this file | Weekends and holidays count |
| `complaints.deadlines` | 9 for all categories; 3 for fraud | `defined` | this file | |
| `complaints.refundDays` | 1 business day | `defined` | this file | |
| `complaints.reversalHours` | 72 | `defined` | this file | |
| `complaints.fraudNotifyMinutes` | 90 | `defined` | this file | |
| `complaints.escalationBody` | Testland Ombud | `defined` | this file | |
| `liability.reportDays`, `liability.customerMax`, `liability.creditDays`, `liability.creditMax` | none | `defined` | this file | A dispute is decided by staff; no credit follows by rule |
| `tricked.refund` | false | `defined` | this file | | Such a case is taken and decided by staff; no refund follows from the pack |
| `tricked.reportDays`, `tricked.decideDays`, `tricked.refundHours`, `tricked.refundMax`, `tricked.excessMax`, `tricked.receiverShare`, `tricked.refusalReasons` | none | `defined` | this file | | |
| `debits.allowed`, `debits.withoutConfirmation` | false; false | `defined` | this file | The function is off |
| `debits.refundDays`, `debits.unauthorisedMonths`, `debits.noticeDays` | none | `defined` | this file | |
| `products.coolingOffDays` | none | `defined` | this file | |
| `accounts.closureNotice` | none | `defined` | this file | |
| `disclosure.required` | fee list and terms in both languages | `defined` | this file | |
| `texts.required` | terms, privacy notice, fee list, key facts, each in both languages | `defined` | this file | |
| `notices.customerChangeDays` | 45 | `defined` | this file | |

## 8. Authentication, device, SIM and USSD

| Key | Value | Evidence | Source and section | Remark |
|---|---|---|---|---|
| `authentication.pinRequired` | true | `defined` | this file | |
| `authentication.secondFactorAbove` | 0 | `defined` | this file | |
| `authentication.liveCheck` | opening, recovery, level change | `defined` | this file | |
| `authentication.factorsForbidden` | none | `defined` | this file | |
| `devices.maxActive` | 3 | `defined` | this file | |
| `devices.newDeviceHours` / `.newDeviceMax` | 36 / 1,000 | `defined` | this file | |
| `devices.limitRaiseDelayMinimum` | 24 | `defined` | this file | |
| `devices.instantOptOut` | false | `defined` | this file | |
| `sim.phoneChangeMaxLifetime` | 2 | `defined` | this file | |
| `sim.swapCheckRequired` / `.coolingHours` | false / 0 | `defined` | this file | |
| `ussd.channelAllowed`, `ussd.optInRequired` | true / true | `defined` | this file | |

## 9. Lending

| Key | Value | Evidence | Source and section | Remark |
|---|---|---|---|---|
| `loans.licence` | harbour banks only | `defined` | this file | |
| `loans.keyFactsRequired` | true | `defined` | this file | |
| `loans.yearlyCostMethod` | `effective` | `defined` | this file | |
| `loans.yearlyCostMax` | none | `defined` | this file | |
| `loans.reviewDays` / `.coolingOffDays` | 1 / 8 business days | `defined` | this file | |
| `loans.rateChangeNoticeDays` | 21 business days | `defined` | this file | |
| `loans.contactHours` | Sunday to Thursday, 09:00 to 14:00 | `defined` | this file | |
| `loans.penaltyDailyMax` / `.penaltyCapMax` / `.feesMax` | 1 000 millionths a day / 20% / 5% | `defined` | this file | |

## 10. Data protection

| Key | Value | Evidence | Source and section | Remark |
|---|---|---|---|---|
| `data.law`, `data.authority` | Testland Data Act; Testland Data Warden | `defined` | this file | |
| `data.location` | all data, backups and logs stay in Testland | `defined` | this file | |
| `data.transferRule` | storing or copying any data outside Testland is forbidden, without exception | `defined` | this file | |
| `incidents.dataBreachHours` | 12 | `defined` | this file | |
| `incidents.supervisorHours` | 2 | `defined` | this file | |
| `incidents.steps` | none | `defined` | this file | Only the hours above |
| `retention.transactions` / `.identity` / `.logs` / `.complaints` | 12 / 8 / 3 / 5 years | `defined` | this file | |

## 11. Money laundering

| Key | Value | Evidence | Source and section | Remark |
|---|---|---|---|---|
| `aml.strHours` | 6 | `defined` | this file | |
| `aml.cashReportThresholdPerson` / `...Business` | 7,000 / 70,000 | `defined` | this file | Below the daily cash limit, so both act |
| `aml.cashReportDays` | 2 | `defined` | this file | |
| `aml.modelReviewMonths`, `aml.alertHours` | 12; high 24, medium 72, low 240 | `defined` | this file | | |
| `incidents.fraudReportHours` | 4 | `defined` | this file | |
| `reporting.calendar` | every Sunday for the week before; 13th month report within 3 days of its end | `defined` | this file | |

## 12. Dormancy and unclaimed balances

| Key | Value | Evidence | Source and section | Remark |
|---|---|---|---|---|
| `dormancy.inactiveMonths` / `.dormantMonths` | 2 / 4 | `defined` | this file | |
| `dormancy.unclaimedYears` | 3 | `defined` | this file | |
| `dormancy.transferTo` | Testland Treasury | `defined` | this file | |
| `dormancy.noticeRule` | one notice 30 days before | `defined` | this file | |
| `ages.customerMin` / `.minorProductsAllowed` | 16 / true with a guardian | `defined` | this file | |
| `registers.identity` | Testland register, numbers of 7 letters and digits | `defined` | this file | |

## 13. Public holidays 2027

`holidays.list`:

| Date | Holiday | Kind | Evidence |
|---|---|---|---|
| 2027-03-25 | Tide Day (Thursday, before the weekend and the clock change) | fixed | `defined` |
| 2027-03-28 | Second Tide Day (Sunday) | fixed | `defined` |
| 2027-08-31 | Old Year's Day | fixed | `defined` |
| 2027-09-01 | New Year of the 13-month calendar | fixed | `defined` |
| 2027-10-10 | Lantern Feast | moving, confirmed yearly | `defined` |

`holidays.movingConfirmedUntil` = 2027-12-31.

## 14. What a test cannot take from this pack

Nothing is left to be supplied: the values are complete by definition. A module that needs a new key adds it to the [README](README.md) and to this file.

## 15. Tests and the peculiarity each uses

The identifiers below belong to this pack. Each test runs the normal behaviour of a module with the value named.

| Test | Peculiarity | Expected result | Modules |
|---|---|---|---|
| `XT-01` | `XTS` without decimals, `XTT` with 3 | No rounding to 2 places; the worked example of section 6 holds | ledger, pricing, reach |
| `XT-02` | Weekend Friday and Saturday | Business day after Wednesday 2027-03-24 is Monday 2027-03-29 (holidays 25 and 28, weekend 26 and 27) | config, settlement |
| `XT-03` | Day closes at 18:00 | A movement at 18:00:00 carries the next business day | ledger, movement |
| `XT-04` | Offset of 45 minutes and clock change | Daily limits reset at local midnight on days of 23 and 25 hours; no hour is counted twice or lost | pricing, report |
| `XT-05` | Right-to-left default language | Layout is mirrored; amounts and numbers keep their direction | reach |
| `XT-06` | Long words | No text is cut; buttons grow | reach |
| `XT-07` | One-part names | No step asks for a family name | party, onboarding |
| `XT-08` | Phone numbers of 6 to 12 digits, leading 0 kept | Both ends are accepted; 5 and 13 digits are refused | party, identity |
| `XT-09` | Tax on amount and tax on fee | Two separate lines in quote and journal (`PRL-004`) | pricing, ledger |
| `XT-10` | Levy only above 10,000 | 10,000 has no levy; 10,001 has it | pricing |
| `XT-11` | Fee paid by the receiver | The source pays the amount and its taxes; the receiver gets the amount less fee and service tax (`PRL-003`) | pricing, merchant |
| `XT-12` | Level names as words | No screen or message shows a level number | onboarding, message |
| `XT-13` | 13-month display calendar | The 13th month shows, and dates are stored unchanged | config, reach |
| `XT-14` | Complaint deadline in calendar days | The deadline counts Friday, Saturday and holidays | support |
| `XT-15` | No data outside the country | An installation with a backup or a connector target marked as abroad is refused | ops, connector |
| `XT-16` | Batch network twice a day | A transfer out waits for 11:00 or 16:00 and is shown as pending, not failed | movement, settlement |
| `XT-17` | Levy, limits and country bounds | A limit or fee above the pack is refused (`PRL-031`, `PRL-008`) | pricing |
