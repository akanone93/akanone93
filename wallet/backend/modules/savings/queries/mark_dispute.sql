-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT savings.mark_dispute($1, $2) AS outcome)
SELECT d.outcome::text FROM done AS d
