-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE consent.incident SET persons_count = $2 WHERE id = $1::text::uuid AND state <> 'closed'
