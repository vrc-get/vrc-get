/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

import { ActionSetting } from "@/components/settings/ActionSetting";
import { SelectSetting } from "@/components/settings/SelectSetting";
import { SettingsSection } from "@/components/settings/SettingsSection";
import { commands, type TauriEnvironmentSettings } from "@/lib/bindings";
import { openSingleDialog } from "@/lib/dialog";
import globalInfo from "@/lib/global-info";
import { tc } from "@/lib/i18n";
import { useSettingMutation } from "@/lib/settings/use-setting-mutation";
import { toastThrownError } from "@/lib/toast";
import { LaunchArgumentsEditDialogBody } from "./-arguments-dialog";
import { EnvironmentVariablesEditDialogBody } from "./-environment-dialog";

export function LaunchSection({
	settings,
}: {
	settings: TauriEnvironmentSettings;
}) {
	const unityArgs = settings.default_unity_arguments;
	const args = unityArgs ?? globalInfo.defaultUnityArguments;
	const env = settings.unity_environment_variables;
	const action = settings.libxml2_missing_action;
	const setAction = useSettingMutation(
		"libxml2_missing_action",
		commands.environmentSetLibxml2MissingAction,
	);
	return (
		<SettingsSection title={tc("settings:launching unity")}>
			<ActionSetting
				title={tc("settings:default unity arguments")}
				description={tc("settings:default unity arguments description")}
				actionLabel={tc("general:button:edit")}
				onClick={() =>
					openSingleDialog(LaunchArgumentsEditDialogBody, { unityArgs }).catch(
						toastThrownError,
					)
				}
			>
				{args.length === 0 ? (
					<p className="mt-2 text-sm text-muted-foreground">
						{tc("projects:empty command line arguments")}
					</p>
				) : (
					<ol className="mt-2 rounded-md bg-muted p-2 text-sm font-mono select-text whitespace-pre-wrap wrap-anywhere">
						{args.map((arg, i) => (
							// biome-ignore lint/suspicious/noArrayIndexKey: Arguments are ordered and can repeat.
							<li key={i}>{arg}</li>
						))}
					</ol>
				)}
			</ActionSetting>
			<ActionSetting
				title={tc("settings:unity environment variables")}
				description={tc("settings:unity environment variables description")}
				actionLabel={tc("general:button:edit")}
				onClick={() =>
					openSingleDialog(EnvironmentVariablesEditDialogBody, { env }).catch(
						toastThrownError,
					)
				}
			>
				{Object.keys(env).length === 0 ? (
					<p className="mt-2 text-sm text-muted-foreground">
						{tc("settings:no environment variables")}
					</p>
				) : (
					<dl className="mt-2 divide-y rounded-md bg-muted px-2 text-sm font-mono select-text wrap-anywhere">
						{Object.entries(env).map(([name, value]) => (
							<div key={name} className="grid grid-cols-3 gap-2 py-1.5">
								<dt>{name}</dt>
								<dd className="col-span-2 whitespace-pre-wrap">{value}</dd>
							</div>
						))}
					</dl>
				)}
			</ActionSetting>
			{globalInfo.osType === "Linux" && (
				<SelectSetting
					title={tc("settings:libxml2 missing action")}
					description={tc("settings:libxml2 missing action description")}
					value={action}
					onValueChange={setAction.mutate}
					disabled={setAction.isPending}
					options={[
						{ value: "Ask", label: tc("settings:libxml2 missing action:ask") },
						...(settings.libxml2_bundled_available || action === "UseBundled"
							? [
									{
										value: "UseBundled" as const,
										label: tc("settings:libxml2 missing action:use bundled"),
									},
								]
							: []),
						{
							value: "Ignore",
							label: tc("settings:libxml2 missing action:ignore"),
						},
					]}
				/>
			)}
		</SettingsSection>
	);
}
