-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO onboarding.step AS s (application_id, code, status, data, done_at, valid_until)
VALUES ($1, $2, $3, $4, CASE $3 WHEN 'done' THEN date_trunc('milliseconds', transaction_timestamp()) END,
    CASE WHEN $3 = 'done' THEN date_trunc('milliseconds', transaction_timestamp()) + $5::bigint * interval '1 millisecond' END)
ON CONFLICT (application_id, code) DO UPDATE SET status = excluded.status,
    data = coalesce(excluded.data, s.data), done_at = excluded.done_at, valid_until = excluded.valid_until
