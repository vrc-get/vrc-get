/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

import type { ComponentProps, ReactNode } from "react";
import { Button } from "@/components/ui/button";
import { cn } from "@/lib/utils";
import { SettingItem, type SettingProps } from "./SettingItem";

export function ActionSetting({
	actionLabel,
	variant,
	onClick,
	pending,
	children,
	...props
}: SettingProps & {
	actionLabel: ReactNode;
	variant?: ComponentProps<typeof Button>["variant"];
	onClick: () => void;
	pending?: boolean;
	children?: ReactNode;
}) {
	return (
		<SettingItem
			{...props}
			controlClassName="@max-settings-row:*:w-full"
			control={
				<Button
					variant={variant}
					className={cn(
						"h-auto min-h-9 min-w-0 max-w-full shrink py-1.5",
						"text-center wrap-anywhere whitespace-normal normal-case",
						"compact:h-auto compact:min-h-8 @max-settings-row:px-2",
					)}
					disabled={props.disabled || pending}
					aria-busy={pending}
					onClick={onClick}
				>
					{actionLabel}
				</Button>
			}
		>
			{children}
		</SettingItem>
	);
}
