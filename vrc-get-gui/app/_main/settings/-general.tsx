/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

import { useMutation, useSuspenseQuery } from "@tanstack/react-query";
import { CheckboxSetting } from "@/components/settings/CheckboxSetting";
import { SelectSetting } from "@/components/settings/SelectSetting";
import { SettingsSection } from "@/components/settings/SettingsSection";
import { Button } from "@/components/ui/button";
import { commands } from "@/lib/bindings";
import globalInfo from "@/lib/global-info";
import { tc } from "@/lib/i18n";
import { environmentGetSettings } from "@/lib/settings/queries";
import {
	useGuiAnimationSetting,
	useGuiCompactSetting,
	useLanguageSetting,
	useThemeSetting,
} from "@/lib/settings/use-appearance";
import { useSettingMutation } from "@/lib/settings/use-setting-mutation";
import { toastSuccess, toastThrownError } from "@/lib/toast";
import { cn } from "@/lib/utils";

export function GeneralSettings() {
	return (
		<>
			<AppearanceSection />
			{globalInfo.shouldInstallDeepLink && <SystemIntegrationSection />}
		</>
	);
}

function AppearanceSection() {
	const language = useLanguageSetting();
	const theme = useThemeSetting();
	const animation = useGuiAnimationSetting();
	const compact = useGuiCompactSetting();
	return (
		<SettingsSection title={tc("settings:appearance")}>
			<SelectSetting title={tc("settings:language")} {...language} />
			<SelectSetting title={tc("settings:theme")} {...theme} />
			<CheckboxSetting
				title={tc("settings:gui animation")}
				description={tc("settings:gui animation description")}
				{...animation}
			/>
			<CheckboxSetting
				title={tc("settings:gui compact")}
				description={tc("settings:gui compact description")}
				{...compact}
			/>
		</SettingsSection>
	);
}

function SystemIntegrationSection() {
	const { data: settings } = useSuspenseQuery(environmentGetSettings);
	const protocol = useSettingMutation(
		"use_alcom_for_vcc_protocol",
		commands.environmentSetUseAlcomForVccProtocol,
	);
	const registersAlcomScheme = globalInfo.registersAlcomScheme;

	const installVccProtocol = useMutation({
		mutationFn: () => commands.deepLinkInstallVcc(),
		onSuccess: () => {
			toastSuccess(
				tc(
					registersAlcomScheme
						? "settings:toast:vcc and alcom scheme installed"
						: "settings:toast:vcc scheme installed",
				),
			);
		},
		onError: toastThrownError,
	});
	return (
		<SettingsSection title={tc("settings:system integration")}>
			<CheckboxSetting
				title={tc(
					registersAlcomScheme
						? "settings:register vcc and alcom scheme handlers"
						: "settings:use alcom for vcc scheme",
				)}
				description={tc(
					registersAlcomScheme
						? "settings:register vcc and alcom scheme handlers description"
						: [
								"settings:use vcc scheme description",
								"settings:vcc scheme description",
							],
				)}
				checked={settings.use_alcom_for_vcc_protocol}
				disabled={protocol.isPending}
				onCheckedChange={protocol.mutate}
				action={
					<Button
						variant="secondary"
						className={cn(
							"h-auto min-h-9 min-w-0 max-w-full shrink py-1.5",
							"text-center wrap-anywhere whitespace-normal normal-case",
							"compact:h-auto compact:min-h-8 @max-settings-row:px-2",
						)}
						disabled={
							!settings.use_alcom_for_vcc_protocol ||
							protocol.isPending ||
							installVccProtocol.isPending
						}
						onClick={() => installVccProtocol.mutate()}
					>
						{tc("settings:register vcc scheme now")}
					</Button>
				}
			/>
		</SettingsSection>
	);
}
