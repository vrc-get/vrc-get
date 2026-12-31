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
import { ActionSetting } from "@/components/settings/ActionSetting";
import { CheckboxSetting } from "@/components/settings/CheckboxSetting";
import { SettingsSection } from "@/components/settings/SettingsSection";
import { commands } from "@/lib/bindings";
import { tc } from "@/lib/i18n";
import { environmentGetSettings } from "@/lib/settings/queries";
import { useSettingMutation } from "@/lib/settings/use-setting-mutation";
import { toastSuccess, toastThrownError } from "@/lib/toast";

export function PackageSettings() {
	const { data: settings } = useSuspenseQuery(environmentGetSettings);
	const queryClient = useQueryClient();
	const prerelease = useSettingMutation(
		"show_prerelease_packages",
		commands.environmentSetShowPrereleasePackages,
	);
	const refreshRepositories = async () => {
		await Promise.all([
			queryClient.invalidateQueries({ queryKey: ["environmentPackages"] }),
			queryClient.invalidateQueries({
				queryKey: ["environmentRepositoriesInfo"],
			}),
		]);
	};
	const official = useSettingMutation(
		"use_official_repository",
		commands.environmentSetUseOfficialRepository,
		{ onSettled: refreshRepositories },
	);
	const curated = useSettingMutation(
		"use_curated_repository",
		commands.environmentSetUseCuratedRepository,
		{ onSettled: refreshRepositories },
	);
	const clearPackageCache = useMutation({
		mutationFn: () => commands.environmentClearPackageCache(),
		onError: toastThrownError,
		onSuccess: () => {
			toastSuccess(tc("settings:toast:package cache cleared"));
		},
		onSettled: async () => {
			await queryClient.invalidateQueries({
				queryKey: ["environmentPackages"],
			});
		},
	});
	return (
		<>
			<SettingsSection title={tc("settings:package management")}>
				<CheckboxSetting
					title={tc("settings:show prerelease")}
					description={tc("settings:show prerelease description")}
					checked={settings.show_prerelease_packages}
					disabled={prerelease.isPending}
					onCheckedChange={prerelease.mutate}
				/>
				<ActionSetting
					title={tc("settings:package cache")}
					variant="secondary"
					actionLabel={tc("settings:clear package cache")}
					onClick={() => clearPackageCache.mutate()}
					pending={clearPackageCache.isPending}
				/>
			</SettingsSection>
			<SettingsSection
				title={tc("settings:experimental features")}
				description={tc("settings:experimental features description")}
			>
				<CheckboxSetting
					title={tc("settings:disable official repository")}
					checked={!settings.use_official_repository}
					disabled={official.isPending}
					onCheckedChange={(disabled) => official.mutate(!disabled)}
				/>
				<CheckboxSetting
					title={tc("settings:disable curated repository")}
					checked={!settings.use_curated_repository}
					disabled={curated.isPending}
					onCheckedChange={(disabled) => curated.mutate(!disabled)}
				/>
			</SettingsSection>
		</>
	);
}
