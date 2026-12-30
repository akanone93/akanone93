-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

WITH done AS MATERIALIZED (SELECT transfer.add_network_request($1::text::jsonb, $2) AS v)
SELECT v FROM done
