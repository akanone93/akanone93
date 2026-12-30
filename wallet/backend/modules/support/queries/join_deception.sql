-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT support.join_deception($1, $2::text::jsonb, $3::text::jsonb) AS joined)
SELECT d.joined FROM done AS d
