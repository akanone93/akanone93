-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.incoming_claim SET movement_paid = $2,
    paid_at = CASE WHEN $3 THEN transaction_timestamp() END
WHERE id = $1 AND paid_at IS NULL
