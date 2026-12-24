-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT consent.close_run($1::text::uuid, $2) AS state)
SELECT d.state FROM done AS d
