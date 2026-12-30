-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT onboarding.count_attempt($1, to_date($2, 'YYYY-MM-DD'), $3, $4) AS word)
SELECT d.word FROM done AS d
