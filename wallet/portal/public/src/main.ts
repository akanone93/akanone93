// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import '@wallet/portal-kit/public.css';
import { browserCall } from './call';
import { route } from './route';

const root = document.getElementById('root');
if (root) route(location.pathname, root, browserCall);
