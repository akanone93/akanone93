-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.service_notice AS n SET alerted_at = transaction_timestamp()
WHERE n.id = ANY ($1) AND n.state = 'published'
