/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

import type { ReactNode } from "react";
import { cn } from "@/lib/utils";

export interface SettingProps {
	title: ReactNode;
	description?: ReactNode;
	warning?: ReactNode;
	disabled?: boolean;
}

export function SettingItem({
	title,
	description,
	warning,
	control,
	controlClassName,
	children,
	controlId,
	disabled,
	stackOnNarrow = true,
}: SettingProps & {
	control?: ReactNode;
	controlClassName?: string;
	children?: ReactNode;
	controlId?: string;
	stackOnNarrow?: boolean;
}) {
	return (
		<div
			data-slot="setting-item"
			tabIndex={-1}
			className="py-3 outline-hidden compact:py-2"
		>
			<div
				className={cn(
					"flex items-center justify-between gap-5",
					stackOnNarrow &&
						"@max-settings-row:flex-col @max-settings-row:items-stretch @max-settings-row:gap-2",
				)}
			>
				<div className="min-w-0 flex-1 wrap-anywhere whitespace-normal">
					<div
						data-slot="setting-title"
						className="font-medium text-foreground compact:text-sm"
					>
						{controlId ? (
							<label
								htmlFor={controlId}
								className={disabled ? "cursor-not-allowed" : "cursor-pointer"}
							>
								{title}
							</label>
						) : (
							title
						)}
					</div>
					{description && (
						<div
							data-slot="setting-description"
							id={controlId && `${controlId}-description`}
							className="mt-1 text-sm text-muted-foreground compact:text-xs"
						>
							{description}
						</div>
					)}
				</div>
				{control && (
					<div
						className={cn(
							"flex min-w-0 shrink-0 items-center justify-end gap-2 @settings-row:max-w-1/2",
							!stackOnNarrow && "@max-settings-row:max-w-3/4",
							controlClassName,
						)}
					>
						{control}
					</div>
				)}
			</div>
			{children}
			{warning && (
				<div className="mt-2 wrap-anywhere whitespace-normal empty:hidden">
					{warning}
				</div>
			)}
		</div>
	);
}
