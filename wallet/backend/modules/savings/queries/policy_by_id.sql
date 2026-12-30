-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT to_jsonb(p)::text FROM savings.policy AS p WHERE p.id = $1
LIMIT 1
