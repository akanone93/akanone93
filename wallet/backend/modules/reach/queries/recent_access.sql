-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT m.task, m.language, m.mode, m.channel, m.screen_reader, sum(m.started)::bigint,
    sum(m.succeeded)::bigint, current_date::text
FROM reach.access_measure AS m
WHERE m.day > current_date - 30
GROUP BY m.task, m.language, m.mode, m.channel, m.screen_reader LIMIT 5000
