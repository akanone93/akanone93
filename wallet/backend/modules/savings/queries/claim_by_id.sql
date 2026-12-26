-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT to_jsonb(c)::text FROM savings.claim AS c WHERE c.id = $1
LIMIT 1
