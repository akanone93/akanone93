-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE reach.membership AS m SET state = $2, updated_at = date_trunc('milliseconds', clock_timestamp())
WHERE m.party_id = $1
