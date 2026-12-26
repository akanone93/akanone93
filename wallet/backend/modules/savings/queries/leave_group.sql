-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT savings.leave_group($1, $2, $3, $4) AS outcome)
SELECT d.outcome::text FROM done AS d
