-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT payment.close_run($1, $2, $3, $4) AS closed)
SELECT closed FROM done
