-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
DELETE FROM support.part WHERE attachment_id = ANY ($1)
