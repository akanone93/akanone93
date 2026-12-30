-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE migration.opening SET posted = true
WHERE environment = $1 AND wallet_id = ANY (string_to_array($2, ','))
