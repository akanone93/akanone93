-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE agents.agent SET etag = etag + 1,
    training_passed_at = date_trunc('milliseconds', transaction_timestamp()),
    training_due_at = date_trunc('milliseconds', transaction_timestamp()) + $2::bigint * interval '1 second'
WHERE party_id = $1 AND state <> 'terminated'
