-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO insight.rule_version (version, digest, correct, total)
VALUES ($1, $2, $3, $4) ON CONFLICT (version) DO NOTHING
