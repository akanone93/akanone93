-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT c.answer, c.events
    FROM merchants.change($1, $2::text::jsonb, $3::text::jsonb, $4::text::jsonb) AS c)
SELECT d.answer, d.events FROM done AS d
