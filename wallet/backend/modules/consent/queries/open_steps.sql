-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT k.receiver, k.form, k.due_at
    FROM consent.open_steps($1::text::uuid, $2::text::jsonb) AS k)
SELECT d.receiver, d.form, d.due_at FROM done AS d
