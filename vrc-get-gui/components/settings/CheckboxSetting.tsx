/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

import { type ReactNode, useId } from "react";
import { Checkbox } from "@/components/ui/checkbox";
import { SettingItem, type SettingProps } from "./SettingItem";

export function CheckboxSetting({
	checked,
	onCheckedChange,
	action,
	...props
}: SettingProps & {
	checked: boolean;
	onCheckedChange: (value: boolean) => void;
	action?: ReactNode;
}) {
	const id = useId();
	return (
		<SettingItem
			{...props}
			controlId={id}
			stackOnNarrow={!!action}
			control={
				<div className="flex items-center justify-end gap-3 @[35rem]:max-w-[40%]">
					{action}
					<Checkbox
						id={id}
						checked={checked}
						disabled={props.disabled}
						aria-describedby={
							props.description ? `${id}-description` : undefined
						}
						onCheckedChange={(value) => onCheckedChange(value === true)}
					/>
				</div>
			}
		/>
	);
}
