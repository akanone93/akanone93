-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO reach.access_measure AS m
    (language, mode, channel, screen_reader, task, started, succeeded, abandoned)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
ON CONFLICT (day, task, language, mode, channel, screen_reader) DO UPDATE SET
    started = m.started + excluded.started, succeeded = m.succeeded + excluded.succeeded,
    abandoned = m.abandoned + excluded.abandoned
