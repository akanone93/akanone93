-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

WITH taken AS (SELECT report.take_extract($1::text::date, 10000) AS n)
SELECT n FROM taken
