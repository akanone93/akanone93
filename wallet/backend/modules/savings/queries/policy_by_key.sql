-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT to_jsonb(p)::text FROM savings.policy AS p WHERE p.request_key = $1
LIMIT 1
