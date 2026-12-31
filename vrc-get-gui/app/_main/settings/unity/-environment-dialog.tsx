/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

import type React from "react";
import {
	ReorderableList,
	useReorderableList,
} from "@/components/ReorderableList";
import { Button } from "@/components/ui/button";
import { DialogFooter, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { commands } from "@/lib/bindings";
import type { DialogContext } from "@/lib/dialog";
import globalInfo from "@/lib/global-info";
import { tc, tt } from "@/lib/i18n";
import { useSettingMutation } from "@/lib/settings/use-setting-mutation";

export function EnvironmentVariablesEditDialogBody({
	env,
	dialog,
}: {
	env: { [key in string]: string };
	dialog: DialogContext<boolean>;
}) {
	const setEnv = useSettingMutation(
		"unity_environment_variables",
		commands.environmentSetUnityEnvironmentVariables,
		{
			onError: dialog.error,
			onSuccess: () => dialog.close(true),
		},
	);
	const emptyEnvironmentVariable = { name: "", value: "" };

	const list = useReorderableList({
		defaultValue: emptyEnvironmentVariable,
		defaultArray: () =>
			Object.entries(env).map(([name, value]) => ({ name, value })),
	});

	// names are case-insensitive on Windows
	const normalizeName =
		globalInfo.osType === "WindowsNT"
			? (name: string) => name.toUpperCase()
			: (name: string) => name;

	let errorMessage: React.ReactNode;
	if (list.value.some(({ name }) => name.length === 0)) {
		errorMessage = tc(
			"settings:hint:some environment variable names are empty",
		);
	} else if (list.value.some(({ name }) => /[=\0]/.test(name))) {
		errorMessage = tc(
			"settings:hint:environment variable name contains invalid char",
		);
	} else if (
		new Set(list.value.map(({ name }) => normalizeName(name))).size !==
		list.value.length
	) {
		errorMessage = tc("settings:hint:duplicated environment variable names");
	} else if (list.value.some(({ value }) => value.includes("\0"))) {
		errorMessage = tc(
			"settings:hint:environment variable value contains invalid char",
		);
	}

	return (
		<>
			<DialogTitle>{tc("settings:unity environment variables")}</DialogTitle>
			{/* TODO: use ScrollArea (I failed to use it inside dialog) */}
			<div className={"max-h-[50dvh] overflow-y-auto"}>
				{list.value.length > 0 ? (
					<table className={"w-full my-2"}>
						<ReorderableList
							context={list}
							renderItem={(variable, id) => (
								<div className={"flex gap-1"}>
									<Input
										value={variable.name}
										placeholder={tt("settings:environment variable name")}
										onChange={(e) =>
											list.update(id, (old) => ({
												...old,
												name: e.target.value,
											}))
										}
										className={"w-1/3"}
									/>
									<Input
										value={variable.value}
										placeholder={tt("settings:environment variable value")}
										onChange={(e) =>
											list.update(id, (old) => ({
												...old,
												value: e.target.value,
											}))
										}
										className={"flex-1"}
									/>
								</div>
							)}
						/>
					</table>
				) : (
					<div>
						{tc("settings:no environment variables")}
						<Button
							className={"m-2"}
							onClick={() => list.add(emptyEnvironmentVariable)}
						>
							{tc("general:button:add")}
						</Button>
					</div>
				)}
			</div>
			<div className={"text-destructive whitespace-normal"}>{errorMessage}</div>
			<DialogFooter>
				<Button onClick={() => dialog.close(false)} variant={"destructive"}>
					{tc("general:button:cancel")}
				</Button>
				<Button
					onClick={() =>
						void setEnv.mutate(
							Object.fromEntries(
								list.value.map(({ name, value }) => [name, value]),
							),
						)
					}
					disabled={errorMessage != null || setEnv.isPending}
				>
					{tc("general:button:save")}
				</Button>
			</DialogFooter>
		</>
	);
}
