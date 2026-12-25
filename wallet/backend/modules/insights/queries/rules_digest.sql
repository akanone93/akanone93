-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT v.digest FROM insight.rule_version AS v WHERE v.version = $1 LIMIT 1
