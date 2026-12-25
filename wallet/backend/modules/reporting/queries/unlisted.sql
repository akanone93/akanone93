-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT pseudonym FROM report.erased WHERE listed_on IS NULL ORDER BY pseudonym LIMIT 10000
