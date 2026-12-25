-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT coalesce((SELECT f.instant_out FROM transfer.preference f WHERE f.party_id = $1), true)
LIMIT 1
