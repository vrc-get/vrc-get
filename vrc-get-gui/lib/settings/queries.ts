/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

import { queryOptions } from "@tanstack/react-query";
import { commands } from "@/lib/bindings";

export const environmentGetSettings = queryOptions({
	queryKey: ["environmentGetSettings"],
	queryFn: commands.environmentGetSettings,
	networkMode: "always",
});

export const environmentLanguage = queryOptions({
	queryKey: ["environmentLanguage"],
	queryFn: commands.environmentLanguage,
});

export const environmentTheme = queryOptions({
	queryKey: ["environmentTheme"],
	queryFn: commands.environmentTheme,
});

export const environmentGuiAnimation = queryOptions({
	queryKey: ["environmentGuiAnimation"],
	queryFn: commands.environmentGuiAnimation,
	initialData: true, // default value
});

export const environmentGuiCompact = queryOptions({
	queryKey: ["environmentGuiCompact"],
	queryFn: commands.environmentGuiCompact,
	initialData: false, // default value
});
