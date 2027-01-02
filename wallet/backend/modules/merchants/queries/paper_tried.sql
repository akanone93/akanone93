-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT merchants.paper_tried($1, $2, $3::text::jsonb) AS done)
SELECT d.done FROM done AS d
