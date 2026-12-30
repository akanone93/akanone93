-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO onboarding.closure (id, party_id, initiator, reason_class, state, requested_by,
    second_by, notice_ms, effective_at)
VALUES ($1, $2, $3, $4, 'waiting', $5, $6, $7,
    date_trunc('milliseconds', transaction_timestamp()) + $7::bigint * interval '1 millisecond')
ON CONFLICT DO NOTHING RETURNING id
