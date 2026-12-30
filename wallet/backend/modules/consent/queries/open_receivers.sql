-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT k.receiver, k.due_at
    FROM consent.open_receivers($1::text::uuid, $2::text[], $3::integer[]) AS k)
SELECT d.receiver, d.due_at FROM done AS d
