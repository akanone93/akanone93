-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT p.mode, p.light, p.calendar, p.read_aloud, p.speak_pin_digits, p.ussd, p.version
FROM reach.preference AS p WHERE p.party_id = $1 LIMIT 1
