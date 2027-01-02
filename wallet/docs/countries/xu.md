# Country pack: Unionland (`xu`)

Unionland does not exist. The pack takes the opposite of [Testland](xt.md) and of the real packs wherever the design had a silent assumption ([W-0020](../adr/w-0020-every-country.md)): rules that differ by region, several time zones, a shared base, a served place abroad, money that leaves without the payer, a currency that ends, and services that are missing. Every value has the evidence `defined`. The pack is used only in test environments; activation in `live` is refused. Its sources are this file, so no address is given.

A programme that passes its tests with this pack and with Testland does not assume that one country has one set of rules, that a customer lives where the institution is, or that agents, USSD and every level exist.

| Code | What it is |
|---|---|
| `XU` | Unionland, the home country. Regions: `XU-A` (seat of the institution), `XU-B`, `XU-C` |
| `XB` | Bond of Three, the base pack: a monetary union of `XU`, `XV` and `XW` |
| `XV` | Vesperland, a further place that the institution serves (§14) |
| `XW` | Third member of the Bond. The institution does not serve it, and it has no pack |

Sections 1 to 13 give the values of the country `XU`. The remark "from `XB`" marks a value that the pack does not hold itself. Section 14 gives the values of the regions and of `XV`.

**Amounts** are in `XUS` unless another currency is named. Each key with an amount has two entries: `XUS` until 2027-06-30, and `XUN` from 2027-07-01 (`appliesFrom`) at one thousandth. All amounts are multiples of `XUS` 10.00, so that this division needs no rounding.

## 1. Basic data

| Key | Value | Evidence | Source and section | Remark |
|---|---|---|---|---|
| `money.currencies` | `XUS` until 2027-06-30, `XUN` from 2027-07-01; `XUZ` beside both | `defined` | this file | From `XB`. Invented codes. Two currencies are in daily use at any time |
| `money.decimals` | `XUS` 2; `XUN` 2; `XUZ` 0 | `defined` | this file | From `XB` |
| `money.cashStep` | `XUS` 5; `XUN` 1; `XUZ` 1 | `defined` | this file | From `XB`. The step belongs to the currency, not to the country |
| `money.replacement` | old `XUS`, new `XUN`; 1,000 old = 1 new; each wallet rounded half up to 0.01 `XUN`; day 2027-07-01; both amounts from 2027-04-01 to 2027-12-31 | `defined` | this file | From `XB`. The day begins at 00:00 in the time zone of the institution. `XUZ` is not replaced |
| `services.forbidden` | `agents` (place `home`); loans of the kind `salary_advance` (place `customer`) | `defined` | this file | |
| `languages.list` | `ja-x-union`, `vi-x-union` | `defined` | this file | First: written without spaces between words. Second: letters that carry two marks, one above the other |
| `languages.default` | `ja-x-union` | `defined` | this file | |
| `languages.legalMinimum` | both | `defined` | this file | |
| `languages.scripts` | Japanese (Han, Hiragana, Katakana); Latin with stacked marks | `defined` | this file | |
| `calendar.timeZone` | `Test/Union-A`: UTC-05:00 all year | `defined` | this file | Zone of the institution. Zones of the customers: §14 |
| `calendar.system` | Gregorian | `defined` | this file | |
| `calendar.weekend` | Saturday, Sunday | `defined` | this file | |
| `calendar.dayClose` | 00:00 | `defined` | this file | In the zone of the institution |
| `calendar.businessHoursCutoff` | 17:00 | `defined` | this file | |
| `phone.countryCode` | +990 | `defined` | this file | Shared with `XV` |
| `phone.nationalLength` | 10 digits after the trunk 0 is removed | `defined` | this file | |
| `phone.mobilePrefixes` | 4; 868 | `defined` | this file | 868 is the range of `XV`. The number does not tell where a person lives |
| Names | family name first, then one to three further parts; and a payment name in a second script (§5) | `defined` | this file | |

## 2. Regulator and licence types

| Key | Value | Evidence | Source and section | Remark |
|---|---|---|---|---|
| `licences.types` | Union bank; wallet issuer | `defined` | this file | Regulator: Union Supervision. The licence is valid in `XU` and `XV`. Central bank of the Bond: Council of Three |

## 3. Customer levels

Only `level1` and `level2` exist. The limits of a level that is not used are 0, so that a level switched on by mistake moves no money.

| Key | Value | Evidence | Source and section | Remark |
|---|---|---|---|---|
| `levels.used` | `level1`, `level2` | `defined` | this file | |
| `levels.0.name`, `levels.3.name` | none | `defined` | this file | Not used |
| `levels.<n>.bankData` | none | `defined` | this file | |
| `levels.1.name` / `levels.2.name` | Shore / Ridge | `defined` | this file | |
| `levels.0.documents`, `levels.3.documents` | none | `defined` | this file | Not used |
| `levels.1.documents` | official name, payment name, date of birth, address of residence with region, register number | `defined` | this file | The place is needed from the first day, because values depend on it |
| `levels.2.documents` | level 1 and an identity document with a live photo | `defined` | this file | |
| `levels.<n>.checks` | screening; phone number confirmed by the operator | `defined` | this file | Not by a code by SMS (§8) |
| `limits.level0.balanceMax` / `.dayMax` / `.monthMax` / `.paymentMax` / `.p2pDayMax` / `.merchantDayMax` | 0 each | `defined` | this file | Not used |
| `limits.level1.balanceMax` / `.dayMax` / `.monthMax` | 50,000.00 / 20,000.00 / 100,000.00 | `defined` | this file | |
| `limits.level1.paymentMax` / `.p2pDayMax` / `.merchantDayMax` | 10,000.00 / 8,000.00 / 15,000.00 | `defined` | this file | |
| `limits.level2.balanceMax` / `.dayMax` / `.monthMax` | none / 200,000.00 / 2,000,000.00 | `defined` | this file | |
| `limits.level2.paymentMax` / `.p2pDayMax` / `.merchantDayMax` | 100,000.00 / 80,000.00 / none | `defined` | this file | |
| `limits.level3.balanceMax` / `.dayMax` / `.monthMax` / `.paymentMax` / `.p2pDayMax` / `.merchantDayMax` | 0 each | `defined` | this file | Not used |
| `limits.windows` | 20:00 to 06:00 at the place of the customer; `p2p_transfer`, `instant_out` and `bank_transfer_out` together; 1,000.00 for each night; the customer may choose 22:00 as the beginning, not another end | `defined` | this file | Both levels |
| `limits.cashInDayMax` / `.cashInWeekMax` | 5,000.00 / 20,000.00 | `defined` | this file | At machines and counters |
| `limits.cashOutDayMax` / `.cashOutWeekMax` | 2,000.00 / 10,000.00 | `defined` | this file | At machines and counters |
| `limits.billDayMax` / `.billWeekMax` | 10,000.00 / 30,000.00 | `defined` | this file | |
| `limits.contactlessPaymentMax` / `.contactlessDayMax` | 100.00 / 300.00 | `defined` | this file | |
| `limits.ussdDayMax` | 0 | `defined` | this file | The channel does not exist |

## 4. Agents

There are no agents (`services.forbidden`). The keys exist, because a pack holds every key.

| Key | Value | Evidence | Source and section | Remark |
|---|---|---|---|---|
| `agents.exclusive`, `agents.locationBound`, `agents.approvalForMove` | false | `defined` | this file | |
| `agents.minAge`, `agents.moveNoticeDays` | none | `defined` | this file | |
| `agents.cashOutDayMax` / `.cashInDayMax` | 0 / 0 | `defined` | this file | |
| `agents.records`, `agents.settlement`, `agents.publication` | none | `defined` | this file | |

## 5. Payment networks

| Key | Value | Evidence | Source and section | Remark |
|---|---|---|---|---|
| `networks.instant` | Bond Instant, at every hour of every day | `defined` | this file | From `XB` |
| `networks.switch` | Bond Clearing, in batches; also carries direct debits | `defined` | this file | From `XB` |
| `networks.batchTimes` | 10:00 and 16:00 in the zone of `XU-A` | `defined` | this file | From `XB` |
| `networks.holidays` | Bond Clearing: 2027-11-09. Bond Instant: none | `defined` | this file | From `XB`. A Tuesday that is a business day everywhere else |
| `networks.qrStandard` | Bond QR | `defined` | this file | From `XB` |
| `networks.identityLookup` | name check of Bond Instant on the payment name | `defined` | this file | From `XB` |
| `names.paymentScript` | `Kana` | `defined` | this file | From `XB`. The networks compare this name, not the official one |
| `recalls.holdDays` | 7 | `defined` | this file | From `XB`. Counted in full days of 24 hours from the report of the network |
| `networks.fraudRegister` | Bond Fraud Register | `defined` | this file | | |
| `transfers.partyData` | across the border, every amount: name, account, town and country of both, date of birth of the payer | `defined` | this file | | |
| `transfers.partyDataMissing` | hold | `defined` | this file | | |
| `safeguarding.packHours`, `safeguarding.bankShareMax`, `safeguarding.insurerFile` | 48; 60%; format 1 of the Bond insurer | `defined` | this file | | |
| `access.standard`, `access.required` | Bond Open Access 1; true | `defined` | this file | From `XB` |

## 6. Fees, taxes and duties

| Key | Value | Evidence | Source and section | Remark |
|---|---|---|---|---|
| `fees.max` (`p2p_transfer`) | 0.00 | `defined` | this file | |
| `fees.max` (`bank_transfer_out`) | 10.00 for an amount up to 1,000.00; 20.00 above | `defined` | this file | |
| `fees.notAbove` | `instant_out` not above `bank_transfer_out` | `defined` | this file | From `XB`. For every amount |
| `fees.yearlyStatement` | true | `defined` | this file | | |
| `fees.freeServices` | balance enquiry, statement, end of a contract | `defined` | this file | |
| `fees.increaseNoticeDays` | 60 | `defined` | this file | |
| `taxes.list`: service duty | 6% of every fee, paid by whoever pays the fee | `defined` | this file | Place `customer` |
| `taxes.list`: sales tax | set by each region (§14); base: net price of a sale; paid by the buyer, shown by the seller | `defined` | this file | Place `seller`. Rounded half to even for each invoice or receipt |
| `taxes.documents` | `invoice`, `receipt` and `credit_note`: registered `before` they are handed out; after a failure of the authority within 48 h | `defined` | this file | Place `seller`. Authority: Union Revenue Office |
| `taxes.residenceReports` | Bond Standard on Tax Residence; each year by 31 May for the year before; Union Revenue Office | `defined` | this file | |

Worked example. A `bank_transfer_out` of `XUS` 2,000.00 with a fee of 20.00 paid by the source. Customer in `XU-A`: service duty 1.20, together 2,021.20. Customer in `XV`: service duty 12% = 2.40, together 2,022.40.

## 7. Customer protection

| Key | Value | Evidence | Source and section | Remark |
|---|---|---|---|---|
| `complaints.ackHours` | 72 | `defined` | this file | |
| `complaints.deadlineUnit` | business days | `defined` | this file | The first day after the receipt is day 1. Holidays of the customer's region do not count |
| `complaints.deadlines` | 15 for all categories; 5 for fraud | `defined` | this file | The regions have shorter ones |
| `complaints.refundDays` | 5 | `defined` | this file | |
| `complaints.reversalHours` | 48 | `defined` | this file | |
| `complaints.fraudNotifyMinutes` | 240 | `defined` | this file | |
| `complaints.escalationBody` | Union Ombud | `defined` | this file | |
| `liability.reportDays` | 60 | `defined` | this file | From the day of the message about the payment |
| `liability.customerMax` | 50.00 for a report within 2 business days; 500.00 for a later one | `defined` | this file | From the same day |
| `liability.creditDays` | 10 | `defined` | this file | Business days from the report |
| `liability.creditMax` | 5,000.00 | `defined` | this file | |
| `tricked.refund` | true | `defined` | this file | | |
| `tricked.reportDays`, `tricked.decideDays`, `tricked.refundHours` | 90; 10; 48 | `defined` | this file | | |
| `tricked.refundMax`, `tricked.excessMax` | 85,000.00; 100.00 | `defined` | this file | | |
| `tricked.receiverShare` | 50% | `defined` | this file | | |
| `tricked.refusalReasons` | own fraud, gross negligence, late report | `defined` | this file | | |
| `debits.allowed` | true | `defined` | this file | From `XB` |
| `debits.withoutConfirmation` | true | `defined` | this file | From `XB`. The institution must execute a debit on a mandate that only the payee holds |
| `debits.refundDays` | 56 | `defined` | this file | From `XB`. The 56th day after the debit is the last one |
| `debits.unauthorisedMonths` | 13 | `defined` | this file | From `XB` |
| `debits.noticeDays` | 14 | `defined` | this file | **Replaces** the 21 of `XB`, although 14 is less strict |
| `products.coolingOffDays` | 14 for every kind of product other than a loan | `defined` | this file | The 14th day after the opening is the last one |
| `accounts.closureNotice` | 60 days | `defined` | this file | |
| `disclosure.required` | fee list, terms, ways to block and to take back a debit | `defined` | this file | |
| `texts.required` | terms, privacy notice, fee list, key facts, each in both languages | `defined` | this file | |
| `notices.customerChangeDays` | 60 | `defined` | this file | |

## 8. Authentication, device, SIM and USSD

| Key | Value | Evidence | Source and section | Remark |
|---|---|---|---|---|
| `authentication.pinRequired` | false | `defined` | this file | The law asks for none; the rules of [identity](../modules/identity.md) hold unchanged |
| `authentication.secondFactorAbove` | 100.00 | `defined` | this file | |
| `authentication.liveCheck` | level change | `defined` | this file | |
| `authentication.factorsForbidden` | `sms_code` | `defined` | this file | From `XB` |
| `devices.maxActive` | 5 | `defined` | this file | |
| `devices.newDeviceHours` / `.newDeviceMax` | 12 / 500.00 | `defined` | this file | |
| `devices.limitRaiseDelayMinimum` | 24 | `defined` | this file | Also for a wider choice of hours |
| `devices.instantOptOut` | true | `defined` | this file | |
| `sim.phoneChangeMaxLifetime` | none | `defined` | this file | |
| `sim.swapCheckRequired` / `.coolingHours` | true / 72 | `defined` | this file | |
| `ussd.channelAllowed`, `ussd.optInRequired` | false / false | `defined` | this file | |

## 9. Lending

| Key | Value | Evidence | Source and section | Remark |
|---|---|---|---|---|
| `loans.licence` | Union banks and wallet issuers | `defined` | this file | |
| `loans.keyFactsRequired` | true | `defined` | this file | |
| `loans.yearlyCostMethod` | `nominal` | `defined` | this file | Periodic rate times the periods of a year |
| `loans.yearlyCostMax` | 30% | `defined` | this file | Compared with the cost by the same method |
| `loans.reviewDays` / `.coolingOffDays` | 3 / 10 business days | `defined` | this file | |
| `loans.rateChangeNoticeDays` | 30 business days | `defined` | this file | |
| `loans.contactHours` | Monday to Friday, 08:00 to 20:00 at the place of the customer | `defined` | this file | |
| `loans.penaltyDailyMax` / `.penaltyCapMax` / `.feesMax` | 0 / 0 / 0: a loan has neither a penalty nor a fee | `defined` | this file | |

## 10. Data protection

| Key | Value | Evidence | Source and section | Remark |
|---|---|---|---|---|
| `data.law`, `data.authority` | Union Data Act; Union Data Commissioner | `defined` | this file | |
| `data.location` | `XU`, `XV` | `defined` | this file | Data may lie in either |
| `data.transferRule` | a copy in another country needs a contract and an end date, both recorded | `defined` | this file | Not forbidden, unlike in Testland |
| `incidents.dataBreachHours` | 72 | `defined` | this file | |
| `incidents.supervisorHours` | 4 | `defined` | this file | |
| `retention.transactions` / `.identity` / `.logs` / `.complaints` | 5 / 5 / 1 / 2 years | `defined` | this file | |

`incidents.steps`, all `defined`:

| Class | Receiver | Start | Deadline | Form |
|---|---|---|---|---|
| I1 | Union Supervision | classification of the incident | 4 h | first notice |
| I1 | Union Supervision | classification of the incident | 72 h | further report |
| I1 | Union Supervision | classification of the incident | 1 month | final report |
| Data incident | Union Data Commissioner | the incident was found | 72 h | notice |
| Data incident with a risk for persons | the persons concerned | the risk was established | `without_delay` | letter in the language of the person |

A month ends on the same day of the next month at the same time, or on the last day of that month if it has no such day.

## 11. Money laundering

| Key | Value | Evidence | Source and section | Remark |
|---|---|---|---|---|
| `aml.strHours` | 72 | `defined` | this file | |
| `aml.cashReportThresholdPerson` / `...Business` | 10,000.00 / 10,000.00 | `defined` | this file | Above the daily cash limit, so that only several days together reach it |
| `aml.cashReportDays` | 15 | `defined` | this file | |
| `aml.modelReviewMonths`, `aml.alertHours` | 12; high 24, medium 120, low 240 | `defined` | this file | | |
| `incidents.fraudReportHours` | 24 | `defined` | this file | |
| `reporting.calendar` | each month by the 5th business day; each quarter by the last day of the next month; receiver Union Supervision | `defined` | this file | |

## 12. Dormancy and unclaimed balances

| Key | Value | Evidence | Source and section | Remark |
|---|---|---|---|---|
| `dormancy.inactiveMonths` / `.dormantMonths` | 12 / 24 | `defined` | this file | |
| `dormancy.unclaimedYears` | 5 | `defined` | this file | Period of the law, so `fixed`: the value of the region decides, also where it is longer |
| `dormancy.transferTo` | Union Treasury | `defined` | this file | |
| `dormancy.noticeRule` | two notices, 60 and 30 days before | `defined` | this file | |
| `ages.customerMin` / `.minorProductsAllowed` | 18 / false | `defined` | this file | |
| `registers.identity` | Union register, numbers of 9 digits | `defined` | this file | |

## 13. Public holidays 2027

`holidays.list`, all with the place `customer`; for the institution those of `XU` and `XU-A` count.

| Date | Holiday | Kind | Evidence |
|---|---|---|---|
| 2027-01-01 | New Year (Friday), all of `XU` | fixed | `defined` |
| 2027-05-03 | Bond Day (Monday), all of `XU` | moved from Saturday 2027-05-01 | `defined` |
| 2027-12-27 | Lamp Day (Monday), all of `XU` | moved from Saturday 2027-12-25 | `defined` |
| 2027-02-15 | Founders' Day (Monday), `XU-A` only | fixed | `defined` |
| 2027-06-10 | Canyon Day (Thursday), `XU-B` only | fixed | `defined` |
| 2027-09-20 | Lagoon Day (Monday), `XU-C` only | fixed | `defined` |

`holidays.movingConfirmedUntil` = none: no holiday depends on a yearly decision.

## 14. Base, regions and served place

### 14.1 Base pack `XB`

The base holds the keys marked "from `XB`" above, each with the value given there, and in addition `debits.noticeDays` = 21. `XU` and `XV` both name it. It names no base itself, and it is signed and confirmed like a pack. A value that a pack holds replaces the one of the base whether it is stricter or not; the rule of the stricter value compares only two places.

### 14.2 Regions

A key that is not in this table has the value of `XU`.

| Key | `XU-A` | `XU-B` | `XU-C` | Evidence | Remark |
|---|---|---|---|---|---|
| `calendar.timeZone` | `Test/Union-A`: UTC-05:00 all year | `Test/Union-B`: standard UTC-08:00, summer UTC-07:00 | `Test/Union-C`: UTC+09:00 all year | `defined` | `XU-B` 2027: back 2027-04-04 00:00 to 2027-04-03 23:00; forward 2027-10-03 00:00 to 01:00. `XU-C` is 14 hours ahead of the institution |
| `taxes.list`: sales tax | 4% | 7.25% | 10% | `defined` | Place `seller` |
| `complaints.deadlines` | 12 | 10 | 8 | `defined` | All categories but fraud |
| `ages.customerMin` | 19 | 21 | 16 | `defined` | 16 is less strict than the 18 of the home country, so 18 holds in `XU-C` |
| `dormancy.unclaimedYears` | 3 | 7 | 10 | `defined` | |
| `dormancy.transferTo` | Treasury of A | Treasury of B | Treasury of C | `defined` | |
| `holidays.list` | 2027-02-15 | 2027-06-10 | 2027-09-20 | `defined` | Beside those of `XU` |

### 14.3 Served place `XV`

The pack `xv` names the base `XB`. A key that is neither in this table nor in the base has the same value as in `XU`, and the pack holds it itself.

| Key | Value | Evidence | Source and section | Remark |
|---|---|---|---|---|
| `languages.list`, `languages.default`, `languages.legalMinimum` | `el-x-vesper` | `defined` | this file | |
| `languages.scripts` | Greek | `defined` | this file | |
| `calendar.timeZone` | `Test/Vesper`: UTC-04:00 all year | `defined` | this file | |
| `complaints.ackHours` | 24 | `defined` | this file | |
| `complaints.deadlineUnit`, `complaints.deadlines` | calendar days; 8 for all categories, 3 for fraud | `defined` | this file | |
| `complaints.escalationBody` | Vesper Ombud | `defined` | this file | |
| `liability.reportDays` | 90 | `defined` | this file | |
| `liability.customerMax` | 0.00 for every report in time | `defined` | this file | |
| `liability.creditDays` | 5 | `defined` | this file | |
| `tricked.reportDays`, `tricked.decideDays`, `tricked.refundHours` | 395; 5; 24 | `defined` | this file | | |
| `tricked.excessMax`, `tricked.refusalReasons` | 0.00; own fraud, late report | `defined` | this file | | |
| `debits.refundDays` | 70 | `defined` | this file | Replaces the 56 of `XB` |
| `products.coolingOffDays` | 30 | `defined` | this file | |
| `loans.coolingOffDays` | 5 business days | `defined` | this file | The only point in which `XV` asks for less: the 10 of the home country hold |
| `limits.cashOutDayMax` | 1,000.00 | `defined` | this file | Place `outlet` |
| `taxes.list`: service duty | 12% of every fee, instead of 6% | `defined` | this file | Place `customer` |
| `taxes.list`: sales tax | 18% | `defined` | this file | Place `seller` |
| `taxes.documents` | none | `defined` | this file | Place `seller` |
| `texts.required` | terms, privacy notice, fee list, key facts in `el-x-vesper` | `defined` | this file | |
| `dormancy.unclaimedYears`, `dormancy.transferTo` | 15; Vesper Treasury | `defined` | this file | |
| `registers.identity` | Vesper register, two letters and 6 digits | `defined` | this file | |
| `holidays.list` | 2027-03-19 (Friday), Vesper Day, instead of those of `XU` | `defined` | this file | |

## 15. What a test cannot take from this pack

Nothing is left to be supplied: the values are complete by definition. A module that needs a new key adds it to the [README](README.md), to [Testland](xt.md) and to this file.

## 16. Tests and the peculiarity each uses

The identifiers below belong to this pack. Each test runs the normal behaviour of a module with the value named. The institution has its seat in `XU-A` and serves `XU` and `XV`; it uses the delivered settings unless a row says otherwise. Hours are those of the place named.

| Test | Peculiarity | Expected result | Modules |
|---|---|---|---|
| `XU-01` | Cash step of 5 minor units; cash limit of the place of the machine | A withdrawal of `XUS` 100.02 at a cash machine is refused and 100.00 and 100.05 are named; a transfer of `XUS` 100.02 passes. In `XUN` and `XUZ` every amount passes. The first withdrawal of the day by a customer of `XU-A`: 1,000.00 is the most in `XV`, 2,000.00 in `XU` | card, wallet, pricing |
| `XU-02` | Replacement of a currency at 1,000 to 1 | Wallets with `XUS` 12,345.00, 4.99, 5.00 and 250,000.00 become `XUN` 12.35, 0.00, 0.01 and 250.00, each once, also after an interruption. Old sum `XUS` 262,354.99, new sum `XUN` 262.36; the stated difference is `XUS` 5.01. The run begins at one moment for all: 2027-07-01 00:00 in `XU-A`, 2027-06-30 21:00 in `XU-B`, 2027-07-01 14:00 in `XU-C`. `XUZ` stays unchanged | wallet, ledger, movement |
| `XU-03` | Period of both amounts; amounts of the pack after the day | A balance of `XUS` 12,345.00 shows no second amount on 2027-03-31 and `XUN` 12.35 beside it on 2027-04-01. From 2027-07-01 `XUN` 12.35 shows `XUS` 12,350.00 beside it, and a payment in `XUS` is refused. On 2028-01-01 only `XUN` shows. On `level1`, `XUS` 10,000.00 is the largest payment on 2027-06-30 and `XUN` 10.00 on 2027-07-01; `XUN` 10.01 is refused | wallet, pricing, reach |
| `XU-04` | A customer 14 hours ahead of the institution | A customer of `XU-C` on `level1` pays twice 10,000.00 on 2027-03-09 at 15:00. On 2027-03-10 at 13:59 a payment of 10.00 is refused and 14:00 is named as the time of the reset; at 14:00 it passes with the business date 2027-03-10. In `XU-B` the reset is at 21:00, in summer time at 22:00 | pricing, ledger, reach |
| `XU-05` | Limit by night with the choice of the customer | A customer of `XU-C` has sent 900.00 since 20:00 on 2027-03-10: 200.00 more are refused, 100.00 pass. The choice of 22:00, made that day at 12:00, acts from 2027-03-11 12:00: on 2027-03-11 a payment of 1,500.00 passes at 21:00 and is refused at 22:00. Going back to 20:00 acts at once | pricing |
| `XU-06` | Clock change at midnight in one region only | In `XU-B` the night from 2027-10-02 lasts 9 hours and the night from 2027-04-03 lasts 11; each has one amount of 1,000.00. The day 2027-10-03 begins at 01:00 and no list, limit or statement shows 00:30. Nothing changes in `XU-A` and `XU-C` | pricing, report, reach |
| `XU-07` | Tax by the place of the seller, duty by the place of the customer | A sale of net `XUS` 19.99 costs 20.79 from a shop in `XU-A`, 21.44 in `XU-B`, 21.99 in `XU-C` and 23.59 in `XV`, whoever buys. The worked example of section 6 holds: 2,021.20 and 2,022.40 | pricing, merchant, business |
| `XU-08` | Deadline by region, with its holidays, and a move | Complaints received on Tuesday 2027-06-08 are due on 2027-06-24 in `XU-A`, 2027-06-23 in `XU-B` (10 June does not count), 2027-06-18 in `XU-C` and 2027-06-16 in `XV`. A customer moves from `XU-A` to `XU-C` on that day: the complaint of 8 June stays due on 24 June; one of 9 June is due on 2027-06-21 | support, config, party |
| `XU-09` | Age of the region, once weaker than that of the country | Refused and accepted ages: `XU-A` 18 and 19; `XU-B` 20 and 21; `XU-C` 17 and 18, not 16 | onboarding, config |
| `XU-10` | Unclaimed money goes to the region | A wallet last used on 2024-03-10 goes on 2027-03-10 to the Treasury of A, on 2031-03-10 to the Treasury of B, on 2034-03-10 to the Treasury of C, by the residence of its holder | wallet, account |
| `XU-11` | Base pack, one value replaced | A debit due on 2027-06-30 is announced by 2027-06-16 at the latest to a payer in `XU` and by 2027-06-09 to a payer in `XV`. `config.GetEffective` names `XU` for the 14 days, `XB` for the 21 days and for `networks.instant`. A base that names a base, or that has no valid signature, is refused at start | config, business |
| `XU-12` | Places that are not served | The registration of a person who lives in `XW` or gives the region `XU-D` is refused with `WLT-1570`. `XV` does not become active while its pack is not confirmed. A person in `XU-A` with a number +990 868 … gets the values of `XU-A` | config, onboarding, party |
| `XU-13` | Nothing is a precondition | Switching on agents, USSD, the loan kind `salary_advance`, `level0` or `level3` is refused with `WLT-1562`. No page, menu, message or list of the app and the portals mentions them. All other tests of this table pass without them | config, onboarding, reach, message |
| `XU-14` | Debit without a confirmation of the customer | A debit of `XUS` 40.00 without a mandate is executed once as `network_debit` in the class `debit`, and the message names payee, amount and the ways to block and to take back. A debit of 1,000.01 is refused (`payment.debitMax`), and so is every debit of a blocked payee. In Testland all are refused | payment, guard, message |
| `XU-15` | Right to take a debit back | A debit of Monday 2027-03-01 is given back once, without a question, until 2027-04-26; on 2027-04-27 the answer is `WLT-1872` with the offer of a dispute. In `XV` the last day is 2027-05-10. An unauthorised debit can be taken back until 2028-04-01 | payment, support |
| `XU-16` | Liability by the time of the report and the region; credit by rule | An unauthorised payment of 800.00 with its message on Tuesday 2027-06-08. Report on Friday 2027-06-11: in `XU-B` the 2nd business day, 750.00 are paid back; in `XU-A` the 3rd, 300.00; in `XV` 800.00. Report on 2027-06-08 without a decision: one `dispute_credit` of 800.00 at the end of 2027-06-22 in `XU-A` and of 2027-06-15 in `XV`. For 6,000.00 in `XU-A` staff are asked on 2027-06-18 | support, card, trust |
| `XU-17` | Codes by SMS forbidden | No sign-in, approval, enrolment or recovery offers or accepts such a code; the operator confirms the number. A pack that also forbids the last other way for one of these purposes is refused at its check | identity, config |
| `XU-18` | Instant not dearer than ordinary | Ordinary transfers cost what `fees.max` allows. A schedule with 10.00 for every `instant_out` is accepted; one with 20.00 is refused with `WLT-1210` and an example, such as 1,000.00: 20.00 against 10.00 | pricing |
| `XU-19` | Steps after an incident (`CNS-085`) | An incident classified as I1 on 2027-01-31 at 10:00 has the steps 2027-01-31 14:00, 2027-02-03 10:00 and 2027-02-28 10:00. The letter to the persons concerned is due at once | consent, watch |
| `XU-20` | Papers registered before they are handed out; residence report | An invoice of a company in `XU-B` is handed out only with number, signature and code. If the authority cannot be reached on 2027-03-01 at 09:00, then the invoice goes out marked as not yet registered and is registered once, by 2027-03-03 09:00. A company in `XV` registers nothing. The report on tax residence for 2026 is due on 2027-05-31; a customer without a declaration, and one of `XU-C` who declares `XV`, are listed for clarification | business, merchant, report |
| `XU-21` | Access for third parties by law | A licensed third party reads an account and starts a payment through the translator for Bond Open Access 1 after consent and approval of the customer. Without consent it gets nothing. The modules are the same build as for Testland, where the translator does not run | marketplace, connector |
| `XU-22` | Cooling-off for savings; stricter value of two places | A deposit of 10,000.00 opened on 2027-03-01 ends without a reason and with 10,000.00 paid back until 2027-03-15 in `XU` and until 2027-03-31 in `XV`. For a loan, a customer in `XV` has 10 business days, not 5 | savings, lending, config |
| `XU-23` | Hold after a report of fraud by a network | 3,000.00 were received and 1,200.00 are left at the report on 2027-03-01 at 09:00: at most 1,200.00 are held, and the customer is told why. Without a decision the money is free again on 2027-03-08 at 09:00 without an act of staff | transfer, message |
| `XU-24` | Payment name in a second script | The official name is 山田花子, the payment name ヤマダハナコ. The name check and the transfer carry the payment name; the receipt of the transfer shows it, the contract the official name. Without a payment name the registration is not complete | party, transfer, onboarding |
| `XU-25` | Yearly cost by the nominal method | A loan with 2.5% a month shows 30.00% with the method named and is allowed; the effective method of Testland gives 34.49%. A loan with 2.6% a month (31.20%) is refused | lending |
| `XU-26` | Holiday of one network only | A `bank_transfer_out` of Monday 2027-11-08 at 18:00 leaves with the batch of Wednesday 2027-11-10 at 10:00 and is shown as pending with this date; an `instant_out` of Tuesday 2027-11-09 arrives at once. A complaint received on 2027-11-08 in `XU-C` is due on 2027-11-18: 9 November counts | movement, settlement, support |
| `XU-27` | Languages without spaces and with stacked marks; a third language abroad | Japanese text wraps between characters without a space being added. At the largest text size no mark above a letter is cut. The name Thế, written with 3 or with 5 code points, is the same name of 3 letters. A customer in `XV` meets `el-x-vesper` first, and `XV` cannot be switched on while one of its texts is missing | reach, party, config |
