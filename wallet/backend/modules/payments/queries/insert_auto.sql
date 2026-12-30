-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO payment.auto_pay (id, saved_id, party_id, biller_id, reference_ref, reference_hash,
    source_kind, source_id, amount_limit, currency, mandate_id, approval_id)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
