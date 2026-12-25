-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT l.own_party FROM risk.staff_link AS l WHERE l.staff = ANY($1) ORDER BY l.staff LIMIT 1000
