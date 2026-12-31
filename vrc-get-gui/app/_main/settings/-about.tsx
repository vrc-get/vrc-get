/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

import { useSuspenseQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { useTranslation } from "react-i18next";
import { ExternalLink } from "@/components/ExternalLink";
import { CheckboxSetting } from "@/components/settings/CheckboxSetting";
import { InfoSetting } from "@/components/settings/InfoSetting";
import { SettingsSection } from "@/components/settings/SettingsSection";
import { Button } from "@/components/ui/button";
import { commands } from "@/lib/bindings";
import { checkForUpdateAndShowResult } from "@/lib/check-for-update";
import globalInfo from "@/lib/global-info";
import { tc } from "@/lib/i18n";
import { environmentGetSettings } from "@/lib/settings/queries";
import { useSettingMutation } from "@/lib/settings/use-setting-mutation";
import { toastThrownError } from "@/lib/toast";
import { cn } from "@/lib/utils";

export function AboutSettings() {
	const { t } = useTranslation();
	const reportIssue = async () => {
		const url = new URL("https://github.com/vrc-get/vrc-get/issues/new");
		url.searchParams.append("labels", "bug,vrc-get-gui");
		url.searchParams.append("template", "01_gui_bug-report.yml");
		url.searchParams.append("os", `${globalInfo.osInfo} - ${globalInfo.arch}`);
		url.searchParams.append("webview-version", `${globalInfo.webviewVersion}`);
		let version = globalInfo.version ?? "unknown";
		if (globalInfo.commitHash) {
			version += ` (${globalInfo.commitHash})`;
		} else {
			version += " (unknown commit)";
		}
		url.searchParams.append("version", version);

		await commands.utilOpenUrl(url.toString()).catch(toastThrownError);
	};
	return (
		<>
			<SettingsSection
				title={`ALCOM ${globalInfo.version ?? ""}`}
				actions={
					<>
						<Button
							variant="secondary"
							className={cn(
								"h-auto min-h-9 min-w-0 max-w-full shrink py-1.5",
								"text-center wrap-anywhere whitespace-normal normal-case",
								"compact:h-auto compact:min-h-8 @max-settings-row:px-2",
							)}
							onClick={reportIssue}
						>
							<ExternalLink>{tc("settings:button:open issue")}</ExternalLink>
						</Button>
						{globalInfo.checkForUpdates && (
							<Button
								className={cn(
									"h-auto min-h-9 min-w-0 max-w-full shrink py-1.5",
									"text-center wrap-anywhere whitespace-normal normal-case",
									"compact:h-auto compact:min-h-8 @max-settings-row:px-2",
								)}
								onClick={checkForUpdateAndShowResult}
							>
								{tc("settings:check update")}
							</Button>
						)}
					</>
				}
			>
				{globalInfo.checkForUpdates && <ReleaseChannelSetting />}
				<p className="py-3 compact:py-2 whitespace-normal">
					{tc(
						"settings:licenses description",
						{},
						{
							components: {
								l: (
									<Link
										data-slot="setting-item"
										to="/settings/licenses"
										aria-label={t("settings:licenses")}
										className="underline"
									/>
								),
							},
						},
					)}
				</p>
			</SettingsSection>
			<FilesAndDirectories />
			<SettingsSection title={tc("settings:system information")}>
				<dl className="py-2">
					<InfoSetting title={tc("settings:os")} value={globalInfo.osInfo} />
					<InfoSetting
						title={tc("settings:architecture")}
						value={globalInfo.arch}
					/>
					<InfoSetting
						title={tc("settings:webview version")}
						value={globalInfo.webviewVersion}
					/>
					<InfoSetting
						title={tc("settings:alcom version")}
						value={globalInfo.version}
					/>
					<InfoSetting
						title={tc("settings:alcom commit hash")}
						value={globalInfo.commitHash}
					/>
				</dl>
			</SettingsSection>
		</>
	);
}

function ReleaseChannelSetting() {
	const { data: settings } = useSuspenseQuery(environmentGetSettings);
	const channel = useSettingMutation(
		"release_channel",
		commands.environmentSetReleaseChannel,
	);
	return (
		<CheckboxSetting
			title={tc("settings:receive beta updates")}
			description={tc("settings:beta updates description")}
			checked={settings.release_channel === "beta"}
			disabled={channel.isPending}
			onCheckedChange={(enabled) => channel.mutate(enabled ? "beta" : "stable")}
		/>
	);
}

function FilesAndDirectories() {
	const links = [
		{
			path: "settings.json",
			title: "settings:button:open settings.json",
		},
		{
			path: "vrc-get/gui-config.json",
			title: "settings:button:open gui config.json",
		},
		{
			path: "vrc-get/gui-logs",
			title: "settings:button:open logs",
		},
		{
			path: "Templates",
			title: "settings:button:open vcc templates",
			create: true,
		},
	];
	return (
		<SettingsSection
			title={tc("settings:files and directories")}
			description={tc("settings:files and directories:description")}
		>
			<div
				data-slot="settings-actions"
				className="grid grid-cols-1 @settings-row:grid-cols-2 gap-2 py-3 compact:py-2"
			>
				{links.map(({ path, title, create }) => (
					<Button
						key={path}
						variant="secondary"
						className={cn(
							"h-auto min-h-9 min-w-0 max-w-full shrink py-1.5",
							"text-center wrap-anywhere whitespace-normal normal-case",
							"compact:h-auto compact:min-h-8 @max-settings-row:px-2",
						)}
						onClick={() =>
							commands
								.utilOpen(
									`${globalInfo.vpmHomeFolder}/${path}`,
									create ? "CreateFolderIfNotExists" : "ErrorIfNotExists",
								)
								.catch(toastThrownError)
						}
					>
						<ExternalLink>{tc(title)}</ExternalLink>
					</Button>
				))}
			</div>
		</SettingsSection>
	);
}
