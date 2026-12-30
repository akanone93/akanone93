-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE risk.silent_run SET state = 'ended' WHERE content_hash = $1 AND state = 'running'
