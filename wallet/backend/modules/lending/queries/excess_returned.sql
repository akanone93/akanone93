-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE lending.allocation AS a SET excess_returned = true
WHERE a.movement_id = $1 AND NOT a.excess_returned
