-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE agents.outlet SET float_warned = $2 WHERE outlet_id = $1 AND float_warned <> $2
RETURNING agent_id
