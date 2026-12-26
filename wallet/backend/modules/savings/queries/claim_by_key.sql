-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT to_jsonb(c)::text FROM savings.claim AS c WHERE c.request_key = $1
LIMIT 1
