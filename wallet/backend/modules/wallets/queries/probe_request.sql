-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT wallet.probe_request($1, $2) AS outcome)
SELECT d.outcome FROM done AS d
