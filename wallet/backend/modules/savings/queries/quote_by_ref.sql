-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT to_jsonb(q)::text FROM savings.quote AS q WHERE q.quote_ref = $1
LIMIT 1
