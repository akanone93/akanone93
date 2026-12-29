-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE lending.refund AS r SET returned = true WHERE r.movement_id = $1
