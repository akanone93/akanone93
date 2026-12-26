-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT v.version, v.correct, v.total FROM insight.rule_version AS v
ORDER BY v.version DESC LIMIT 1
