-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT staff.assignment_text($1, $2, $3, $4, $5, $6, $7::text::date, $8::text::date)
LIMIT 1
