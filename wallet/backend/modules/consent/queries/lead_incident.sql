-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE consent.incident SET leader = $2 WHERE id = $1::text::uuid AND leader IS DISTINCT FROM $2
