/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

import { ExternalLink as LucideExternalLink } from "lucide-react";
import type React from "react";
import { commands } from "@/lib/bindings";
import { cn } from "@/lib/utils";

export function ExternalLink({
	children,
	className,
	href,
}: {
	children: React.ReactNode;
	className?: string;
	href?: string;
}): React.JSX.Element {
	if (!href) {
		return (
			<span
				className={cn(
					"inline-flex items-center justify-center gap-1",
					className,
				)}
			>
				<span>{children}</span>
				<LucideExternalLink className="size-[1.1em] shrink-0" />
			</span>
		);
	}
	return (
		<a
			className={cn(className, "underline inline")}
			type={"button"}
			href={href}
			onClick={() => commands.utilOpenUrl(href)}
		>
			{children}
			<LucideExternalLink className="inline ml-1 size-[1.1em] align-text-top" />
		</a>
	);
}
