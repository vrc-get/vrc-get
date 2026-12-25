/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

import { Link } from "@tanstack/react-router";
import { HNavBarTab, HNavBarTabs } from "@/components/HNavBarTabs";
import { tc } from "@/lib/i18n";

// For historical reasons, templates are under packages in the router.
const pages = [
	{ to: "/packages/repositories", label: tc("packages:repositories") },
	{ to: "/packages/user-packages", label: tc("packages:user packages") },
	{ to: "/packages/templates", label: tc("packages:templates") },
] as const;

export function HeadingPageName({
	pageType,
}: {
	pageType: (typeof pages)[number]["to"];
}) {
	return (
		<HNavBarTabs>
			{pages.map(({ to, label }) => (
				<HNavBarTab key={to} active={pageType === to}>
					{pageType === to ? (
						<div aria-current="page">{label}</div>
					) : (
						<Link to={to}>{label}</Link>
					)}
				</HNavBarTab>
			))}
		</HNavBarTabs>
	);
}
