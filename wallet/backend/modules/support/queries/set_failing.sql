-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.deception SET failing = $2 WHERE dispute_id = $1 AND failing IS NULL
