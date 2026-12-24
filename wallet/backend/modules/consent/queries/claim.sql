-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT k.item FROM consent.claim($1::text::uuid, $2, $3, $4::text::jsonb, $5, $6) AS k (item))
SELECT d.item FROM done AS d
