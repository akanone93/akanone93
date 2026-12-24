-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO onboarding.phone_code (application_id, device, code_hash, expires_at)
VALUES ($1, $2, $3, date_trunc('milliseconds', transaction_timestamp()) + $4::bigint * interval '1 millisecond')
ON CONFLICT (application_id, device) DO UPDATE SET code_hash = excluded.code_hash,
    expires_at = excluded.expires_at, tries = 0, used = false
