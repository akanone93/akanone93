-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT risk.set_mark($1, $2, $3, $4, $5))
SELECT 1 FROM done
