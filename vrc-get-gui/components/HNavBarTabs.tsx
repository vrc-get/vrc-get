/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

import { Slot } from "radix-ui";
import type { ComponentProps, ReactElement } from "react";
import { cn } from "@/lib/utils";

export function HNavBarTabs({ className, ...props }: ComponentProps<"nav">) {
	// Keep the tab row within the navbar's h-9 content area in both modes.
	return (
		<nav
			className={cn(
				"grid grid-flow-col auto-cols-[minmax(max-content,1fr)] gap-1.5 bg-secondary p-1 rounded-md -m-1 compact:m-0 compact:py-0.5",
				className,
			)}
			{...props}
		/>
	);
}

export function HNavBarTab({
	active,
	children,
}: {
	active: boolean;
	children: ReactElement;
}) {
	return (
		<Slot.Root
			className={cn(
				"cursor-pointer px-3 py-1.5 min-h-9 font-bold hover:bg-background rounded-sm text-center compact:min-h-8 compact:py-1 flex items-center justify-center",
				active && "bg-background",
			)}
		>
			{children}
		</Slot.Root>
	);
}
