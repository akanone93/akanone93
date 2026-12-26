-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT business.change_collection($1, $2::text::uuid, $3::text::jsonb, $4)::text AS answer)
SELECT d.answer FROM done AS d
