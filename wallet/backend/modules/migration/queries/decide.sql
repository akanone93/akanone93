-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE migration.match SET state = $2, party_id = $3, decided_by = $4 WHERE id = $1
