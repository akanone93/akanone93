-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
UPDATE identity.confirmer SET state = 'ended', ended_at = transaction_timestamp(), changed_by = $3, second = $4
WHERE party_id = $1 AND outlet_id = $2 AND state = 'active'
