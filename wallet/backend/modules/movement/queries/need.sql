-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT n.rule, q.expires_ms, n.holders
FROM movement.quote AS q JOIN movement.need AS n ON n.quote_id = q.id WHERE q.id = $1
LIMIT 1
