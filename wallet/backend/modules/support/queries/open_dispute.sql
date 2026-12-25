-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT o.outcome, o.open_number FROM support.open_dispute($1::text::jsonb, $2) AS o)
SELECT d.outcome, d.open_number FROM done AS d
