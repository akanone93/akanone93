-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT savings.claim_request($1, $2, coalesce(string_to_array(nullif($3, ''), ',')::uuid[], '{}')) AS outcome)
SELECT d.outcome::text FROM done AS d
