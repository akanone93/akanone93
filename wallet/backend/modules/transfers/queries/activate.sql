-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE transfer.schedule SET mandate_active = true
WHERE id = $1 AND mandate_id = $2 AND NOT mandate_active
