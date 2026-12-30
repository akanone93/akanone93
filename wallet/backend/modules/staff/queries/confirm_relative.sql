-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE staff.relative SET confirmed_by = $3
WHERE person_id = $1 AND party_id = $2 AND confirmed_by IS NULL
