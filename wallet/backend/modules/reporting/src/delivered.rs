// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The definitions that the installation delivers (§14). A country pack adds its own, with
//! its templates and check rules, through `report.definitions`.

use crate::{Definition, ReportClass, ReportFormat, ReportKind, ReportPeriod};

macro_rules! delivered {
    ($($code:literal $set:literal $period:ident $class:ident $area:literal $kind:ident;)+) => {
        /// Every delivered definition.
        #[must_use]
        pub fn delivered() -> Vec<Definition> {
            let mut all = vec![$(Definition::standard(
                $code,
                $set,
                ReportPeriod::$period,
                ReportClass::$class,
                $area,
                ReportKind::$kind,
            )),+];
            // Cash is reported by person and business, one line for each.
            for cash in all.iter_mut().filter(|one| one.code == crate::cash::CASH) {
                cash.columns = ["party_id", "category", "amount"].map(str::to_owned).to_vec();
                cash.grouping.clear();
            }
            all
        }
    };
}

delivered! {
    "trial_balance" "ledger_balances" Day Confidential "finance" Financial;
    "ledger_movements" "ledger_movements" Day Confidential "finance" Financial;
    "fee_income" "fees" Month Confidential "finance" Financial;
    "fx_position" "fx_positions" Day Confidential "finance" Financial;
    "safeguarding" "safeguarding" Day Confidential "finance" Financial;
    "money_in_transit" "transit" Day Confidential "finance" Financial;
    "open_differences" "differences" Day Confidential "finance" Financial;
    "adjustments" "adjustments" Day Confidential "finance" Financial;
    "settlement_summary" "settlements" Day Confidential "finance" Financial;
    "tax_due" "taxes_due" Month Confidential "finance" Financial;
    "unclaimed_money" "unclaimed" Month Confidential "finance" Financial;
    "loan_portfolio" "loans" Month Confidential "finance" Financial;
    "savings_balances" "savings" Month Confidential "finance" Financial;
    "regulator_wallet_returns" "wallets" Month Confidential "regulator" Regulatory;
    "regulator_safeguarding" "safeguarding" Day Confidential "regulator" Regulatory;
    "regulator_payments" "payments" Month Confidential "regulator" Regulatory;
    "regulator_complaints" "complaints" Quarter Confidential "regulator" Regulatory;
    "regulator_fraud" "fraud" Quarter Secret "regulator" Regulatory;
    "suspicious_activity" "cases" Range Secret "regulator" Suspicious;
    "cash_transactions" "cash_transactions" Day Secret "regulator" Regulatory;
    "tricked_refunds" "tricked_refunds" Quarter Secret "regulator" Regulatory;
    "agent_network" "outlets" Week Confidential "agents" Management;
    "agent_cash" "agent_cash" Day Confidential "agents" Management;
    "agent_commission" "commissions" Month Confidential "agents" Management;
    "agent_quality" "agent_quality" Month Confidential "agents" Management;
    "merchant_volume" "merchant_payments" Day Confidential "merchants" Management;
    "merchant_settlement" "merchant_balances" Day Confidential "merchants" Management;
    "merchant_disputes" "disputes" Month Confidential "merchants" Management;
    "risk_decisions" "risk_decisions" Day Confidential "risk" Management;
    "risk_queue" "risk_items" Day Confidential "risk" Management;
    "screening_summary" "screening" Month Confidential "risk" Management;
    "risk_assessment" "risk_assessment" Quarter Confidential "risk" Management;
    "rating_changes" "rating_changes" Month Secret "risk" Management;
    "alert_service" "alerts" Month Confidential "risk" Management;
    "customer_growth" "customers" Week Open "customers" Management;
    "customer_activity" "customers" Month Open "customers" Management;
    "customer_closures" "customers" Month Confidential "customers" Management;
    "dormant_wallets" "wallets" Month Confidential "customers" Management;
    "queue_service" "queues" Day Confidential "operations" Management;
    "system_health" "system" Day Open "operations" Management;
    "complaint_handling" "complaints" Month Confidential "operations" Management;
    "staff_access" "staff_access" Month Secret "operations" Management;
    "campaign_results" "campaigns" Range Confidential "marketing" Management;
    "product_use" "product_use" Month Open "marketing" Management;
    "points_and_offers" "points" Month Confidential "marketing" Management;
}

impl Definition {
    /// A definition with every field of its data set that is about no person, as `csv`.
    #[must_use]
    pub fn standard(
        code: &str,
        data_set: &str,
        period: ReportPeriod,
        class: ReportClass,
        area: &str,
        kind: ReportKind,
    ) -> Self {
        let set = crate::DATA_SETS.iter().find(|set| set.code == data_set);
        let fields = set.map_or(&[][..], |set| set.fields);
        let columns = fields.iter().filter(|field| !field.personal);
        Self {
            code: code.to_owned(),
            version: 1,
            data_set: data_set.to_owned(),
            columns: columns.map(|field| field.name.to_owned()).collect(),
            filters: vec!["category".to_owned()],
            grouping: vec!["business_date".to_owned(), "category".to_owned()],
            period,
            formats: vec![ReportFormat::Csv],
            templates: Vec::new(),
            class,
            owner: area.to_owned(),
            area: area.to_owned(),
            receivers: Vec::new(),
            kind,
            checks: Vec::new(),
        }
    }
}
