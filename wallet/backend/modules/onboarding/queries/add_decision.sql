-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO onboarding.decision (application_id, staff, second_staff, decision, reason)
VALUES ($1, $2, $3, $4, $5)
