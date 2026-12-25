-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- A day with fewer tries than the floor is left out, so that no difference of two periods
-- shows a single person.
SELECT m.language, m.mode, m.channel, m.screen_reader, m.task, sum(m.started)::bigint,
    sum(m.succeeded)::bigint, sum(m.abandoned)::bigint
FROM reach.access_measure AS m
WHERE m.day BETWEEN $1::text::date AND $2::text::date AND m.started >= $3
GROUP BY m.task, m.language, m.mode, m.channel, m.screen_reader
ORDER BY m.task, m.language, m.mode, m.channel, m.screen_reader LIMIT 5000
