-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE agents.assistant SET active = false
WHERE outlet_id = $1 AND party_id = $2 AND active RETURNING party_id
