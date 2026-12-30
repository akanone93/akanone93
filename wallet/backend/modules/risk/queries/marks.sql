-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT m.name, m.at, m.detail FROM risk.mark AS m
WHERE m.subject = $1 AND m.name = ANY($2) ORDER BY m.name LIMIT 20
