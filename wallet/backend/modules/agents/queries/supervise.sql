-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT f AS got FROM agents.supervise($1, $2, $3::text::jsonb) AS f)
SELECT d.got FROM done AS d
