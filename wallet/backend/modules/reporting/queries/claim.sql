-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

WITH taken AS (SELECT c.run, c.became, c.attempt FROM report.claim($1, $2, $3, $4) AS c)
SELECT run, became, attempt FROM taken
