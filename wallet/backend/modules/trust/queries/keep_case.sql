-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE trust.fraud_report SET case_id = $3 WHERE id = $1 AND case_no = $2 AND case_id IS NULL
