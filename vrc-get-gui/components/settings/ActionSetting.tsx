/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

import type { ReactNode } from "react";
import { Button } from "@/components/ui/button";
import { SettingItem, type SettingProps } from "./SettingItem";

export function ActionSetting({
	actionLabel,
	onClick,
	pending,
	children,
	...props
}: SettingProps & {
	actionLabel: ReactNode;
	onClick: () => void;
	pending?: boolean;
	children?: ReactNode;
}) {
	return (
		<SettingItem
			{...props}
			control={
				<Button
					variant="secondary"
					className="h-auto min-h-9 max-w-full whitespace-normal @[35rem]:max-w-[45%] compact:h-auto compact:min-h-8"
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
