-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.call AS c SET confirmation = 'expired'
WHERE c.confirmation = 'asked' AND c.confirm_until <= transaction_timestamp()
