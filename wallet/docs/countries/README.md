# Country packs

## 1. What a country pack is

A country pack is the set of values that the law, the regulator and the market of one country fix for the wallet. No country rule is written in code. The same programme runs in every country; only the pack differs. A bank that enters a new country adds a pack and changes no module.

| File | Content |
|---|---|
| [et.md](et.md) | Ethiopia: values, sources and evidence |
| [ng.md](ng.md) | Nigeria: values, sources and evidence |
| [xt.md](xt.md) | Testland: a fictional country used only by tests |

The delivered machine form of a pack is `wallet/countries/<code>/pack.json`, where `<code>` is the lower-case country code of ISO 3166-1 alpha-2 (`xt` is a user-assigned code). The Markdown files of this folder record where each value comes from. They are not read by the programme.

## 2. Levels of values and inheritance

Values are resolved in this order: country, institution, product, customer.

| Level | Source | Rule |
|---|---|---|
| Country | The pack | The outer bound. No lower level may be less strict. |
| Institution | Settings of the institution | May be stricter. May choose freely only where the pack gives a range or no rule. |
| Product | Settings of a product | May be stricter than the institution. |
| Customer | Own choices, for example own limits | May only be stricter, and only for the keys marked "customer". |

Each key has a direction that defines "stricter":

| Direction | Meaning of stricter |
|---|---|
| `max` | A lower level may only lower the number (limits, fees, deadlines for answering). |
| `min` | A lower level may only raise the number (retention, notice periods, ages, waiting times). |
| `set` | A lower level may only remove permitted items or add required items; the group table says which. |
| `fixed` | A lower level cannot change the value. |

A temporary limit granted by staff stays within the country value (`PRL-043`). The pricing module refuses a configuration that is less strict than the pack (`PRL-031`, `PRL-008`).

## 3. File format of `pack.json`

```json
{
  "country": "NG",
  "packVersion": "2027.1",
  "groups": {
    "limits": [
      {
        "key": "limits.level1.balanceMax",
        "value": "30000000",
        "unit": "minor:NGN",
        "direction": "max",
        "evidence": "read",
        "source": {
          "title": "Framework and Guidelines on Mobile Money Services in Nigeria, July 2021",
          "section": "16.0 ii",
          "address": "https://www.cbn.gov.ng/Out/2021/CCD/Framework%20and%20Guidelines%20on%20Mobile%20Money%20Services%20in%20Nigeria%20-%20July%202021.pdf"
        },
        "appliesFrom": "2021-07-09",
        "readOn": "2026-12-22",
        "verified": "no",
        "verifiedBy": null,
        "verifiedOn": null
      }
    ]
  }
}
```

| Field | Rule |
|---|---|
| `key` | One of the keys of section 6 |
| `value` | String, number, boolean, list or object, as the unit requires. Money is a string of minor units. `"none"` states that no rule exists; `null` is not allowed. |
| `unit` | `minor:<currency>`, `count`, `percent`, `hour`, `day`, `businessDay`, `month`, `year`, `date`, `time`, `code`, `text`, `bool`, `list` |
| `direction` | As in section 2 |
| `evidence` | As in section 4 |
| `source` | `title`, `section`, `address` |
| `appliesFrom` | Date from which the rule applies, where known |
| `readOn` | Date on which the source was opened or seen |
| `verified`, `verifiedBy`, `verifiedOn` | Confirmation by the compliance officer of the institution |

A pack **MUST** contain every key of section 6. A missing key is a fault of the pack and stops activation.

## 4. Evidence classes

| Class | Meaning |
|---|---|
| `read` | The text of the regulator was opened and read on the date stated. This does not show that no later text has changed it. |
| `reported` | Seen in a search result or a secondary source. The text of the regulator was not read. |
| `assumed` | Chosen as a cautious default. No source was found, or the source found does not settle the point. |
| `defined` | Set by the project for the fictional test country. Not a statement about any real rule. |

## 5. Confirmation and change

1. Every value of a real country **MUST** be confirmed by the compliance officer of the institution before it is used in the `live` environment. This applies to all evidence classes, including `read`.
2. Until then `verified` is `no`. Activation in `live` of a pack with any value at `no` is refused. Test and pilot environments may use it.
3. Confirmation records the officer's account, the date and, where the value was corrected, the source used.
4. A change of a pack is a new pack version. It is prepared in the repository with source and evidence, reviewed by a second person, and activated through configuration with a start date. A value that changes returns to `verified` = `no`.
5. A rule with a future start date is entered with `appliesFrom` and takes effect on that date.
6. A change never alters past movements. Quotes keep the versions with which they were made.
7. The packs are reviewed at least every quarter and whenever a regulator issues a circular that touches a key.

## 6. Groups and keys

`<n>` stands for `0` to `3`, the customer levels `level0` to `level3`. "Cust." in the direction column marks keys that a customer may make stricter.

| Group and keys | Unit | Direction | Used by |
|---|---|---|---|
| `money.currencies`, `money.decimals` | list, count | `fixed` | config, ledger, pricing |
| `languages.list`, `languages.default`, `languages.legalMinimum` | list, code, list | `set` (may add) | config, reach, message |
| `languages.scripts` | list | `fixed` | reach |
| `calendar.timeZone`, `calendar.system`, `calendar.weekend` | code, code, list | `fixed` | config, report |
| `calendar.dayClose` | time | `fixed` where the law sets it, else institution | ledger, settlement |
| `calendar.businessHoursCutoff` | time | `max` | movement, settlement, support |
| `holidays.list`, `holidays.movingConfirmedUntil` | list, date | `set` (may add) | config, movement, settlement |
| `phone.countryCode`, `phone.nationalLength`, `phone.mobilePrefixes` | code, list, list | `fixed` | party, identity, transfer |
| `licences.types` | list | `fixed` | config, ops |
| `levels.<n>.documents`, `levels.<n>.checks` | list | `set` (may add) | onboarding, party |
| `levels.<n>.name` | text | free | onboarding, message |
| `limits.level<n>.balanceMax`, `.dayMax`, `.monthMax`, `.paymentMax`, `.p2pDayMax`, `.merchantDayMax` | minor | `max`, Cust. | pricing |
| `limits.cashInDayMax`, `.cashOutDayMax`, `.cashInWeekMax`, `.cashOutWeekMax`, `.billDayMax`, `.billWeekMax` | minor | `max`, Cust. | pricing, agent |
| `limits.contactlessPaymentMax`, `.contactlessDayMax`, `.ussdDayMax` | minor | `max`, Cust. | pricing, card, reach |
| `agents.exclusive`, `agents.locationBound`, `agents.approvalForMove` | bool | `fixed` when true | agent |
| `agents.minAge`, `agents.moveNoticeDays` | year, day | `min` | agent |
| `agents.cashOutDayMax`, `agents.cashInDayMax` | minor | `max` | agent, pricing |
| `agents.records`, `agents.settlement`, `agents.publication` | list, text, text | `set` (may add) | agent, settlement, report |
| `networks.instant`, `networks.switch`, `networks.qrStandard`, `networks.identityLookup` | code | `fixed` | connector, transfer, merchant |
| `networks.batchTimes` | list | `fixed` | settlement |
| `fees.max` (list by movement type and band), `fees.freeServices` | list | `max`, `set` (may add) | pricing |
| `fees.increaseNoticeDays` | day | `min` | pricing, message |
| `taxes.list` (name, base, rate or amount, threshold, payer, account) | list | `fixed` | pricing, ledger, report |
| `complaints.ackHours`, `complaints.deadlines` (by category), `complaints.deadlineUnit` | hour, list, code | `max`, `max`, `fixed` | support |
| `complaints.refundDays`, `complaints.reversalHours`, `complaints.fraudNotifyMinutes`, `complaints.escalationBody` | businessDay, hour, count, text | `max` (body `fixed`) | support, movement, trust |
| `disclosure.required` | list | `set` (may add) | message, config, lending |
| `texts.required` (terms, privacy notice, key facts, fee list, with languages) | list | `set` (may add) | consent, reach |
| `authentication.pinRequired`, `.secondFactorAbove`, `.liveCheck` | bool, minor, list | `fixed` when true; amount `max` | identity |
| `devices.maxActive`, `.newDeviceHours`, `.newDeviceMax`, `.limitRaiseDelayMinimum`, `.instantOptOut` | count, hour, minor, hour, bool | `max`, `min`, `max`, `min`, `fixed` when true | identity, pricing |
| `sim.phoneChangeMaxLifetime`, `sim.swapCheckRequired`, `sim.coolingHours` | count, bool, hour | `max`, `fixed` when true, `min` | identity, party, risk |
| `ussd.channelAllowed`, `ussd.optInRequired` | bool | `fixed` | reach |
| `loans.coolingOffDays`, `.reviewDays`, `.keyFactsRequired`, `.rateChangeNoticeDays`, `.licence`, `.contactHours` | businessDay, day, bool, businessDay, text, list | `min`, `min`, `fixed`, `min`, `fixed`, `max` | lending |
| `data.location`, `data.transferRule`, `data.law`, `data.authority` | code, text, text, text | `fixed` | consent, ops, configuration (bounds of the residency table) |
| `incidents.dataBreachHours`, `incidents.supervisorHours`, `incidents.fraudReportHours` | hour | `max` | consent, risk, ops, watch |
| `retention.transactions`, `.identity`, `.logs`, `.complaints` | year | `min` | consent, ledger |
| `aml.strHours`, `aml.cashReportThresholdPerson`, `aml.cashReportThresholdBusiness`, `aml.cashReportDays` | hour, minor, minor, day | `max` | risk, report |
| `dormancy.inactiveMonths`, `.dormantMonths`, `.unclaimedYears`, `.transferTo`, `.noticeRule` | month, month, year, text, text | `max` (periods of the law are `fixed`) | wallet, account |
| `reporting.calendar` (report, period, due day, receiver) | list | `set` (may add) | report |
| `registers.identity` (name, operator, number format, use) | list | `fixed` | onboarding, connector |
| `ages.customerMin`, `ages.minorProductsAllowed` | year, bool | `min`, `fixed` when false | onboarding |
| `notices.customerChangeDays` | day | `min` | message |

## 7. Differences that show that rules are configuration

The table compares values of the two packs. The evidence of each value is in the country file; several Ethiopian values are only `reported` or `assumed`.

| No. | Subject | Ethiopia | Nigeria |
|---|---|---|---|
| 1 | Currency | ETB | NGN |
| 2 | Calendar shown to customers | Ethiopian calendar with 13 months, beside the Gregorian | Gregorian |
| 3 | Time zone | UTC+3 | UTC+1 |
| 4 | Script of the main national language | Ethiopic | Latin |
| 5 | Level 2 balance limit | ETB 150,000 (`reported`) | NGN 500,000 |
| 6 | Cash limits of customers at agents | none found (`assumed`) | NGN 100,000 a day, 500,000 a week |
| 7 | Exclusivity of agents | no rule found (`assumed`) | exclusive to one principal |
| 8 | Charge on a transfer above a threshold | no such duty found (`assumed`) | NGN 50 stamp duty from NGN 10,000 (`reported`) |
| 9 | VAT on service fees | 15% (`reported`) | 7.5% (`reported`) |
| 10 | Complaint deadline | 10 business days (`reported`) | by category, 1 to 60 working days; 7 working days for agency complaints |
| 11 | Identity number | Fayda | BVN and NIN |
| 12 | Limit on a new device | none found (`assumed`) | at most NGN 20,000 in the first 24 hours |
| 13 | Active devices per customer | no rule found (`assumed`) | one |
| 14 | Data location | in Ethiopia (`reported`) | payment transaction data in Nigeria from 2027-01-01 |
| 15 | Unclaimed balances | after 15 years, to the central bank (`reported`) | after 10 years, to a trust fund pool account at the central bank |
| 16 | Public holidays | Genna, Timkat, Meskel and others | Democracy Day, Independence Day and others |
