-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT staff, own_party, related FROM risk.staff_link
WHERE ($1::text IS NULL OR staff = $1) AND ($2::text IS NULL OR staff > $2)
ORDER BY staff LIMIT $3
