/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

import {
	useMutation,
	useQueryClient,
	useSuspenseQuery,
} from "@tanstack/react-query";
import {
	BackupPathWarnings,
	ProjectPathWarnings,
	ProjectSyncModeWarning,
	useBackupFormatSetting,
} from "@/components/common-setting-parts";
import { CheckboxSetting } from "@/components/settings/CheckboxSetting";
import { PathSetting } from "@/components/settings/PathSetting";
import { SelectSetting } from "@/components/settings/SelectSetting";
import { SettingsSection } from "@/components/settings/SettingsSection";
import { assertNever } from "@/lib/assert-never";
import { commands } from "@/lib/bindings";
import { tc } from "@/lib/i18n";
import { environmentGetSettings } from "@/lib/settings/queries";
import { useSettingMutation } from "@/lib/settings/use-setting-mutation";
import { toastError, toastSuccess, toastThrownError } from "@/lib/toast";

export function ProjectSettings() {
	return (
		<>
			<ProjectSection />
			<BackupSection />
		</>
	);
}

function useDirectory(
	path: string,
	pick: typeof commands.environmentPickProjectBackupPath,
	successMessage: string,
) {
	const client = useQueryClient();
	const picker = useMutation({
		mutationFn: () => pick(),
		onError: toastThrownError,
		onSuccess: (result) => {
			switch (result.type) {
				case "NoFolderSelected":
					break;
				case "InvalidSelection":
					toastError(tc("general:toast:invalid directory"));
					break;
				case "Successful":
					toastSuccess(tc(successMessage));
					break;
				default:
					assertNever(result);
			}
		},
		onSettled: () => client.invalidateQueries(environmentGetSettings),
	});
	return {
		path,
		onSelect: () => picker.mutate(),
		disabled: picker.isPending,
		onOpen: () =>
			commands
				.utilOpen(path, "CreateFolderIfNotExists")
				.catch(toastThrownError),
	};
}

function ProjectSection() {
	const { data: settings } = useSuspenseQuery(environmentGetSettings);
	const directory = useDirectory(
		settings.default_project_path,
		commands.environmentPickProjectDefaultPath,
		"settings:toast:default project path updated",
	);
	const sync = useSettingMutation(
		"project_list_sync_mode",
		commands.environmentSetProjectListSyncMode,
	);
	return (
		<SettingsSection title={tc("settings:project management")}>
			<PathSetting
				{...directory}
				title={tc("settings:default project path")}
				description={tc("settings:default project path description")}
				warning={<ProjectPathWarnings projectPath={directory.path} />}
			/>
			<SelectSetting
				title={tc("settings:projects:sync-mode")}
				description={tc("settings:projects:sync-mode:description")}
				value={settings.project_list_sync_mode}
				disabled={sync.isPending}
				onValueChange={sync.mutate}
				options={[
					{
						value: "ProjectsUnion",
						label: tc("settings:projects:sync-mode:ProjectsUnion"),
					},
					{
						value: "AskForUser",
						label: tc("settings:projects:sync-mode:AskForUser"),
					},
					{
						value: "TrustLitedb",
						label: tc("settings:projects:sync-mode:TrustLitedb"),
					},
				]}
				warning={
					<ProjectSyncModeWarning
						projectListSyncMode={settings.project_list_sync_mode}
					/>
				}
			/>
		</SettingsSection>
	);
}

function BackupSection() {
	const { data: settings } = useSuspenseQuery(environmentGetSettings);
	const directory = useDirectory(
		settings.project_backup_path,
		commands.environmentPickProjectBackupPath,
		"settings:toast:backup path updated",
	);
	const format = useBackupFormatSetting(settings.backup_format);
	const exclude = useSettingMutation(
		"exclude_vpm_packages_from_backup",
		commands.environmentSetExcludeVpmPackagesFromBackup,
	);
	return (
		<SettingsSection title={tc("projects:backup")}>
			<PathSetting
				{...directory}
				title={tc("settings:backup:path")}
				description={tc("settings:backup:path description")}
				warning={<BackupPathWarnings backupPath={directory.path} />}
			/>
			<SelectSetting
				{...format}
				title={tc("settings:backup:format")}
				description={tc("settings:backup:format description")}
			/>
			<CheckboxSetting
				title={tc("settings:backup:exclude vpm packages from backup")}
				description={tc(
					"settings:backup:exclude vpm packages from backup description",
				)}
				checked={settings.exclude_vpm_packages_from_backup}
				disabled={exclude.isPending}
				onCheckedChange={exclude.mutate}
			/>
		</SettingsSection>
	);
}
