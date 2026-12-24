-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO {module}.items (id, label, amount) VALUES (uuidv7(), uuidv7()::text, $1)
