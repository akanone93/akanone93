-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT business.close_collection($1, $2::text::uuid, $3, $4) AS answer)
SELECT d.answer FROM done AS d
