/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

import type { ReactNode } from "react";
import { ExternalLink } from "@/components/ExternalLink";
import { Button } from "@/components/ui/button";
import { tc } from "@/lib/i18n";
import { SettingItem, type SettingProps } from "./SettingItem";

export function PathSetting({
	path,
	notFoundMessage,
	onSelect,
	onOpen,
	description,
	...props
}: SettingProps & {
	path: string | null;
	notFoundMessage?: ReactNode;
	onSelect?: () => void;
	onOpen?: () => void;
}) {
	return (
		<SettingItem
			{...props}
			description={
				<>
					{description}
					<div className="mt-1 select-text font-path text-foreground">
						{path || (
							<span className="text-destructive">{notFoundMessage}</span>
						)}
					</div>
				</>
			}
			control={
				(onOpen || onSelect) && (
					<div className="flex max-w-full flex-wrap items-center justify-end gap-2">
						{onOpen && (
							<Button
								variant="secondary"
								disabled={!path || props.disabled}
								onClick={onOpen}
							>
								<ExternalLink>
									{tc("general:button:open location")}
								</ExternalLink>
							</Button>
						)}
						{onSelect && (
							<Button
								variant="secondary"
								disabled={props.disabled}
								onClick={onSelect}
							>
								{tc("general:button:select")}
							</Button>
						)}
					</div>
				)
			}
		/>
	);
}
