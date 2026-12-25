-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT i.id FROM consent.incident AS i WHERE i.id = ANY ($1) ORDER BY i.id FOR UPDATE
