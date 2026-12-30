-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE transfer.schedule SET mandate_id = $2, mandate_active = $3
WHERE id = $1 AND mandate_id IS NULL
