-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE cards.recovery SET taken_minor = $3
WHERE debt_id = $1::text::uuid AND seq = $2 AND taken_minor IS NULL
