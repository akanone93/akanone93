-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT restriction FROM risk.kept
WHERE state <> 'free' AND (free_due OR ends_at <= transaction_timestamp()) LIMIT $1
