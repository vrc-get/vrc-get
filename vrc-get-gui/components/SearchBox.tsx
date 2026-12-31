/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

import { Search } from "lucide-react";
import type React from "react";
import { useTranslation } from "react-i18next";
import { Input } from "@/components/ui/input";
import { cn } from "@/lib/utils";

type SearchBoxProps = React.ComponentProps<"input"> & {
	inputClassName?: string;
	iconClassName?: string;
};

export const SearchBox = function SearchBox({
	className,
	inputClassName,
	iconClassName,
	...props
}: SearchBoxProps) {
	const { t } = useTranslation();

	return (
		<div className={cn(`relative flex gap-2 h-9 compact:h-8`, className)}>
			<Input
				placeholder={t("search:placeholder")}
				{...props}
				type="search"
				className={cn(
					"w-full placeholder:text-primary focus:border-primary pl-9 placeholder:opacity-100 h-full compact:h-full",
					inputClassName,
				)}
			/>
			<Search
				className={cn(
					"pointer-events-none absolute! left-4 top-[calc(50%-7px)]",
					iconClassName,
				)}
				width={13}
				height={14}
			/>
		</div>
	);
};
