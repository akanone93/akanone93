-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE lending.guarantee SET state = $2 WHERE id = $1::text::uuid AND state = 'invited'
