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

## European Union (euro area)

1. SEPA instant credit transfer, credit transfer and direct debit; a payee is addressed by IBAN. Since 2025-10-09 the payer's provider must check the payee's name against the IBAN before the payer approves, with the answer match, close match, no match or other; instant may not cost more than an ordinary transfer. Request-to-pay rules not researched. `reported` [EU1]
2. Payment services directive (PSD2): commonly, loss cap of 50 euros and two months' notice of changes; these two were not seen in a source here. A new payment regulation and directive (PSD3) were agreed, adoption dates differ between sources. Direct debit refund periods not found. `reported` [EU2, EU3]
3. National law differs inside the area, above all in cash rounding and tax; several time zones.
4. Euro. Some states round cash to 5 cents (for example by law in Lithuania and Estonia), others do not; card and electronic amounts are not rounded. `reported` [EU4]
5. Tax on payments, fiscal receipts and tax-residence reporting not researched.
6. Member states offer a digital identity wallet from 2026-12-24. Private firms that must use strong authentication, banks among them, have to accept it on the user's request from about 2027-12-24 (date computed by sources). `reported` [EU5]
7. Two factors (strong customer authentication), with exemptions, for example contactless up to 50 euros with a counter of at most five payments or 150 euros. Data breach to the authority within 72 hours. Major IT incident (DORA): first notice within 4 hours of classing it and 24 hours of detection; further report 72 hours later. `reported` [EU6, EU7, EU8]
8. European Accessibility Act applies to payment accounts, e-money, terminals and cash machines since 2025-06-28, with transition to 2030. Language duties are national, not researched. `reported` [EU9]

| Code | Title | Address | Date |
|---|---|---|---|
| EU1 | Instant Payments Regulation (ECB) | https://www.ecb.europa.eu/paym/retail/instant_payments/html/instant_payments_regulation.fi.html | 2026-12-23 |
| EU2 | PSD3 and PSR (Norton Rose Fulbright) | https://nortonrosefulbright.com/en/insights/publications/2026/03/psd3-and-psr-from-provisional-agreement-to-2026-readiness | 2026-12-23 |
| EU3 | Directive 2015/2366, article 97 (EBA rulebook) | https://eba.europa.eu/regulation-and-policy/single-rulebook/interactive-single-rulebook/16226 | 2026-12-23 |
| EU4 | Cash rounding rules in Lithuania | https://www.vatupdate.com/2025/02/11/cash-payment-rounding-rules-in-lithuania | 2026-12-23 |
| EU5 | EUDI wallets: what relying parties must do (press) | https://securityboulevard.com/2026/12/eudi-wallets-arrive-24-december-2026-what-relying-parties-must-do-and-the-openid4vp-flow-to-build/ | 2026-12-23 |
| EU6 | Delegated Regulation 2018/389, chapter III | https://www.legislation.gov.uk/eur/2018/389/chapter/III | 2026-12-23 |
| EU7 | GDPR article 33 | https://gdpr-info.eu/art-33/ | 2026-12-23 |
| EU8 | DORA, ICT-related incidents (Austrian FMA) | https://www.fma.gv.at/en/dora-ict-related-incidents/ | 2026-12-23 |
| EU9 | European Accessibility Act and financial services (Bird & Bird) | https://www.twobirds.com/en/insights/2025/european-accessibility-act-focus-on-financial-services | 2026-12-23 |

## United Kingdom

1. Faster Payments; direct debit with a guarantee of refund. A scam victim who was tricked into paying is repaid up to GBP 85,000, the firm may keep GBP 100, cost shared by sending and receiving firms. Name checking of the payee not found in this research. `reported` [UK1, UK2]
2. Unauthorised payment refunded by the end of the next business day; report within 13 months; customer bears at most GBP 35 where a lost or stolen card was not reported. Cooling-off and notice of fee changes not found. `reported` [UK2, UK3]
3. Payment law is national; differences of the four nations not researched.
4. Pound sterling. Other points not researched.
5. Not researched.
6. Not researched.
7. From 2027-03-18 operational incidents are reported to the regulator on a set route, first report within 24 hours of a threshold being met; one source gives 4 hours for payment providers. Two factors as in the EU rules kept in UK law. `reported` [UK4, UK5]
8. Not researched.

| Code | Title | Address | Date |
|---|---|---|---|
| UK1 | APP fraud reimbursement protections (PSR) | https://www.psr.org.uk/information-for-consumers/app-fraud-reimbursement-protections | 2026-12-23 |
| UK2 | Unauthorised payments (FCA) | https://www.fca.org.uk/consumers/unauthorised-payments-account | 2026-12-23 |
| UK3 | Payment Services Regulations 2017, regulation 76 | https://www.legislation.gov.uk/uksi/2017/752/regulation/76/made | 2026-12-23 |
| UK4 | PS26/2 Operational incident and third party reporting (FCA) | https://www.fca.org.uk/publications/policy-statements/ps26-2-operational-incident-third-party-reporting | 2026-12-23 |
| UK5 | Delegated Regulation 2018/389 as kept in UK law | https://www.legislation.gov.uk/eur/2018/389/chapter/III | 2026-12-23 |

## Switzerland

1. SIC instant payments, all banks from 2026; QR-bill with structured address, mandatory from November 2026; e-bill. The LSV+ direct debit ends on 2028-09-30. Payee addressing by phone app not researched. `reported` [CH1, CH2, CH3]
2. Periods for unauthorised payments, loss cap, cooling-off: not found.
3. Cantonal differences not researched.
4. Swiss franc; QR-bills also in euros. Rounding of cash not found. `reported` [CH4]
5. Withholding tax on interest not found by this research.
6. Not researched.
7. Banks report certain cyber attacks to the supervisor (FINMA) within 24 hours, full report in 72 hours; critical operators to the national cyber centre within 24 hours since 2025-04-01. Data breach with high risk: to the data commissioner as soon as possible. `reported` [CH5]
8. Not found.

| Code | Title | Address | Date |
|---|---|---|---|
| CH1 | Payment standardisation in Switzerland (SIX) | https://www.six-group.com/en/products-services/banking-services/payment-standardization.html | 2026-12-23 |
| CH2 | Discontinuation of LSV+/BDD (SME portal of the Confederation) | https://www.kmu.admin.ch/en/discontinuation-of-the-direct-debit-procedures-lsvbdd-as-of-30-september-2028 | 2026-12-23 |
| CH3 | Consultation report SPS 2026 (SIX) | https://www.six-group.com/dam/download/banking-services/standardization/consultation/consultation-report-sps2026-en.pdf | 2026-12-23 |
| CH4 | QR-bill in euros (SIX) | https://www.six-group.com/dam/download/banking-services/standardization/qr-bill/factsheet-qr-bill-euros-large-companies-public-administration-en.pdf | 2026-12-23 |
| CH5 | Cybersecurity 2026, Switzerland (Chambers) | https://chambers.com/practice-guides/guides/cybersecurity-2026/switzerland/law-and-practice | 2026-12-23 |

## United States

1. FedNow and RTP instant networks, both with requests for payment; person-to-person apps sit in front; direct debit by the automated clearing house not researched. `reported` [US1]
2. Regulation E: loss cap USD 50 if a lost device is reported within two business days, else USD 500; unauthorised items reported within 60 days of the statement. Error: decide in 10 business days, or 45 days with a temporary credit by day 10 (USD 50 may be held back). 21 days' notice before higher fees or liability. `reported` [US2]
3. States differ: a breach notice law in every state, money transmitter licences (not researched), unclaimed property periods, cash rounding laws. Several time zones. `reported` [US3, US4, US5]
4. US dollar. The penny is no longer minted; some states let or require cash totals to be rounded to 5 cents, card amounts not; a federal law was reported as signed in November 2026 by one source. `reported` [US4]
5. Tax reporting of payments and tax residence not researched.
6. No national electronic identity found; not researched further.
7. Banks tell their federal regulator of a serious computer incident within 36 hours. State breach laws differ in data covered, time and receiver. An open-banking rule (section 1033) is blocked and being rewritten. `reported` [US3, US6, US7]
8. Accessibility and language not researched.

| Code | Title | Address | Date |
|---|---|---|---|
| US1 | FedNow Service Operating Procedures | https://www.frbservices.org/wp-content/uploads/121526-fednow-service-operating-procedures.pdf | 2026-12-23 |
| US2 | Regulation E, 12 CFR 1005.6, 1005.8, 1005.11 | https://www.ecfr.gov/current/title-12/chapter-X/part-1005/subpart-A/section-1005.11 | 2026-12-23 |
| US3 | State data breach notification laws (Foley) | https://www.foley.com/insights/publications/2026/03/state-data-breach-notification-laws/ | 2026-12-23 |
| US4 | States respond with rounding legislation (Holland & Knight) | https://www.hklaw.com/en/insights/publications/2026/08/states-respond-to-penny-pinching-with-rounding-legislation | 2026-12-23 |
| US5 | Unclaimed funds reporting, New York | https://www.osc.ny.gov/unclaimed-funds/reporters | 2026-12-23 |
| US6 | Computer-security incident notification rule | https://www.govinfo.gov/content/pkg/FR-2021-11-23/html/2021-25510.htm | 2026-12-23 |
| US7 | Section 1033 compliance date (Cozen O'Connor) | https://www.cozen.com/news-resources/publications/2026/section-1033-compliance-date-open-banking-rule-enjoined-and-under-reconsideration | 2026-12-23 |

## Canada

1. Real-Time Rail launched in November 2026, participants admitted in waves into 2027, with central fraud controls and payee confirmation. Interac e-Transfer by e-mail or phone was not researched. `reported` [CA1]
2. Debit cards: under a voluntary code no liability for losses beyond the holder's control; credit cards: at most CAD 50 by law at federally regulated firms. `reported` [CA2]
3. Provinces (notably Quebec, French contracts) not found by this research; several time zones.
4. Canadian dollar. Cash totals are rounded to 5 cents after tax (guideline, not binding); card and electronic amounts are not. `reported` [CA3]
5. Not researched.
6. Not researched.
7. A consumer-driven (open) banking law of 2026 with draft rules, run by the central bank, mostly not yet in force. Incident and breach deadlines not found. `reported` [CA4]
8. Not found.

| Code | Title | Address | Date |
|---|---|---|---|
| CA1 | Payments Canada launches instant payments system | https://www.advisor.ca/news/payments-canada-launches-long-delayed-instant-payments-system/ | 2026-12-23 |
| CA2 | Unauthorised credit and debit transactions (FCAC) | https://www.canada.ca/en/financial-consumer-agency/services/rights-responsibilities/protection-unauthorized-transactions | 2026-12-23 |
| CA3 | Phasing out the penny (Canada Revenue Agency) | https://www.canada.ca/en/revenue-agency/services/forms-publications/publications/gi-131/phasing-penny.html | 2026-12-23 |
| CA4 | Consumer-Driven Banking Regulations, draft (Canada Gazette) | https://gazette.gc.ca/rp-pr/p1/2026/2026-06-27/html/reg3-eng.html | 2026-12-23 |
