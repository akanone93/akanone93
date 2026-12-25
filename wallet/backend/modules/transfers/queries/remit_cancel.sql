-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

WITH done AS MATERIALIZED (SELECT transfer.remit_cancel($1, $2) AS v)
SELECT v FROM done
