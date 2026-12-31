/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

import type { ReactNode } from "react";
import { Card } from "@/components/ui/card";

export function SettingsSection({
	title,
	description,
	actions,
	children,
}: {
	title: ReactNode;
	description?: ReactNode;
	actions?: ReactNode;
	children: ReactNode;
}) {
	return (
		<Card className="relative shrink-0 bg-secondary/30 px-5 compact:px-3">
			{/* Keep the sticky top edge inside this card so it never spans the gap between cards. */}
			<div
				aria-hidden="true"
				className="pointer-events-none absolute -inset-px z-15 overflow-clip rounded-[inherit]"
			>
				{/* Extend the ring below the clip so fractional scaling can't expose its bottom edge. */}
				<div className="sticky top-(--heading-height) h-[calc(var(--radius-xl)+2px)] rounded-t-xl border-x border-t ring-(length:--radius-xl) ring-card [clip-path:inset(0_0_2px)]" />
			</div>
			<div className="flex flex-wrap items-center justify-between gap-2 pt-3 compact:pt-2">
				<h3 className="min-w-0 font-semibold text-foreground">{title}</h3>
				{actions && (
					<div
						data-slot="settings-actions"
						className="flex max-w-full flex-wrap items-center gap-2 [&_button]:h-auto [&_button]:min-h-8 [&_button]:max-w-full [&_button]:whitespace-normal [&_button]:normal-case compact:[&_button]:min-h-7"
					>
						{actions}
					</div>
				)}
			</div>
			{description && (
				<p
					data-slot="settings-description"
					className="mt-1 text-sm text-muted-foreground compact:text-xs"
				>
					{description}
				</p>
			)}
			<div className="divide-y">{children}</div>
		</Card>
	);
}
