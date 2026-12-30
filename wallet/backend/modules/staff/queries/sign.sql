-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT f.word, f.now_state FROM staff.sign($1, $2, $3, $4, $5, $6, $7, $8, $9, make_interval(secs => $10::bigint)) AS f)
SELECT d.word, d.now_state FROM done AS d
