-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE lending.guarantee_notice SET sent = true
WHERE id = $1::text::uuid AND NOT sent
