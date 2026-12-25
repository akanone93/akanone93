-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT to_jsonb(a)::text FROM cards.authorisation AS a
WHERE ((a.state = 'deciding' AND NOT a.stand_in) OR a.void_unsent) AND NOT (a.state = 'deciding' AND a.stand_in) AND a.id > $1::text::uuid
    AND (a.void_unsent OR a.deadline_ms < (extract(epoch FROM clock_timestamp()) * 1000))
ORDER BY a.id LIMIT 200
