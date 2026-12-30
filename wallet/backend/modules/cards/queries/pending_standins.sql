-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT to_jsonb(a)::text FROM cards.authorisation AS a
WHERE a.state = 'deciding' AND a.stand_in ORDER BY a.decided_ms, a.id LIMIT 200
