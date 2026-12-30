-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE report.erased SET listed_on = $1::text::date
WHERE pseudonym = ANY($2) AND listed_on IS NULL
