-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT recovery_id, used_at IS NOT NULL FROM identity.person_code
WHERE (scan_hash = $1 OR digits_hash = $2) AND (used_at IS NOT NULL OR expires_at > transaction_timestamp())
LIMIT 1
