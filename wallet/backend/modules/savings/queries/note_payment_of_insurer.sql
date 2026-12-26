-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT savings.note_payment_of_insurer($1::text::jsonb) AS answer)
SELECT d.answer FROM done AS d
