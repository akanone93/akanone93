-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE migration.switch SET state = 'closed_old'
WHERE state = 'new_leading' AND NOT going_back AND (back_until_ms < $1 OR $2)
