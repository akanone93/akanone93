-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.incoming_claim SET granted = $2, reason_code = $3, statement = $4,
    decided_by = $5, decided_second = $6, decided_at = transaction_timestamp()
WHERE id = $1 AND granted IS NULL
