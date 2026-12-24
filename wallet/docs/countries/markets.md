# Markets: what other markets demand of a wallet, account and payment system

State of research: 2026-12-23. This file is not a country pack. It records demands of fifteen markets, so that the design can be checked against them. No value here may be copied into a pack without new research under [README](README.md) §4 and §5.

Evidence classes as in [README](README.md) §4. Sources are named by code in each section; their titles, addresses and reading dates are in the table under the section. Official hosts could not be opened from the research machine, so every line is `reported`: only a search summary of the named page was seen. "Not found" means that this research did not find it, not that no rule exists.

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
4. CFA franc (XOF) for all eight states. Decimals and cash rounding not confirmed by a source here.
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
2. A new payment regulation and a third payment services directive (PSD3) were agreed; adoption dates differ between sources. Loss cap, notice of changes and direct debit refund periods not found. `reported` [EU2]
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
3. States differ: a breach notice law in every state, unclaimed property periods, cash rounding laws; state licences not researched. Eleven time zones counting territories. `reported` [US3, US4, US5, US8]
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
| US8 | List of time zones by country | https://en.wikipedia.org/wiki/List_of_time_zones_by_country | 2026-12-23 |

## Canada

1. Real-Time Rail launched in November 2026, participants admitted in waves into 2027, with central fraud controls and payee confirmation. Interac e-Transfer by e-mail or phone was not researched. `reported` [CA1]
2. Debit cards: under a voluntary code no liability for losses beyond the holder's control; credit cards: at most CAD 50 by law at federally regulated firms. `reported` [CA2]
3. Provincial rules (for example on French in Quebec) not found. Six time zones. `reported` [CA5]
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
| CA5 | List of time zones by country | https://en.wikipedia.org/wiki/List_of_time_zones_by_country | 2026-12-23 |

## Brazil

1. Pix, the instant network, with payee keys and Pix Saque and Pix Troco (cash at merchants). Between persons the default limit at night (20:00 to 06:00) is BRL 1,000; a customer's raise takes 24 to 48 hours, a cut is immediate. After fraud, a special return mechanism (MED 2.0, compulsory in 2026) traces and blocks money through several accounts. `reported` [BR1, BR2]
2. Period to contest under the return mechanism reported as 80 days (one source). Loss cap and cooling-off not researched with success. `reported` [BR2]
3. National payment rules; four time zones. `reported` [BR5]
4. Real. Other points not found.
5. Tax on financial operations and fiscal receipt not researched.
6. Not researched.
7. Data breach to the authority and to persons within three business days (six for small controllers) where the risk is significant. Open Finance run by the central bank, with specific consent for each partner since a rule of 2026. `reported` [BR3, BR4]
8. Not researched.

| Code | Title | Address | Date |
|---|---|---|---|
| BR1 | Pix night limit (Tecnoblog) | https://tecnoblog.net/noticias/banco-central-muda-faixa-horario-periodo-noturno-transfererencias-pix/ | 2026-12-23 |
| BR2 | MED 2.0 (PagBrasil and press) | https://www.pagbrasil.com/blog/pix/med-2-0/ | 2026-12-23 |
| BR3 | ANPD Resolution CD/ANPD 15/2024 | https://machadomeyer.com.br/images/RESOLUCAO_CD_ANPD_N_15_DE_24_DE_ABRIL_DE_2024_eng.pdf | 2026-12-23 |
| BR4 | Open Finance partner consent rules (press) | https://www.riotimesonline.com/brazil-open-finance-partner-consent-rules-22-october-2026/ | 2026-12-23 |
| BR5 | List of time zones by country | https://en.wikipedia.org/wiki/List_of_time_zones_by_country | 2026-12-23 |

## Mexico

1. SPEI instant transfers, CoDi (QR code) and DiMo (phone number) on top; the central bank ordered one common way for app transfers by 2026-12-14. `reported` [MX1, MX2]
2. A card charge not recognised is credited by the second banking business day where reported within the set time, and may be reversed if the customer is shown to have authorised it; 90 days to claim; no answer in 45 days decides for the customer. `reported` [MX3]
3. Four time zones. State payment rules not found. `reported` [MX4]
4. Peso. Other points not found.
5. Electronic invoice and tax on cash deposits not researched with success.
6. Not researched.
7. Data location, cyber deadlines and privacy law of 2025 not researched with success.
8. Not researched.

| Code | Title | Address | Date |
|---|---|---|---|
| MX1 | SPEI and cards (press) | https://idconline.mx/finanzas/2026/08/14/spei-cerca-de-superar-a-las-tarjetas-como-medio-de-pago-digital-en-mexico-durante-2026 | 2026-12-23 |
| MX2 | Banxico app transfer rules (press) | https://www.riotimesonline.com/banxico-app-transfer-rules-banks-december-deadline-2026/ | 2026-12-23 |
| MX3 | Charges not recognised, CONDUSEF (press) | https://www.elimparcial.com/dinero/2026/08/05/condusef-establece-que-los-bancos-deben-devolver-el-dinero-de-un-cargo-no-reconocido-en-dos-dias-habiles-si-el-reclamo-se-hace-en-48-horas-aunque-existe-un-plazo-de-90-dias-para-solicitar-la-aclaracion/ | 2026-12-23 |
| MX4 | List of time zones by country | https://en.wikipedia.org/wiki/List_of_time_zones_by_country | 2026-12-23 |

## Argentina

1. Transferencias 3.0: instant transfers between bank accounts and virtual accounts within 15 seconds, interoperable QR codes. From 2026-08-31 collection of loan instalments only by a dedicated mode (Cobro con Transferencia). Alias and account number formats not researched. `reported` [AR1, AR2]
2. Central bank rules on the protection of users of financial services exist; their periods were not seen. `reported` [AR3]
3. Provincial turnover-tax withholding on wallets: not found by this research.
4. Peso. Use of dollar accounts not researched with a source.
5. Tax on debits and credits and electronic invoice: not found.
6. Not researched.
7. Not researched.
8. Not researched.

| Code | Title | Address | Date |
|---|---|---|---|
| AR1 | Transferencias 3.0 (BCRA) | https://www.bcra.gob.ar/transferencias-3-0/ | 2026-12-23 |
| AR2 | Cobro con Transferencia (BCRA) | https://www.bcra.gob.ar/noticias/cobro-cuotas-con-transferencia-cct/ | 2026-12-23 |
| AR3 | Rules on protection of users, consolidated (BCRA) | https://www.bcra.gob.ar/archivos/Pdfs/Texord/t-pusf.pdf | 2026-12-23 |

## India

1. UPI is the instant network. Since 2025-10-01 a person cannot send a collect request to a person; merchants still can. Recurring payments follow an e-mandate framework of 2026 for cards, stored value and UPI. Where the PIN is entered and automatic reversal periods: not found. `reported` [IN1, IN2]
2. The central bank changed its rules on unauthorised electronic transactions, with compensation for small fraud, from 2027-01-01; the liability tiers were not seen. `reported` [IN3]
3. State rules not researched.
4. Rupee. Other points not researched.
5. Tax on cash withdrawal and electronic invoice not researched with success.
6. Not researched.
7. Since 2026-04-01 two factors for all digital payments, at least one dynamic for payments without the card, with listed exemptions. Payment data stored only in India (a foreign part may be processed abroad and brought back within 24 hours). Cyber incidents within 6 hours to the central bank platform and CERT-In. Data breach to the data board within 72 hours, start date of that duty disputed between sources. `reported` [IN2, IN4, IN5, IN6]
8. Not researched.

| Code | Title | Address | Date |
|---|---|---|---|
| IN1 | NPCI ends person-to-person collect requests (press) | https://www.businesstoday.in/personal-finance/banking/story/npci-to-tighten-upi-rules-peer-to-peer-collect-feature-to-end-in-october-489244-2025-08-13 | 2026-12-23 |
| IN2 | Authentication directions and e-mandate framework (RBI) | https://rbi.org.in/scripts/NotificationUser.aspx?Id=12898&Mode=0 | 2026-12-23 |
| IN3 | Amendment directions on unauthorised electronic transactions (RBI) | https://www.rbi.org.in/scripts/BS_PressReleaseDisplay.aspx?prid=63011 | 2026-12-23 |
| IN4 | Storage of payment system data (RBI) | https://website.rbi.org.in/documents/d/rbi/storage-of-payment-system-data | 2026-12-23 |
| IN5 | RBI technology directions of 2026-07-31 (KPMG) | https://kpmg.com/in/en/insights/2026/09/rbis-technology-focused-master-directions-issued-on-31-july-2026.html | 2026-12-23 |
| IN6 | DPDP Rules 2025 (RSM) | https://www.rsm.global/india/sites/default/files/media/publications/2025/RSM%20India%20Newsflash%20-%20Key%20Highlights%20of%20Digital%20Personal%20Data%20Protection%20Rules%2C%202025.pdf | 2026-12-23 |

## Indonesia

1. BI-FAST instant transfers (fee IDR 2,500), QRIS as the one QR code, SNAP as the national standard for open payment interfaces. PIN and return rules not found. `reported` [ID1, ID2]
2. Consumer protection regulation 22 of 2023 of the financial authority (complaint handling and half-year reports); periods and cooling-off not seen. `reported` [ID3]
3. Three time zones. `reported` [ID5]
4. Rupiah. A bill to redenominate (1,000 old to 1 new) is planned, passage named for 2027. Card schemes treat its decimals differently from ISO 4217. `reported` [ID4, ID6]
5. Stamp duty and tax points not researched.
6. Not researched.
7. Data breach and data-centre rules not researched with success.
8. Not researched.

| Code | Title | Address | Date |
|---|---|---|---|
| ID1 | National Open API Payment Standard (Bank Indonesia) | https://www.bi.go.id/en/layanan/Standar/SNAP/default.aspx | 2026-12-23 |
| ID2 | Bank Indonesia pushes for a more integrated payment ecosystem (press) | https://rri.co.id/en/business/2768251/bank-indonesia-pushes-for-a-more-integrated-payment-ecosystem | 2026-12-23 |
| ID3 | OJK consumer protection regulation (press release) | https://www.ojk.go.id/en/berita-dan-kegiatan/siaran-pers/Pages/OJK-Strengthens-Consumer-And-Public-Protection-Regulation.aspx | 2026-12-23 |
| ID4 | Redenomination bill (press) | https://finansial.bisnis.com/read/20251111/11/1927802/purbaya-bantah-kebijakan-redenominasi-rupiah-berlaku-tahun-depan | 2026-12-23 |
| ID5 | List of time zones by country | https://en.wikipedia.org/wiki/List_of_time_zones_by_country | 2026-12-23 |
| ID6 | Currency codes (Adyen) | https://docs.adyen.com/development-resources/currency-codes | 2026-12-23 |

## Japan

1. Bank transfers through Zengin, round the clock since 2018; payee addressed by bank account, name in katakana matching the registration; address by alias is planned only. Direct debit not researched. `reported` [JP1, JP2]
2. Law on forged and stolen cash cards: forged card, full repayment unless gross negligence; stolen card, compensation after prompt notice, reduced or refused for negligence or late notice. `reported` [JP3]
3. No internal differences found.
4. Yen, no decimals. `reported` [JP4]
5. Consumption-tax invoice and My Number: not researched with success.
6. Names of accounts in katakana (see line 1). National identity not researched.
7. Personal data leak: early report (about 3 to 5 days), final within 30 days, 60 where a crime is involved. Financial cyber reporting not found. `reported` [JP5]
8. Since 2024-04-01 private firms must give reasonable accommodation to disabled persons on request. `reported` [JP6]

| Code | Title | Address | Date |
|---|---|---|---|
| JP1 | Instant payments in Japan | https://www.lightspark.com/knowledge/instant-payments-japan | 2026-12-23 |
| JP2 | Sending Japanese yen payments | https://monzo.com/help/payments-getting-started/sending-jpy-payments | 2026-12-23 |
| JP3 | Depositor protection act (translation) | https://www.japaneselawtranslation.go.jp/en/laws/view/3107 | 2026-12-23 |
| JP4 | ISO currency list as software package | https://www.npmjs.com/package/%40cashmoney%2Fiso-currencies | 2026-12-23 |
| JP5 | How to report a data breach in Japan | https://globallawexperts.com/how-to-report-a-data-breach-in-japan-online/ | 2026-12-23 |
| JP6 | Obligation of reasonable accommodation (Mondaq) | https://webiis10.mondaq.com/discrimination-disability-sexual-harassment/1452956/obligation-to-provide-reasonable-accommodation-in-accordance-with-amendments-to-act-for-eliminating-discrimination-against-persons-with-disabilities | 2026-12-23 |

## United Arab Emirates and Saudi Arabia

1. UAE: Aani instant payments since 2023, limit AED 50,000 a transfer; open finance rule in force for banks and insurers since 2025-07-10. Saudi network and alias addressing: not found. `reported` [GU1]
2. UAE: cooling-off of five complete business days after signing, unless a longer one is required; notice periods before changes exist, length not seen. Saudi: not found. `reported` [GU2]
3. Differences of emirates or free zones not researched.
4. Dirham and riyal. Other points not researched.
5. Saudi: electronic invoices with QR code, connected to the tax authority's platform in waves (wave 25 from 2027-02-01). `reported` [GU3]
6. Not researched.
7. UAE: SMS code, e-mail code and fixed password no longer allowed alone as authentication since 2026-03-31. Saudi: breach to the data authority within 72 hours where harm is possible; card payment device data kept in the Kingdom. `reported` [GU4, GU5, GU6]
8. Not found.

| Code | Title | Address | Date |
|---|---|---|---|
| GU1 | Open Finance in the UAE | https://facephi.com/observatory/en/open-finance-eau-2026/ | 2026-12-23 |
| GU2 | CBUAE Consumer Protection Standards | https://centralbank.ae/media/5crd24gm/cp-standards-pdf.pdf | 2026-12-23 |
| GU3 | Saudi e-invoicing, wave 25 (ZATCA) | https://zatca.gov.sa/en/MediaCenter/News/Pages/Wave25-E-invoicing.aspx | 2026-12-23 |
| GU4 | UAE banks and the end of SMS codes (press) | https://www.biometricupdate.com/202601/biometrics-replacing-sms-otps-for-uae-online-transactions | 2026-12-23 |
| GU5 | Saudi guidance on data breach notification | https://insightplus.bakermckenzie.com/bm/data-technology/saudi-arabia-publishes-guidance-on-data-breach-notification | 2026-12-23 |
| GU6 | SAMA rulebook | https://www.rulebook.sama.gov.sa/en/node/5171 | 2026-12-23 |

## China (national cryptography and data only)

1. Operators of critical information infrastructure must use commercial cryptography where law requires, and pass a cryptography assessment before operation and at least yearly; products affecting national security pass a review. Whether a given payment firm counts, and the duty to use the national algorithms (SM2, SM3, SM4), was not confirmed. `reported` [CN1, CN2]
2. Where that status applies, records are often kept in China; transfer abroad needs a set mechanism (assessment or standard contract). The central bank has its own data security and incident reporting rules. `reported` [CN3]

| Code | Title | Address | Date |
|---|---|---|---|
| CN1 | Cryptography Law, article 27 | https://subsites.chinadaily.com.cn/npc/2019-10/26/c_674669_2.htm | 2026-12-23 |
| CN2 | Regulations on cryptography in critical infrastructure (press) | https://www.mlex.com/mlex/articles/2360254/china-issues-regulations-on-cryptography-use-in-critical-infrastructure | 2026-12-23 |
| CN3 | PBOC data and cyber security measures (Clifford Chance) | https://www.cliffordchance.com/content/dam/cliffordchance/briefings/2025/06/Client%20Briefing%20-%20PBOC%20Data%20and%20Cyber%20Security%20Measures%20-%20Practical%20Compliance%20Guide%20for%20Financial%20I.pdf | 2026-12-23 |

## Demands against the keys of the pack

Codes of markets: KE, ZA, EG, WA (franc zone), EU, GB, CH, US, CA, BR, MX, AR, IN, ID, JP, GU (UAE and Saudi Arabia), CN. A market is named only where a line above shows the demand. A key counts only where it can hold the value as it stands. The count is a floor: much was not researched. The third column shows the state before the decision [W-0020](../adr/w-0020-every-country.md); the last one names what meets the demand now. "Prepared, not built" and "Open" mark what is missing.

| Demand | Markets | Fitted into a key before W-0020? (which) | Met by |
|---|---|---|---|
| Instant network of the market, with its own addressing (alias, phone, payment address, account, QR) | KE, ZA, EG, WA, EU, GB, CH, US, CA, BR, MX, AR, IN, ID, JP, GU | The network name fits (`networks.instant`, `networks.qrStandard`); the address forms do not | A connector of the type `payment_network` ([connector types](../contracts/connector-types.md) §3), which names its `alias_kinds`, `name_check`, `payment_requests`, `debits` and `recall`; `TRF-005`, `TRF-066`. Prepared, not built: networks that take the PIN with their own component in the app (IN, [W-0020](../adr/w-0020-every-country.md)). Open: further kinds of address, for example a card number (EG) |
| Breach notice to authority and persons with a harm test, in business days or "as soon as possible" | KE, ZA, EG, EU, CH, BR, JP, GU | Partly: `incidents.dataBreachHours` (hours, authority) | `incidents.steps`; `CNS-085` |
| Incident reports in stages (first, further, final), with different clocks and several receivers | ZA, WA, EU, GB, CH, IN, JP | Partly: `incidents.supervisorHours` holds one number of hours | `incidents.steps`; `CNS-085` |
| Mandate for repeated debit with payer approval, dispute window and ending of the scheme | ZA, GB, CH, AR, IN | No key (`complaints.refundDays` is the time to refund, not the window) | `debits.allowed`, `debits.withoutConfirmation`, `debits.refundDays`, `debits.unauthorisedMonths`, `debits.noticeDays`; `PMT-080` to `PMT-085`, `BUS-084`, `BUS-085`, `GRD-078` |
| Period after which the payer loses the right to dispute | ZA, GB, US, MX, BR | No key | `liability.reportDays`, `debits.refundDays`, `debits.unauthorisedMonths`; `PMT-084` |
| Standard open interface for third parties with consent | US, CA, BR, ID, GU | No key | `access.standard`, `access.required`; `MKT-125` |
| Several time zones in one country | US, CA, BR, MX, ID | No: `calendar.timeZone` is one code | `calendar.timeZone` by the place of the customer ([README](README.md) §2.1); `CFG-063`, `PRL-054` |
| Payee asks, payer approves (request to pay with expiry); some markets forbid it between persons | ZA, WA, US, IN | No key | `TRF-060`, `TRF-061`, `TRF-066`. Open: forbidding it only between persons (IN) |
| Payer's loss cap and repayment that depends on kind of instrument, time of report and negligence | GB, US, CA, JP | No key | `liability.customerMax` by the time of the report; `SUP-092`. Open: a cap by kind of instrument or by negligence, and a loss shared between two institutions |
| Two factors with exemptions, counters, a dynamic factor, or banned factor kinds | EU, GB, IN, GU | Partly: `authentication.secondFactorAbove` holds one amount | `authentication.factorsForbidden`, `authentication.secondFactorAbove`; `IDN-131`, `MOV-050`. Every payment to others that the customer starts in the app or on USSD is confirmed, for exactly this content (`PRF-006`); there is no exemption, so no counter is needed |
| Data kept in the country, by kind of data, with copy abroad or return rules | EG, IN, GU, CN | Partly: `data.location` (code), `data.transferRule` (text) | `data.location`, `data.transferRule`; residency table by class of data ([security](../security.md) §6.4), `SCR-162` |
| Payment data rules inside one country that differ by state or province, or one rule set over several countries | US, CA (inside); WA, EU (over) | No: a pack is one country; no level above or below | Values of regions and a base pack ([README](README.md) §2.1); `CFG-063`, `CFG-064`, `CFG-066`, `PRL-009` |
| Accessible interfaces by law | EG, EU, JP | No key | `RCH-030` to `RCH-033` |
| Cash totals rounded to a step larger than the minor unit | EU, US, CA | No: `money.decimals` gives no step | `money.cashStep`; `AGT-123`: an amount that is no multiple is refused, not rounded, so that no difference arises. Open: cash at machines and counters |
| Temporary or fast credit while a dispute is open, reversible later | US, MX | Partly: `complaints.refundDays` | `liability.creditDays`, `liability.creditMax`; `SUP-091` |
| Electronic invoice or receipt, partly cleared with the tax authority | EG, GU | No key | `taxes.documents`; `BUS-086`, `MER-100`; connector type `tax_documents` ([connector types](../contracts/connector-types.md) §27) |
| Check of the payee's name before the payer approves, with graded answer | EU, CA | Partly: `networks.identityLookup` names a service | `TRF-011`, `TRF-012`, `TRF-013`, `TRF-015` |
| Cooling-off for a signed contract other than a loan | ZA, GU | No: `loans.coolingOffDays` is for loans | `products.coolingOffDays`; `SAV-070`. Open: a requirement for accounts and for products of partners |
| Tax on a transfer or on its fee | KE, WA | Yes: `taxes.list` | `taxes.list`; `PRL-004`, `PRL-009` |
| Notice before a higher fee or worse term | US, GU | Yes: `fees.increaseNoticeDays`, `notices.customerChangeDays` | `fees.increaseNoticeDays`, `notices.customerChangeDays` |
| Return or block of money after fraud, followed through several accounts | BR | No key (`complaints.reversalHours` is not a chain) | `recalls.holdDays`; `TRF-073`, `TRF-083`. Open: following the money through several accounts |
| Required national cryptography or assessment of it | CN | No key | Prepared, not built ([W-0020](../adr/w-0020-every-country.md), point 8); `PRF-014` |
| Limits that depend on the time of day, with a choice of the customer for the window | BR | No: `limits.*` and `devices.limitRaiseDelayMinimum` have no time window | `limits.windows`; `PRL-054` |
| Fee bounded by another fee (instant not dearer than ordinary) | EU | No: `fees.max` holds amounts | `fees.notAbove`; `PRL-009` |
| Redenomination of the currency | ID | No key | `money.replacement`; `WAL-091`, `WAL-092` |
| Acceptance of a government identity wallet | EU | No: `registers.identity` is a register look-up | Prepared, not built ([W-0020](../adr/w-0020-every-country.md)) |
| Name in a second script used to address the payee | JP | No: `languages.scripts` is for display | `names.paymentScript`; `PTY-108` |
| Deadline to answer a complaint | EG | Yes: `complaints.deadlines`, `complaints.deadlineUnit` | `complaints.deadlines`, `complaints.deadlineUnit`; `CFG-063` |
| Several currencies beside each other | CH | Yes: `money.currencies` | `money.currencies` |
