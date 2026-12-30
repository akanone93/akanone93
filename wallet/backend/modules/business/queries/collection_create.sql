-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT business.create_collection($1::text::uuid, $2, $3, $4::text::jsonb, $5)::text AS answer)
SELECT d.answer FROM done AS d
