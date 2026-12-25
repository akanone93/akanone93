-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT business.ask_export($1::text::uuid, $2, $3, $4::text::date, $5::text::date, $6, $7) AS answer)
SELECT d.answer FROM done AS d
