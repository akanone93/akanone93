# Markets: what other markets demand of a wallet, account and payment system

State of research: 2026-12-23. This file is not a country pack. It records demands of fifteen markets, so that the design can be checked against them. No value here may be copied into a pack without new research under [README](README.md) §4 and §5.

Evidence: `read` or `reported`, as in [README](README.md) §4. Sources are named by code in each section; their titles, addresses and reading dates are in the table under the section. "Reported" here usually means that only a search summary of the named page was seen. "Not found" means that this research did not find it, not that no rule exists.

Lines of each market: 1 payments in daily use; 2 consumer protection; 3 internal differences and time; 4 money; 5 tax and papers; 6 identity and names; 7 security and data; 8 accessibility and language.

## Kenya

1. Mobile money is the common means. M-Pesa had 40 million monthly users; merchants are paid to a Paybill or Till number. Payers' phone numbers are masked from 2026-03-24, later also for merchants and banks. No legal period for reversal found. `reported` [KE1, KE2]
2. The Financial Consumer Protection Framework of March 2026 was a draft; a National Payment System Bill 2026 was in consultation. The 2014 payment regulations still apply. Periods for unauthorised payments, loss cap and cooling-off not found. `reported` [KE3]
3. No state or provincial payment rules found. Time zone not researched.
4. Kenya shilling. Cash rounding and second currencies not found.
5. Excise duty of 15% on transfer fees, on the fee only, not on the amount. VAT from 2026-11-01 on some payment processing fees was reported both as enacted and as dropped. `reported` [KE4]
6. A national number (Maisha Namba) was not researched with success. Not found.
7. Breach notice to the Data Commissioner within 72 hours where there is a real risk of harm; a processor tells the controller within 48 hours. A deadline of the central bank for cyber incidents and a place-of-data rule for payments not found. `reported` [KE5]
8. Not found.

| Code | Title | Address | Date |
|---|---|---|---|
| KE1 | M-Pesa hits 40 million users in Kenya | https://sigma.world/news/safaricoms-m-pesa-hits-40-million-users-in-kenya/ | 2026-12-23 |
| KE2 | Safaricom to mask M-Pesa user details | https://allafrica.com/stories/202603180334.html | 2026-12-23 |
| KE3 | Consumer Protection Framework, March 2026 (draft) | https://www.centralbank.go.ke/wp-content/uploads/2026/04/Consumer-Protection-Framework-March-2026.pdf | 2026-12-23 |
| KE4 | Finance Act 2026 analysis (KPMG) | https://assets.kpmg.com/content/dam/kpmgsites/ke/pdf/thought_leaderships/tax/2026/Finance-Act-2026_KPMG-Analysis.pdf | 2026-12-23 |
| KE5 | Data Protection Act, 2019 | https://www.odpc.go.ke/wp-content/uploads/2024/02/TheDataProtectionAct__No24of2019.pdf | 2026-12-23 |

## South Africa

1. PayShap is the instant network. A payee is addressed by ShapID or account number; a request to pay has an expiry and may be declined. Debit orders and DebiCheck (mandate approved by the payer) are used. `reported` [ZA1]
2. From 2026-04-13 the payer may dispute a debit order for 60 calendar days (before: up to 365 days for some mandate types, 40 for automated EFT). Direct-marketing sales may be cancelled within five business days. `reported` [ZA2, ZA3]
3. National rules; no provincial payment rules found.
4. Rand. 10c and 20c coins stay legal tender; no legal cash rounding rule, but the tax office has a ruling on VAT for rounding differences. `reported` [ZA4]
5. Reports to the Financial Intelligence Centre go through its goAML system. Tax-residence reporting not researched. `reported` [ZA5]
6. National identity system not researched. Not found.
7. Data breach notice "as soon as reasonably possible", for every compromise, no fixed hours. Joint Standard 2 of 2024: first notice of a material cyber incident within 24 hours, update within 14 days, on a prescribed template. `reported` [ZA6]
8. Twelve official languages, one of them a sign language. A language duty for private payment firms not found. `reported` [ZA7]

| Code | Title | Address | Date |
|---|---|---|---|
| ZA1 | PayShap Request | https://www.capitecbank.co.za/personal/transact/payshap-request/ | 2026-12-23 |
| ZA2 | PASA DODE FAQ v3 | https://pasa.org.za/wp-content/uploads/2026/04/PASA_DODE_FAQ_v3.pdf | 2026-12-23 |
| ZA3 | Consumer Protection Act cooling-off (legal article) | https://www.legalwise.co.za/help-yourself/legal-articles/direct-marketing-terms-consumer-protection-act | 2026-12-23 |
| ZA4 | SARS ruling BGR 65, rounding in cash transactions | https://www.sars.gov.za/legal-intr-r-bgr-65-value-added-tax-treatment-of-rounding-difference-in-cash-transactions | 2026-12-23 |
| ZA5 | Compliance with the Financial Intelligence Centre Act | https://businesstech.co.za/news/industry-news/843785/compliance-with-the-financial-intelligence-centre-act-obligations/ | 2026-12-23 |
| ZA6 | Security requirements and breach notification (Baker McKenzie) | https://resourcehub.bakermckenzie.com/en/resources/global-data-and-cyber-handbook/emea/south-africa/topics/security-requirements-and-breach-notification | 2026-12-23 |
| ZA7 | South African Sign Language is the 12th official language | https://www.sanews.gov.za/features-south-africa/reflections-sas-12th-official-language | 2026-12-23 |

## Egypt

1. The instant network (IPN, app InstaPay) addresses by payment address (name@instapay), mobile number, wallet number, IBAN or card. Fee 0.1% of the amount with a floor and a cap of 20 pounds. Where the network PIN is entered and return codes: not found. `reported` [EG1, EG2]
2. Banks answer complaints within 15 working days and report them every quarter. For licensed payment providers the central bank's rules apply, not the general consumer law. Unauthorised payments, loss cap: not found. `reported` [EG3]
3. No internal differences found. Bank hours change in Ramadan, set each year by the central bank. `reported` [EG4]
4. Egyptian pound. Other points not found.
5. Electronic invoice for firms and, from 2025, electronic receipt to consumers, phased by decision of the tax authority. A stamp duty on transfers was not confirmed. `reported` [EG5]
6. National identity system and name form: not found. Electronic identity checks of bank customers have issued procedures (not read). `reported` [EG6]
7. Data protection law 151 of 2020, rules of 2025-11: breach notice to the data centre within 72 hours, to persons within three working days; transfer abroad needs equal protection and a licence. Data held by the central bank and most bodies it supervises is outside that law and under central bank and banking secrecy rules. `reported` [EG7]
8. A central bank directive requires accessible branches and cash machines for persons with disabilities. A legal language duty was not found. `reported` [EG8]

| Code | Title | Address | Date |
|---|---|---|---|
| EG1 | InstaPay, Bank ABC Egypt | https://www.bank-abc.com/en/CountrySites/Egypt/Ways-to-our-Bank/Pages/InstaPay.aspx | 2026-12-23 |
| EG2 | InstaPay to charge fees from April | https://arabfinance.com/News/newdetails/23841 | 2026-12-23 |
| EG3 | CBE guidelines on customer complaints (press) | https://www.dailynewsegypt.com/?p=813466 | 2026-12-23 |
| EG4 | CBE working hours for banks in Ramadan | https://english.ahram.org.eg/News/492052.aspx | 2026-12-23 |
| EG5 | Egypt: electronic receipts for B2C transactions (KPMG) | https://kpmg.com/us/en/taxnewsflash/news/2025/07/tnf-egypt-new-taxpayers-required-to-comply-with-mandate-to-issue-electronic-receipts-for-b2c-transactions.html | 2026-12-23 |
| EG6 | Procedures for electronic identification of bank customers | https://digitalpolicyalert.org/event/44693-money-laundering-and-terrorist-financing-combating-unit-issued-procedures-for-identifying-bank-customers-and-verifying-their-identities-electronically | 2026-12-23 |
| EG7 | Egypt's PDPL executive regulations (CMS) | https://cms.law/en/are/legal-updates/egypt-s-pdpl-executive-regulations-issued-one-year-compliance-countdown-begins | 2026-12-23 |
| EG8 | CBE obliges banks to improve access for people with disabilities | https://www.zawya.com/en/business/central-bank-of-egypt-oblige-banks-to-improve-access-for-people-with-disabilities-i5nfg109 | 2026-12-23 |

## Franc zone of West Africa (eight states)

1. PI-SPI, the instant network of the central bank (BCEAO), since 2025-09-30; connection is compulsory for banks, e-money and payment institutions. Address: an alias (phone number or generated address) or a QR code; transfers and requests to pay. PIN place and return codes: not found. `reported` [WA1, WA2]
2. Complaint periods, loss cap, temporary credit and cooling-off: not found.
3. One currency and central bank; eight states with their own taxes (next line). Data law is national, not researched.
4. CFA franc (XOF) for all eight states. Decimals and cash rounding: see the currency source at the end of this file.
5. Taxes on mobile money differ by state: Senegal levies 0.5% on electronic money under law 2025-17; Côte d'Ivoire taxes mainly operators' turnover. `reported` [WA3]
6. Not found.
7. A banking cybersecurity rule from January 2027: tell the banking commission and BCEAO within 10 hours of detecting a major incident; further report within 30 days. One press source only. `reported` [WA4]
8. Not found.

| Code | Title | Address | Date |
|---|---|---|---|
| WA1 | Official launch of PI-SPI (BCEAO) | https://www.bceao.int/fr/content/lancement-officiel-de-la-plateforme-interoperable-du-systeme-de-paiement-instantane-pi-spi | 2026-12-23 |
| WA2 | PI-SPI, how it works (secondary) | https://erooamba.com/posts/pi-spi-bceao-paiement-instantane-uemoa-2026 | 2026-12-23 |
| WA3 | Tax on mobile money in Senegal (press) | https://www.osiris.sn/taxe-mobile-money-au-senegal-le-gouvernement-des-fiscalistes-rate-t-il-le.html | 2026-12-23 |
| WA4 | UMOA banking cybersecurity rule enters into force (press) | https://www.osiris.sn/umoa-la-nouvelle-reglementation-sur-la-cybersecurite-bancaire-entre-en-vigueur.html | 2026-12-23 |
