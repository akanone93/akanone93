-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE trust.protection SET unsettled_until = transaction_timestamp()
WHERE party_id = $1 AND unsettled_until IS NOT NULL AND lift_sent_at IS NULL
