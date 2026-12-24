-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT result FROM risk.trial WHERE content_hash = $1
LIMIT 1
