/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

import type { ReactNode } from "react";

export function InfoSetting({
	title,
	value,
}: {
	title: ReactNode;
	value: ReactNode;
}) {
	return (
		<div
			data-slot="setting-item"
			tabIndex={-1}
			className="flex flex-wrap items-baseline justify-between gap-x-5 gap-y-1 py-2 text-sm outline-hidden compact:py-1.5 compact:text-xs"
		>
			<dt data-slot="setting-title">{title}</dt>
			<dd className="min-w-0 select-text wrap-anywhere text-foreground">
				{value ?? "—"}
			</dd>
		</div>
	);
}
