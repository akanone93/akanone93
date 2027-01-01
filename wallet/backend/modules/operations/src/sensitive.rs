// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The sensitive actions of section 17 of the document: who prepares, who approves and the
//! class. Where two classes stand, the higher one is taken: the thresholds are the owner's.
//! A word after `:` names one direction of an operation; the owner accepts no other content.

/// One row: the action, the roles that prepare, the roles that approve, the class.
pub(crate) type Row = (
    &'static str,
    &'static [&'static str],
    &'static [&'static str],
    i16,
);

#[rustfmt::skip]
const ROWS: &[Row] = &[
    ("identity.BlockAccess", &["support_agent"], &[], 0),
    ("trust.SetEmergencyStop", &["support_agent"], &[], 0),
    ("identity.UnblockAccess", &["support_agent"], &["support_lead"], 2),
    ("identity.StartRecovery", &["support_agent"], &[], 1),
    ("identity.DecideRecovery", &["kyc_reviewer"], &["kyc_reviewer"], 2),
    ("identity.ConfirmPerson", &["support_agent"], &["support_agent"], 2),
    ("identity.SetConfirmer", &["agent_manager"], &["compliance_officer"], 3),
    ("identity.EndSession", &["support_agent"], &[], 0),
    ("identity.RemoveDevice", &["support_agent"], &[], 0),
    ("message.SendAgain", &["support_agent"], &[], 1),
    ("party.Update", &["kyc_reviewer"], &["kyc_reviewer"], 2),
    ("party.ChangePhone", &["support_lead"], &["kyc_reviewer"], 2),
    ("party.DecideNumberClaim", &["kyc_reviewer"], &["kyc_reviewer"], 2),
    ("party.SetStatus:restrict", &["aml_officer"], &[], 0),
    ("party.SetStatus:release", &["aml_officer"], &["compliance_officer"], 2),
    ("party.SetStatus:death", &["kyc_reviewer"], &["kyc_reviewer"], 2),
    ("party.Merge", &["kyc_reviewer"], &["kyc_reviewer"], 3),
    ("onboarding.DecideApplication", &["kyc_reviewer"], &["kyc_reviewer"], 2),
    ("onboarding.LinkCustomer", &["support_agent"], &["support_lead"], 2),
    ("onboarding.RequestClosure", &["support_lead"], &["compliance_officer"], 2),
    ("consent.DecidePrivacyRequest", &["compliance_officer"], &["compliance_officer"], 2),
    ("consent.Withdraw", &["support_agent"], &[], 1),
    ("consent.PlaceHold", &["compliance_officer"], &[], 1),
    ("consent.LiftHold", &["compliance_officer"], &["compliance_officer"], 2),
    ("wallet.SetRestriction", &["fraud_analyst"], &[], 0),
    ("wallet.LiftRestriction", &["fraud_analyst"], &["support_lead", "aml_officer"], 2),
    ("wallet.Close", &["support_lead"], &["finance_operator"], 2),
    ("wallet.DecideClaim", &["finance_operator"], &["finance_controller"], 3),
    ("wallet.ReleaseEstate", &["finance_operator"], &["finance_controller"], 3),
    ("wallet.ReleaseHandOver", &["finance_operator"], &["finance_controller"], 3),
    ("ledger.RunProof", &["finance_controller"], &[], 0),
    ("pricing.GrantTemporaryLimit", &["support_lead"], &["support_lead", "fraud_analyst"], 2),
    ("config.Submit", &["product_manager", "fraud_analyst"], &["compliance_officer"], 4),
    ("config.Activate", &["product_manager", "fraud_analyst"], &["compliance_officer"], 4),
    ("config.SetFeature:off", &["product_manager"], &[], 0),
    ("config.SetFeature:on", &["product_manager"], &["product_manager"], 2),
    ("connector.Pause", &["engineer"], &[], 0),
    ("connector.Resume", &["engineer"], &["finance_controller"], 3),
    ("connector.RotateCredential", &["engineer"], &["guard_admin"], 3),
    ("guard.RegisterDestination", &["finance_operator"], &["finance_controller"], 3),
    ("guard.EndDestination", &["finance_operator", "finance_controller"], &[], 1),
    ("movement.Cancel", &["support_lead"], &[], 1),
    ("movement.Resolve", &["finance_operator"], &["finance_controller"], 3),
    ("movement.Reverse", &["finance_operator"], &["finance_controller"], 3),
    ("settlement.ApproveBatch", &["finance_operator"], &["finance_controller"], 3),
    ("settlement.PayOutNow", &["finance_operator"], &["finance_controller"], 3),
    ("settlement.ResolveException", &["finance_operator"], &["finance_controller"], 3),
    ("settlement.PayCounterparty", &["finance_operator"], &["finance_controller"], 3),
    ("settlement.ImportStatement", &["finance_operator"], &["finance_controller"], 3),
    ("pricing.EnterRate", &["finance_operator"], &["compliance_officer", "finance_controller"], 4),
    ("pricing.ConfirmRate", &["finance_operator"], &["compliance_officer", "product_manager"], 4),
    ("risk.DecideCase:release", &["fraud_analyst"], &["aml_officer"], 3),
    ("risk.DecideCase:reject", &["fraud_analyst"], &[], 1),
    ("risk.DecideCase:screening", &["aml_officer"], &["aml_officer"], 2),
    ("risk.KeepAmount", &["fraud_analyst"], &["aml_officer"], 2),
    ("risk.ReleaseAmount", &["fraud_analyst"], &["aml_officer"], 3),
    ("support.DecideDispute", &["card_operator", "support_agent"], &["support_lead"], 2),
    ("support.AnswerComplaint", &["support_agent"], &[], 1),
    ("card.Block", &["card_operator"], &[], 0),
    ("card.Unblock", &["card_operator"], &["card_operator"], 2),
    ("card.Replace", &["card_operator"], &[], 1),
    ("card.Cancel", &["card_operator"], &[], 1),
    ("lending.DecideApplication", &["loan_officer"], &["compliance_officer"], 2),
    ("lending.DecideHardship", &["loan_officer"], &["loan_lead"], 2),
    ("lending.WriteOff", &["loan_officer"], &["finance_controller"], 3),
    ("savings.ReleaseDeceasedShare", &["finance_operator"], &["finance_controller"], 3),
    ("agent.DecideApplication", &["agent_manager"], &["agent_manager"], 2),
    ("agent.DecideHandOver", &["agent_manager"], &["finance_controller"], 2),
    ("agent.SetAgentStatus:suspend", &["agent_manager"], &[], 0),
    ("agent.SetOutletStatus:suspend", &["agent_manager"], &[], 0),
    ("agent.SetAgentStatus:lift", &["agent_manager"], &["finance_controller"], 2),
    ("agent.Terminate:lift", &["agent_manager"], &["finance_controller"], 2),
    ("merchant.DecideApplication", &["merchant_manager"], &["merchant_manager"], 2),
    ("merchant.SetStatus:restrict", &["merchant_manager"], &[], 0),
    ("merchant.SetStatus:lift", &["merchant_manager"], &["compliance_officer"], 2),
    ("business.ResetAdministrator", &["support_lead"], &["support_lead"], 2),
    ("market.DecidePartner", &["merchant_manager"], &["compliance_officer"], 2),
    ("market.ReviewVersion", &["merchant_manager"], &["compliance_officer"], 2),
    ("market.StopMiniApp", &["merchant_manager"], &[], 0),
    ("trust.LiftEmergencyStop", &["support_lead"], &["fraud_analyst"], 2),
    ("report.PrepareSubmission", &["finance_operator"], &["compliance_officer"], 2),
    ("report.ApproveSubmission", &["finance_operator"], &["compliance_officer"], 2),
    ("migration.ApproveRun", &["finance_operator"], &["finance_controller"], 3),
    ("migration.AdvanceWave", &["finance_operator"], &["finance_controller"], 3),
    ("migration.SignOpeningBalances", &["finance_operator"], &["finance_controller"], 3),
    ("migration.RollbackRun", &["finance_operator"], &["finance_controller"], 3),
    ("migration.ConfirmDeletion", &["finance_operator"], &["finance_controller"], 3),
    ("migration.StartFullExport", &["finance_operator"], &["finance_controller"], 3),
    ("config.SetInstitutionStatus", &["institution_admin"], &["compliance_officer"], 3),
];

pub(crate) fn row_of(action: &str) -> Option<&'static Row> {
    ROWS.iter().find(|row| row.0 == action)
}

/// Every action with its class; a word after `:` names its direction.
pub fn actions() -> impl Iterator<Item = (&'static str, i16)> {
    ROWS.iter().map(|row| (row.0, row.3))
}
