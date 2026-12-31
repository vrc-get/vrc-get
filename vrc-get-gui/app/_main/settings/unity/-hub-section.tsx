/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { WarningMessage } from "@/components/common-setting-parts";
import { PathSetting } from "@/components/settings/PathSetting";
import { SelectSetting } from "@/components/settings/SelectSetting";
import { SettingsSection } from "@/components/settings/SettingsSection";
import { assertNever } from "@/lib/assert-never";
import { commands, type TauriEnvironmentSettings } from "@/lib/bindings";
import { tc } from "@/lib/i18n";
import { environmentGetSettings } from "@/lib/settings/queries";
import { useSettingMutation } from "@/lib/settings/use-setting-mutation";
import { toastError, toastSuccess, toastThrownError } from "@/lib/toast";

export function UnityHubSection({
	settings,
	onHubChanged,
}: {
	settings: TauriEnvironmentSettings;
	onHubChanged: () => void;
}) {
	const { t } = useTranslation();
	const method = settings.unity_hub_access_method;
	const client = useQueryClient();
	const setMethod = useSettingMutation(
		"unity_hub_access_method",
		commands.environmentSetUnityHubAccessMethod,
	);
	const pick = useMutation({
		mutationFn: () => commands.environmentPickUnityHub(),
		onError: toastThrownError,
		onSuccess: async (result) => {
			switch (result.type) {
				case "NoFolderSelected":
					break;
				case "InvalidSelection":
					toastError(tc("settings:toast:not unity hub"));
					break;
				case "Successful":
					toastSuccess(tc("settings:toast:unity hub path updated"));
					await client.invalidateQueries(environmentGetSettings);
					onHubChanged();
					break;
				default:
					assertNever(result);
			}
		},
	});
	return (
		<SettingsSection title="Unity Hub">
			<PathSetting
				title={tc("settings:unity hub path")}
				path={settings.unity_hub}
				notFoundMessage={t("settings:unity hub not found")}
				onSelect={() => pick.mutate()}
				disabled={pick.isPending}
			/>
			<SelectSetting
				title={tc("settings:unity hub access method")}
				description={tc("settings:unity hub access method description")}
				value={method}
				disabled={setMethod.isPending}
				onValueChange={setMethod.mutate}
				options={[
					{
						value: "ReadConfig",
						label: tc("settings:unity hub access method:read config"),
					},
					{
						value: "CallHub",
						label: tc("settings:unity hub access method:call hub"),
					},
					{
						value: "CallCli",
						label: tc("settings:unity hub access method:call cli"),
					},
				]}
				warning={
					method !== "ReadConfig" && (
						<WarningMessage>
							{tc(
								method === "CallHub"
									? "settings:unity hub access method:warning:call hub"
									: "settings:unity hub access method:warning:call cli",
							)}
						</WarningMessage>
					)
				}
			/>
			{method === "CallCli" && (
				<PathSetting
					title={tc("settings:unity cli path")}
					path={settings.unity_cli}
					notFoundMessage={t("settings:unity cli not found")}
				/>
			)}
		</SettingsSection>
	);
}
