-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
UPDATE identity.recovery SET state = 'expired', end_reason = 'expired'
WHERE party_id = $1 AND state IN ('proving', 'waiting', 'review', 'ready') AND completing_at IS NULL
    AND expires_at <= transaction_timestamp()
