-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT h.subject_ref FROM consent.hold AS h
WHERE h.state = 'active' AND left(h.subject_ref, 4) = 'cas_' ORDER BY h.id
LIMIT 1001
