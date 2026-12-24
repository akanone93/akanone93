-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE consent.deletion SET closed_at = clock_timestamp()
WHERE request_id = $1::text::uuid AND closed_at IS NULL
