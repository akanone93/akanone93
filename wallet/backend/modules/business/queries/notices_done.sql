-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT business.notices_done($1::text[]::uuid[]) AS answer)
SELECT d.answer FROM done AS d
