-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT merchants.set_paper_rule($1, $2, $3) AS done)
SELECT d.done FROM done AS d
