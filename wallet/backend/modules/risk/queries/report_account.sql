-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- The report of an account that waits for the second person.
INSERT INTO risk.reported_account (entry_id, institution, number_sealed, reason_code, within_minutes)
VALUES ($1, $2, $3, $4, $5)
