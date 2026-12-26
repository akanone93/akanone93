-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- The report per rule (RSK-102, RSK-103) finds the acts of a rule and the cases of an act.
CREATE INDEX decision_rules ON risk.decision USING gin (rules);
CREATE INDEX evidence_reference ON risk.evidence (reference);
