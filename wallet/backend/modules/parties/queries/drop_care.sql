-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT party.drop_care($1::text::date) AS answer)
SELECT d.answer FROM done AS d
