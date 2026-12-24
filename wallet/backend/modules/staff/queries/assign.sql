-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT staff.assign($1, $2, $3, $4, $5, $6, $7::text::date, $8::text::date, $9) AS word)
SELECT d.word FROM done AS d
