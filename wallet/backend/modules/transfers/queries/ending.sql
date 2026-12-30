-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT id, mandate_id FROM transfer.schedule
WHERE state IN ('cancelled', 'finished') AND NOT mandate_ended AND mandate_id IS NOT NULL
ORDER BY id LIMIT $1
