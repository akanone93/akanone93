-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO payment.bill_lookup (id, party_id, biller_id, catalogue_version, reference_ref,
    reference_hash, reference_masked, customer_name_masked, bill_no, amount_due, currency,
    due_date, checked_at, expires_at)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12::text::date, transaction_timestamp(),
    transaction_timestamp() + make_interval(secs => $13::bigint))
RETURNING to_char(checked_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
    to_char(expires_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"')
