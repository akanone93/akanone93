-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
INSERT INTO identity.person_code (recovery_id, scan_hash, digits_hash, expires_at)
VALUES ($1, $2, $3, transaction_timestamp() + make_interval(secs => $4::integer))
ON CONFLICT (recovery_id) DO UPDATE SET scan_hash = excluded.scan_hash,
    digits_hash = excluded.digits_hash, made_at = transaction_timestamp(), expires_at = excluded.expires_at,
    used_at = NULL
RETURNING expires_at
