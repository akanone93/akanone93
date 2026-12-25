-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO risk.list_entry (id, list, subject_kind, subject, exempts, amount_max, currency, state, reason_code, note_ref, owner, confirm_by, starts_at, expires_at)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11,
    transaction_timestamp() + $12::bigint * interval '1 second', coalesce($13, transaction_timestamp()), $14)
