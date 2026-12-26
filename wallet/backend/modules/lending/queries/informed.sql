-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE lending.guarantee SET informed = true
WHERE id = $1::text::uuid AND state = 'accepted'
