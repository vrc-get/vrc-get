/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

import { CircleAlert } from "lucide-react";
import type React from "react";
import { useId } from "react";
import { SettingSelectControl } from "@/components/settings/SelectSetting";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Input } from "@/components/ui/input";
import { commands, type TauriSyncWithLitedbMode } from "@/lib/bindings";
import { useGlobalInfo } from "@/lib/global-info";
import { tc } from "@/lib/i18n";
import {
	useGuiAnimationSetting,
	useGuiCompactSetting,
	useLanguageSetting,
	useThemeSetting,
} from "@/lib/settings/use-appearance";
import { useSettingMutation } from "@/lib/settings/use-setting-mutation";
import { toastThrownError } from "@/lib/toast";

export function LanguageSelector() {
	const id = useId();
	const language = useLanguageSetting();
	return (
		<label className="flex items-center" htmlFor={id}>
			<span className="text-lg">
				{tc("settings:language")}
				{": "}
			</span>
			<SettingSelectControl id={id} {...language} />
		</label>
	);
}

export function ThemeSelector() {
	const id = useId();
	const theme = useThemeSetting();
	return (
		<label className="flex items-center" htmlFor={id}>
			<span className="text-lg">
				{tc("settings:theme")}
				{": "}
			</span>
			<SettingSelectControl id={id} {...theme} />
		</label>
	);
}

export function GuiAnimationSwitch() {
	const animation = useGuiAnimationSetting();
	return (
		<div>
			<label className={"flex items-center gap-2"}>
				<Checkbox
					checked={animation.checked}
					disabled={animation.disabled}
					onCheckedChange={(e) => animation.onCheckedChange(e === true)}
				/>
				{tc("settings:gui animation")}
			</label>
			<p className={"text-sm whitespace-normal"}>
				{tc("settings:gui animation description")}
			</p>
		</div>
	);
}

export function GuiCompactSwitch() {
	const compact = useGuiCompactSetting();
	return (
		<div>
			<label className={"flex items-center gap-2"}>
				<Checkbox
					checked={compact.checked}
					disabled={compact.disabled}
					onCheckedChange={(e) => compact.onCheckedChange(e === true)}
				/>
				{tc("settings:gui compact")}
			</label>
			<p className={"text-sm whitespace-normal"}>
				{tc("settings:gui compact description")}
			</p>
		</div>
	);
}

export function FilePathRow({
	path,
	notFoundMessage,
	pick,
	withOpen = true,
}: {
	path: string;
	notFoundMessage?: string;
	pick?: () => void;
	withOpen?: boolean;
}) {
	const openFolder = async () => {
		try {
			await commands.utilOpen(path, "CreateFolderIfNotExists");
		} catch (e) {
			console.error(e);
			toastThrownError(e);
		}
	};

	return (
		<div className={"flex gap-2 items-center"}>
			{!path && notFoundMessage ? (
				<Input
					className="flex-auto text-destructive"
					value={notFoundMessage}
					disabled
				/>
			) : (
				<Input className="flex-auto" value={path} disabled />
			)}
			{pick && (
				<Button className={"flex-none px-4"} onClick={pick}>
					{tc("general:button:select")}
				</Button>
			)}
			{withOpen && (
				<Button className={"flex-none px-4"} onClick={openFolder}>
					{tc("general:button:open location")}
				</Button>
			)}
		</div>
	);
}

export function ProjectPathWarnings({ projectPath }: { projectPath: string }) {
	const globalInfo = useGlobalInfo();
	const isWindows = globalInfo.osType === "WindowsNT";
	const hasNonAscii = isWindows && projectPath.match(/[^\x20-\x7F]/);
	const hasWhitespace = projectPath.includes(" ");
	const inAppData = !!(
		isWindows &&
		globalInfo.appData &&
		projectPath.startsWith(globalInfo.appData)
	);
	if (!hasWhitespace && !hasNonAscii && !inAppData) return null;

	return (
		<div className="flex flex-col gap-1">
			{hasWhitespace && (
				<WarningMessage>{tc("settings:warning:whitespace")}</WarningMessage>
			)}
			{hasNonAscii && (
				<WarningMessage>{tc("settings:warning:non-ascii")}</WarningMessage>
			)}
			{inAppData && (
				<WarningMessage>{tc("settings:warning:in-app-data")}</WarningMessage>
			)}
		</div>
	);
}

export function BackupPathWarnings({ backupPath }: { backupPath: string }) {
	const globalInfo = useGlobalInfo();
	const isWindows = globalInfo.osType === "WindowsNT";
	const inAppData = !!(
		isWindows &&
		globalInfo.appData &&
		backupPath.startsWith(globalInfo.appData)
	);
	if (!inAppData) return null;
	return <WarningMessage>{tc("settings:warning:in-app-data")}</WarningMessage>;
}

export function WarningMessage({ children }: { children: React.ReactNode }) {
	return (
		<div className={"flex items-center gap-2"}>
			<div className="grow-0 shrink-0">
				<CircleAlert className="text-warning w-5 h-5" />
			</div>
			<p className={"whitespace-normal text-sm"}>{children}</p>
		</div>
	);
}

export function useBackupFormatSetting(backupFormat: string) {
	const change = useSettingMutation(
		"backup_format",
		commands.environmentSetBackupFormat,
	);
	return {
		value: backupFormat,
		disabled: change.isPending,
		onValueChange: change.mutate,
		options: [
			{ value: "default", label: tc("settings:backup:format:default") },
			{ value: "zip-store", label: tc("settings:backup:format:zip-store") },
			{ value: "zip-fast", label: tc("settings:backup:format:zip-fast") },
			{ value: "zip-best", label: tc("settings:backup:format:zip-best") },
		],
	};
}

export function BackupFormatSelect({ backupFormat }: { backupFormat: string }) {
	const props = useBackupFormatSetting(backupFormat);
	return <SettingSelectControl {...props} />;
}

export function ProjectSyncModeWarning({
	projectListSyncMode,
}: {
	projectListSyncMode: TauriSyncWithLitedbMode;
}) {
	if (projectListSyncMode === "AskForUser") return null;
	return (
		<div className="flex flex-col gap-1">
			{projectListSyncMode === "ProjectsUnion" && (
				<WarningMessage>
					{tc("settings:projects:sync-mode:warning:ProjectsUnion")}
				</WarningMessage>
			)}
			{projectListSyncMode === "TrustLitedb" && (
				<WarningMessage>
					{tc("settings:projects:sync-mode:warning:TrustLitedb")}
				</WarningMessage>
			)}
		</div>
	);
}
