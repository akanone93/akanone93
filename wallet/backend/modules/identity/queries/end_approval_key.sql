-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
UPDATE identity.device_key SET ended_at = transaction_timestamp(), end_reason = 'replaced'
WHERE device_id = $1 AND kind = 'approval' AND ended_at IS NULL
