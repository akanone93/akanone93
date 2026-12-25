-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT r.link FROM accounts.end_relation($1) AS r (link))
SELECT d.link FROM done AS d
