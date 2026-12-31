/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

import { useId } from "react";
import { ExternalLink } from "@/components/ExternalLink";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { tc } from "@/lib/i18n";
import { cn } from "@/lib/utils";
import { SettingItem, type SettingProps } from "./SettingItem";

export function PathSetting({
	path,
	notFoundMessage = "",
	onSelect,
	onOpen,
	disabled,
	...props
}: SettingProps & {
	path: string | null;
	notFoundMessage?: string;
	onSelect?: () => void;
	onOpen?: () => void;
}) {
	const id = useId();
	return (
		<SettingItem
			{...props}
			controlId={id}
			disabled
			stackOnNarrow={false}
			control={
				(onOpen || onSelect) && (
					<>
						{onOpen && (
							<Button
								variant="secondary"
								className={cn(
									"h-auto min-h-9 min-w-0 max-w-full shrink py-1.5",
									"text-center wrap-anywhere whitespace-normal normal-case",
									"compact:h-auto compact:min-h-8 @max-settings-row:px-2",
								)}
								disabled={!path || disabled}
								onClick={onOpen}
							>
								<ExternalLink>
									{tc("general:button:open location")}
								</ExternalLink>
							</Button>
						)}
						{onSelect && (
							<Button
								className={cn(
									"h-auto min-h-9 min-w-0 max-w-full shrink py-1.5",
									"text-center wrap-anywhere whitespace-normal normal-case",
									"compact:h-auto compact:min-h-8 @max-settings-row:px-2",
								)}
								disabled={disabled}
								onClick={onSelect}
							>
								{tc("general:button:select")}
							</Button>
						)}
					</>
				)
			}
		>
			<div className="mt-2" title={path || undefined}>
				<Input
					id={id}
					aria-describedby={props.description ? `${id}-description` : undefined}
					value={path || notFoundMessage}
					disabled
					className={cn(
						"bg-background text-ellipsis font-path disabled:opacity-100 dark:bg-background",
						path ? "text-foreground" : "text-destructive",
					)}
				/>
			</div>
		</SettingItem>
	);
}
