-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE lending.hardship SET state = 'refused'
WHERE id = $1::text::uuid AND state IN ('requested', 'proposed')
