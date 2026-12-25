-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT c.id FROM support.complaint AS c WHERE c.id = ANY ($1) ORDER BY c.id FOR UPDATE
