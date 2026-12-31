/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

import { type ReactNode, useId } from "react";
import {
	Select,
	SelectContent,
	SelectItem,
	SelectTrigger,
	SelectValue,
} from "@/components/ui/select";
import { SettingItem, type SettingProps } from "./SettingItem";

interface SelectOptions<T extends string> {
	value: T | undefined;
	options: readonly { value: T; label: ReactNode; disabled?: boolean }[];
	onValueChange: (value: T) => void;
	disabled?: boolean;
}

export function SettingSelectControl<T extends string>({
	value,
	options,
	onValueChange,
	disabled,
	id,
	describedBy,
}: SelectOptions<T> & { id?: string; describedBy?: string }) {
	return (
		<Select
			value={value ?? ""}
			disabled={disabled}
			onValueChange={(next) => {
				const option = options.find((o) => o.value === next);
				if (option) onValueChange(option.value);
			}}
		>
			<SelectTrigger
				id={id}
				aria-describedby={describedBy}
				className="min-w-0 h-auto min-h-9 py-1.5 text-left whitespace-normal compact:h-auto compact:min-h-8 *:data-[slot=select-value]:line-clamp-none"
			>
				<SelectValue />
			</SelectTrigger>
			<SelectContent className="max-w-[min(32rem,90vw)]">
				{options.map((option) => (
					<SelectItem
						key={option.value}
						value={option.value}
						disabled={option.disabled}
					>
						{option.label}
					</SelectItem>
				))}
			</SelectContent>
		</Select>
	);
}

export function SelectSetting<T extends string>({
	value,
	options,
	onValueChange,
	...props
}: SettingProps & SelectOptions<T>) {
	const id = useId();
	return (
		<SettingItem
			{...props}
			controlId={id}
			control={
				<div className="w-full min-w-0 @[35rem]:w-68 @[35rem]:max-w-1/2 @[35rem]:shrink-0 compact:@[35rem]:w-60">
					<SettingSelectControl
						id={id}
						describedBy={props.description ? `${id}-description` : undefined}
						value={value}
						options={options}
						onValueChange={onValueChange}
						disabled={props.disabled}
					/>
				</div>
			}
		/>
	);
}
