# Country pack: Ethiopia (`et`)

State of research: 2026-12-22. Every value has `verified` = `no` (see [README](README.md) §5). The sites of the National Bank of Ethiopia and of the other Ethiopian authorities could not be opened during the research. No value in this file has the evidence `read`. Values are `reported` or `assumed`. No value is ready for `live` use without the official text.

## Sources

| Code | Title (all seen through search results only) | Address |
|---|---|---|
| NBE-R | NBE news: revised directive for mobile money providers | <https://nbe.gov.et/nbe_news/the-national-bank-of-ethiopia-has-issued-a-revised-directive-for-mobile-money-providers-to-promote-safety-competition-and-innovation/> |
| PII25 | Press report on the amendment NPS/10/2025 of the Payment Instrument Issuer directive (also cited as ONPS/10/2025) | <https://addisinsight.net/2025/05/27/national-bank-of-ethiopia-issues-new-directive-to-strengthen-digital-payment-ecosystem/> |
| PII20 | Copy of the Payment Instrument Issuers Directive ONPS/01/2020 | <https://chilot.wordpress.com/2021/03/02/licensing-and-authorization-of-payment-instrument-issuers-directive-no-onps-01-2020/> |
| FCP | Reports on the Financial Consumer Protection Directive FCP/01/2020 | <https://addisfortune.news/regulator-mandates-compliant-handling-units-at-financial-institutions> |
| NBE-C | NBE page on filing a complaint | <https://nbe.gov.et/fcpe/complaint/> |
| IPS | Report on the launch of EthioPay-IPS | <https://ffnews.com/news/ethswitch-launches-national-instant-payments-unifying-ethiopias-digital-economy-on-bpc-smartvista> |
| QR | NBE presentation on the payment gateway and QR codes | <https://nbe.gov.et/wp-content/uploads/2024/04/8.Building-the-Foundation-for-Unified-Transactions-with-a-Focus-on-Enabling-Merchant-Payment-Solutions-%E2%80%93-National-Payment-Gateway-and-QR-codes.ppt_-EDPC.pdf> |
| FAY | Reports on linking accounts to Fayda | <https://capitalethiopia.com/2025/12/10/nbe-orders-financial-institutions-to-link-accounts-with-fayda-id/> |
| PDP | Summaries of the Personal Data Protection Proclamation 1321/2024 | <https://www.mondaq.com/privacy-protection/1766200/ethiopian-personal-data-protection-law-proclamation-13212024-business-compliance-guide> |
| AML | Reports on Proclamation 780/2013 as amended by 1387/2025 | <https://allafrica.com/stories/202506190025.html> |
| AML-T | Article on transaction reporting | <https://issafrica.org/enactafrica/enact-observer/keeping-an-eye-on-financial-transactions-in-ethiopia> |
| VAT | Tax alert on the VAT Proclamation 1341/2024 | <https://www.ey.com/en_gl/technical/tax-alerts/ethiopia-introduces-new-vat-proclamation-introducing-raft-of-changes> |
| VAT-B | Report on VAT on bank services | <https://apanews.net/ethiopias-main-bank-introduces-vat-on-services/> |
| UNC | Report on the directive on unclaimed liabilities (2020) | <https://capitalethiopia.com/2020/09/07/nbe-to-receive-dormant-account-liabilities/> |
| PHN | Overview of telephone numbers in Ethiopia | <https://en.wikipedia.org/wiki/Telephone_numbers_in_Ethiopia> |
| HOL | Calendar publisher, Ethiopia 2027 | <https://truecalendar.com/public-holidays/ethiopia/2027> |

## 1. Basic data

| Key | Value | Evidence | Source and section | Remark |
|---|---|---|---|---|
| `money.currencies` | ETB | `reported` | PII25 | |
| `money.decimals` | 2 | `assumed` | ISO 4217, not opened | |
| `money.cashStep` | "none" | `assumed` | none | No smallest cash amount above the minor unit is entered; to be confirmed |
| `money.replacement` | "none" | `assumed` | none | To be confirmed |
| `services.forbidden` | "none" | `assumed` | none | To be confirmed |
| `languages.list` | `am-ET`, `om-ET`, `ti-ET`, `so-ET`, `aa-ET`, `en-ET` | `assumed` | none | |
| `languages.default` | `am-ET` | `assumed` | none | |
| `languages.legalMinimum` | `am-ET`, `en-ET` | `assumed` | FCP asks for complaint handling in several languages (`reported`) | |
| `languages.scripts` | Ethiopic (`am`, `ti`); Latin (`om`, `so`, `aa`, `en`) | `assumed` | none | |
| `calendar.timeZone` | `Africa/Addis_Ababa` (UTC+3, no daylight saving) | `assumed` | none | |
| `calendar.system` | Ethiopian for display (13 months), Gregorian stored | `assumed` | none | Local clock counting from dawn is shown only as a display option |
| `calendar.weekend` | Sunday; Saturday afternoon not a business time | `assumed` | none | Banks are commonly open on Saturday; to be confirmed |
| `calendar.dayClose` | 00:00 | `assumed` | none | |
| `calendar.businessHoursCutoff` | 16:00 | `assumed` | none | |
| `phone.countryCode` | +251 | `reported` | PHN | |
| `phone.nationalLength` | 9 digits after the trunk 0 is removed | `reported` | PHN | |
| `phone.mobilePrefixes` | 9 (Ethio telecom), 7 (Safaricom Ethiopia) | `reported` | PHN | |

No region with own values and no base pack is entered (`assumed`, to be confirmed).

## 2. Regulator and licence types

| Key | Value | Evidence | Source and section | Remark |
|---|---|---|---|---|
| `licences.types` | Bank; microfinance institution; payment instrument issuer (mobile money); payment system operator | `reported` | PII25, IPS | Regulator: National Bank of Ethiopia. Other authorities: EthSwitch (switch), National ID Program, Ethiopian Communications Authority, Financial Intelligence Service, Ministry of Revenues |
| Capital of a payment instrument issuer | at least ETB 100,000,000; ownership cap of 40% for non-exempt shareholders | `reported` | PII25 | Does not apply to a bank's own wallet as far as known (`assumed`) |

## 3. Customer levels

The current directive text was not read. Level 1 values come from 2020, level 2 values from 2025, and level 3 values are a cautious default.

| Key | Value | Evidence | Source and section | Remark |
|---|---|---|---|---|
| `levels.used` | `level0`, `level1`, `level2`, `level3` | `assumed` | none | As in this section; to be confirmed |
| `levels.0.documents` | Phone number | `assumed` | none | No money |
| `levels.1.documents` | Name, date of birth, address, phone number, recent photo, introduction by an existing account holder; Fayda number | first six `reported`; Fayda `assumed` | PII20 | The introduction rule may no longer apply |
| `levels.2.documents` | Level 1 data and a verified Fayda identity | `assumed` | FAY | |
| `levels.3.documents` | Level 2 data, proof of income or business | `assumed` | none | |
| `levels.<n>.checks` | Fayda verification for every account; existing accounts linked by 2026-12-31 | `reported` | FAY | Another report gives 2026-03-30; persons abroad from 2026-12-31. Deadlines differ between reports |
| `limits.level0.balanceMax` / `.dayMax` / `.monthMax` / `.p2pDayMax` / `.merchantDayMax` | ETB 0 each | `assumed` | none | No money at this level; to be confirmed |
| `limits.level1.balanceMax` / `.dayMax` / `.monthMax` | ETB 5,000 / 1,000 / 10,000 | `reported` | PII20 | Old values; later revisions are likely higher. Kept as cautious values |
| `limits.level1.p2pDayMax` / `.merchantDayMax` | ETB 1,000 / 1,000 | `assumed` | none | Equal to the day limit of the level; to be confirmed |
| `limits.level2.balanceMax` / `.dayMax` | ETB 150,000 / 300,000 | `reported` | PII25 | From 2025-05-12. NBE-R, undated, gives 75,000 and 150,000, probably the earlier revision |
| `limits.level2.p2pDayMax` | ETB 75,000 | `reported` | PII25 | |
| `limits.level2.merchantDayMax` | ETB 250,000 | `reported` | PII25 | |
| Exempt from the balance and day limits | utility, tax, airline ticket, fuel and bulk payments | `reported` | NBE-R | |
| `limits.level3.balanceMax` / `.dayMax` / `.p2pDayMax` / `.merchantDayMax` | ETB 150,000 / 300,000 / 75,000 / 250,000 | `assumed` | none | Set equal to level 2. The 2020 values for level 3 (30,000 and 8,000) are lower than current level 2 |
| `limits.level<n>.paymentMax` | the day limit of the level | `assumed` | none | |
| `limits.level<n>.monthMax` (2 and 3) | none | `assumed` | none | |
| `limits.cashInDayMax`, `.cashOutDayMax`, `.cashInWeekMax`, `.cashOutWeekMax`, `.billDayMax`, `.billWeekMax` | none beyond the level limits | `assumed` | none | |
| `limits.contactlessPaymentMax` / `.contactlessDayMax` / `.ussdDayMax` | ETB 1,000 / 5,000 / 10,000 | `assumed` | none | |
| `limits.windows` | "none" | `assumed` | none | To be confirmed |

## 4. Agents

The agent rules of the National Bank were not found.

| Key | Value | Evidence | Source and section | Remark |
|---|---|---|---|---|
| `agents.exclusive` | false | `assumed` | none | The institution may require exclusivity |
| `agents.locationBound` | true | `assumed` | none | |
| `agents.approvalForMove`, `agents.moveNoticeDays` | true; 30 | `assumed` | none | |
| `agents.minAge` | 18 | `assumed` | none | |
| `agents.cashOutDayMax` / `.cashInDayMax` | ETB 100,000 / 100,000 | `assumed` | none | |
| `agents.records` | every transaction, identity check and complaint, 10 years | `assumed` | none | |
| `agents.settlement` | real time from prepaid float | `assumed` | none | |
| `agents.publication` | agent list and fee list shown at the outlet and in the application | `assumed` | none | |

## 5. Payment networks and standards

| Key | Value | Evidence | Source and section | Remark |
|---|---|---|---|---|
| `networks.instant` | EthioPay-IPS | `reported` | IPS | Launched 2026-02-15 |
| `networks.switch` | EthSwitch (national switch) | `reported` | IPS, PII25 | Wallet-to-wallet interoperability through the switch is required of mobile money operators |
| `networks.qrStandard` | EthioQR | `reported` | QR | |
| `networks.identityLookup` | Fayda number or alias in the switch | `reported` | QR | |
| `networks.batchTimes` | none | `assumed` | none | The central bank batch and real-time gross systems are not used by the wallet |
| `networks.holidays` | "none" | `assumed` | none | To be confirmed |
| `names.paymentScript` | "none" | `assumed` | none | To be confirmed |
| `recalls.holdDays` | 0 | `assumed` | none | Cautious value: money is not held back without a known rule; to be confirmed |
| `networks.fraudRegister` | "none" | `assumed` | none | To be confirmed |
| `transfers.partyData`, `transfers.partyDataMissing` | name and account of both, address or identity number of the payer; hold | `assumed` | none | Follows the present Recommendation 16; to be confirmed |
| `safeguarding.packHours`, `safeguarding.bankShareMax`, `safeguarding.insurerFile` | 48; "none"; "none" | `assumed` | none | To be confirmed |
| `access.standard`, `access.required` | "none"; false | `assumed` | none | To be confirmed |

## 6. Fees, taxes and duties

| Key | Value | Evidence | Source and section | Remark |
|---|---|---|---|---|
| `fees.max` | none found | `assumed` | none | The institution's published fees apply |
| `fees.freeServices` | none found | `assumed` | none | |
| `fees.notAbove` | "none" | `assumed` | none | To be confirmed |
| `fees.yearlyStatement` | false | `assumed` | none | To be confirmed |
| `fees.increaseNoticeDays` | 30 | `assumed` | none | |
| `taxes.list`: VAT | 15% on service charges, commissions and fees | `reported` | VAT, VAT-B | Banks report collecting it from 2024-10-01. The proclamation is also reported to exempt "financial services"; the scope is disputed |
| `taxes.list`: stamp duty, excise, levy on transfers | none | `assumed` | none | Not found |
| `taxes.list`: withholding tax on commission | to be supplied | `assumed` | none | A placeholder rate of 0% with the line kept |
| `taxes.documents` | "none" | `assumed` | none | To be confirmed |
| `taxes.residenceReports` | "none" | `assumed` | none | To be confirmed |

## 7. Customer protection

| Key | Value | Evidence | Source and section | Remark |
|---|---|---|---|---|
| `complaints.ackHours` | 24, with a tracking number | tracking number `reported`; 24 hours `assumed` | FCP | |
| `complaints.deadlineUnit` | business days | `reported` | FCP, NBE-C | |
| `complaints.deadlines` | 10 for all categories | `reported` | FCP | |
| `complaints.escalationBody` | National Bank of Ethiopia, if not resolved within 10 business days; with the final written answer of the provider | `reported` | NBE-C | |
| `complaints.refundDays` | 2 after a refund is decided | `assumed` | none | |
| `complaints.reversalHours` | 24 | `assumed` | none | |
| `complaints.fraudNotifyMinutes` | 30 | `assumed` | none | A directive on push payment fraud is reported as planned |
| `liability.reportDays`, `liability.customerMax`, `liability.creditDays`, `liability.creditMax` | "none" | `assumed` | none | Without a value, no credit follows by rule and staff decide; to be confirmed |
| `tricked.refund` | false | `assumed` | none | A directive on push payment fraud is reported as planned |
| `tricked.reportDays`, `tricked.decideDays`, `tricked.refundHours`, `tricked.refundMax`, `tricked.excessMax`, `tricked.receiverShare`, `tricked.refusalReasons` | "none" | `assumed` | none | Without effect while the refund is off; to be confirmed |
| `debits.allowed`, `debits.withoutConfirmation` | false; false | `assumed` | none | Cautious value: the function is off; to be confirmed |
| `debits.refundDays`, `debits.unauthorisedMonths`, `debits.noticeDays` | "none" | `assumed` | none | Without effect while debits are off; to be confirmed |
| `products.coolingOffDays` | "none" | `assumed` | none | To be confirmed |
| `accounts.closureNotice` | 180 days | `assumed` | none | The longest notice until the rule is confirmed |
| `levels.<n>.bankData` | "none" | `assumed` | none | No customer of a bank is linked until the supervisor has confirmed it |
| `disclosure.required` | terms, all charges, fraud risks and the customer's duties | fraud risks `reported`; rest `assumed` | FCP 5.1.7, 5.2.8 (as cited in search) | |
| `notices.customerChangeDays` | 30 | `assumed` | none | |

## 8. Authentication, device, SIM and USSD

| Key | Value | Evidence | Source and section | Remark |
|---|---|---|---|---|
| `authentication.pinRequired` | true | `assumed` | none | |
| `authentication.secondFactorAbove` | ETB 0: two factors for every payment | two factors `reported`; scope `assumed` | PII25 | |
| `authentication.liveCheck` | remote opening and recovery | `assumed` | none | |
| `authentication.factorsForbidden` | "none" | `assumed` | none | To be confirmed |
| Identity check on wallet-to-bank transfer | real-time check of the holder's identity data | `reported` | PII25 | |
| `devices.maxActive` | 1 | `assumed` | none | |
| `devices.newDeviceHours` / `.newDeviceMax` | 24 / ETB 5,000 | `assumed` | none | |
| `devices.limitRaiseDelayMinimum` | 4 | `assumed` | none | |
| `devices.instantOptOut` | false | `assumed` | none | |
| `sim.phoneChangeMaxLifetime` | none | `assumed` | none | |
| `sim.swapCheckRequired` / `.coolingHours` | true / 24 | `assumed` | none | |
| `ussd.channelAllowed`, `ussd.optInRequired` | true / true | `assumed` | none | USSD use is common; no rule found |

## 9. Lending

| Key | Value | Evidence | Source and section | Remark |
|---|---|---|---|---|
| `loans.licence` | Lending by a bank or a licensed institution; a licence for digital credit providers is reported as a draft | `reported` | <https://www.thereporterethiopia.com/28028/> | |
| `loans.keyFactsRequired` | true | `assumed` | none | |
| `loans.yearlyCostMethod` | `effective` | `assumed` | none | Shows the higher cost of the two methods; to be confirmed |
| `loans.yearlyCostMax` | "none" | `assumed` | none | To be confirmed |
| `loans.reviewDays` / `.coolingOffDays` | 2 / 3 | `assumed` | none | |
| `loans.rateChangeNoticeDays` | 30 | `assumed` | none | Interest rate directives of 2026 exist and were not read |
| `loans.contactHours` | 08:00 to 18:00 | `assumed` | none | |
| `loans.penaltyDailyMax` / `.penaltyCapMax` / `.feesMax` | 0 / 0 / 0 | `assumed` | none | No penalty and no fee until the rule is confirmed |

## 10. Data protection

| Key | Value | Evidence | Source and section | Remark |
|---|---|---|---|---|
| `data.law`, `data.authority` | Personal Data Protection Proclamation 1321/2024; Ethiopian Communications Authority | `reported` | PDP | Published 2024-07-24 |
| `incidents.dataBreachHours` | 72 | `reported` | PDP | From a secondary page only |
| `incidents.supervisorHours` | 24 | `assumed` | none | |
| `incidents.steps` | "none" | `assumed` | none | Only the hours above; to be confirmed |
| `data.location` | Personal data collected in Ethiopia is stored on servers in Ethiopia | `reported` | PDP | Rules for sensitive and critical data not confirmed |
| `data.transferRule` | no transfer abroad without a basis in the proclamation and, where needed, approval | `assumed` | PDP | |
| `retention.transactions` / `.identity` / `.logs` / `.complaints` | 10 / 10 / 10 / 10 years | `assumed` | AML, PDP | No period was found |

## 11. Money laundering

| Key | Value | Evidence | Source and section | Remark |
|---|---|---|---|---|
| Law | Proclamation 780/2013 amended by 1387/2025; Financial Intelligence Service | `reported` | AML | |
| `aml.strHours` | 24 | `assumed` | none | |
| `aml.cashReportThresholdPerson` / `...Business` | ETB 300,000 / 300,000 | `assumed` | AML-T mentions 300,000 birr, without a legal source | |
| `aml.cashReportDays` | 3 business days | `assumed` | none | |
| `aml.modelReviewMonths`, `aml.alertHours` | 12; high 24, medium 72, low 240 | `assumed` | none | To be confirmed |
| Freeze power | the Financial Intelligence Service can freeze suspicious transactions for up to 7 days | `reported` | AML | |
| `reporting.calendar` | to be supplied | `assumed` | none | Only the reports above are planned |

## 12. Dormancy and unclaimed balances

| Key | Value | Evidence | Source and section | Remark |
|---|---|---|---|---|
| `dormancy.inactiveMonths` / `.dormantMonths` | 6 / 12 | `assumed` | none | |
| `dormancy.unclaimedYears` | 15 | `reported` | UNC | |
| `dormancy.transferTo` | National Bank of Ethiopia, from ETB 5 | `reported` | UNC | |
| `dormancy.noticeRule` | notice within one year of becoming unclaimed; transfer 90 days after the last notice; interest capitalised for the first 15 years | `reported` | UNC | The directive rests on the banking proclamation of 2008; a later proclamation 1360/2025 exists, so it may be replaced |

## 13. Public holidays 2027

`holidays.list`. All entries are `reported` from HOL or a similar calendar unless marked. Moving holidays are confirmed every year.

| Date | Holiday | Kind | Evidence |
|---|---|---|---|
| 2027-01-07 | Genna (Christmas) | fixed | `reported` |
| 2027-01-19 | Timkat (Epiphany) | fixed in the Ethiopian calendar | `reported` |
| 2027-03-02 | Adwa Victory Day | fixed | `reported` |
| 2027-03-10 | Eid al-Fitr | moving, tentative | `reported` |
| 2027-04-30 | Siklet (Good Friday) | moving | `reported` |
| 2027-05-01 | Labour Day | fixed | `assumed` |
| 2027-05-02 | Fasika (Easter) | moving | `reported` |
| 2027-05-05 | Patriots' Victory Day | fixed | `assumed` |
| 2027-05-17 | Eid al-Adha (Arafa) | moving, tentative | `reported` |
| 2027-05-28 | Downfall of the Derg | fixed | `assumed`; whether it is still a holiday is to be confirmed |
| 2027-08-15 | Mawlid | moving, tentative | `reported`; sources differ |
| 2027-09-12 | Enkutatash (New Year) | fixed in the Ethiopian calendar | `reported` |
| 2027-09-28 | Meskel | fixed in the Ethiopian calendar | `reported` |

`holidays.movingConfirmedUntil` = none.

Identity registers (`registers.identity`):

| Register | Operator | Format | Use | Evidence |
|---|---|---|---|---|
| Fayda | National ID Program | 12-digit number; 16-digit alias | Onboarding, account linking, look-up | Use `reported` (FAY, QR); format `assumed` |

Other keys: `ages.customerMin` = 18 and `ages.minorProductsAllowed` = false (`assumed`); `texts.required` = terms and conditions, privacy notice with consent, fee list, key facts for loans, in `am-ET` and `en-ET` (`assumed`); `levels.<n>.name` = institution's choice; `incidents.fraudReportHours` = 24 (`assumed`).

## 14. What could not be found, and what the compliance officer must supply

1. The current Payment Instrument Issuer directive with all amendments: documents and limits of every level, agent rules and exemptions.
2. The text of the Financial Consumer Protection Directive: deadlines, refunds, notices, languages.
3. The directive on agent banking or mobile money agents.
4. Rules on authentication, devices, SIM change and USSD.
5. Fee caps, and every tax and duty on transfers and services, including the treatment of financial services under VAT and withholding tax on commission.
6. Money laundering deadlines, thresholds and retention periods.
7. The data protection proclamation: breach notice, location, transfers.
8. The rules on unclaimed balances in force.
9. The Fayda linking deadline and the number formats.
10. Official holidays and banking hours for 2027.
11. Rules for digital lending.
