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
import { ScrollableCardTable } from "@/components/ScrollableCardTable";
import { SettingsSection } from "@/components/settings/SettingsSection";
import { Button } from "@/components/ui/button";
import {
	Tooltip,
	TooltipContent,
	TooltipTrigger,
} from "@/components/ui/tooltip";
import { assertNever } from "@/lib/assert-never";
import { commands, type TauriEnvironmentSettings } from "@/lib/bindings";
import { tc, tt } from "@/lib/i18n";
import { environmentGetSettings } from "@/lib/settings/queries";
import { toastError, toastSuccess, toastThrownError } from "@/lib/toast";
import { cn } from "@/lib/utils";

export function UnityInstallations({
	paths,
	updating,
	onRefresh,
}: {
	paths: TauriEnvironmentSettings["unity_paths"];
	updating: boolean;
	onRefresh: () => void;
}) {
	const { t } = useTranslation();
	const queryClient = useQueryClient();
	const addUnity = useMutation({
		mutationFn: () => commands.environmentPickUnity(),
		onError: toastThrownError,
		onSuccess: (result) => {
			switch (result) {
				case "NoFolderSelected":
					// no-op
					break;
				case "InvalidSelection":
					toastError(tt("settings:toast:not unity"));
					break;
				case "AlreadyAdded":
					toastError(tt("settings:toast:unity already added"));
					break;
				case "Successful":
					toastSuccess(tt("settings:toast:unity added"));
					break;
				default:
					assertNever(result);
			}
		},
		onSettled: async () => {
			await queryClient.invalidateQueries(environmentGetSettings);
			await queryClient.invalidateQueries({
				queryKey: ["environmentUnityVersions"],
			});
		},
	});
	const disabled = updating || addUnity.isPending;
	return (
		<SettingsSection
			title={tc("settings:unity installations")}
			actions={
				<>
					<Tooltip>
						<TooltipTrigger asChild>
							<Button
								variant="secondary"
								className={cn(
									"h-auto min-h-9 min-w-0 max-w-full shrink py-1.5",
									"text-center wrap-anywhere whitespace-normal normal-case",
									"compact:h-auto compact:min-h-8 @max-settings-row:px-2",
								)}
								disabled={disabled}
								aria-label={t("settings:button:reload unity from unity hub")}
								aria-busy={updating}
								onClick={onRefresh}
							>
								{tc(
									updating
										? "general:loading..."
										: "settings:button:reload unity from unity hub",
								)}
							</Button>
						</TooltipTrigger>
						<TooltipContent>
							{tc("settings:tooltip:reload unity from unity hub")}
						</TooltipContent>
					</Tooltip>
					<Button
						className={cn(
							"h-auto min-h-9 min-w-0 max-w-full shrink py-1.5",
							"text-center wrap-anywhere whitespace-normal normal-case",
							"compact:h-auto compact:min-h-8 @max-settings-row:px-2",
						)}
						disabled={disabled}
						onClick={() => addUnity.mutate()}
					>
						{tc("settings:button:add unity")}
					</Button>
				</>
			}
		>
			<div className="-mx-3 py-2 compact:-mx-2 compact:pt-1.5 compact:pb-1">
				<ScrollableCardTable
					className={`w-full max-h-64 ${updating ? "opacity-50" : ""}`}
					viewportClassName="max-h-64"
				>
					<thead>
						<tr>
							{[
								"general:unity version",
								"settings:unity:path",
								"general:source",
							].map((key) => (
								<th
									key={key}
									className="sticky top-0 z-10 bg-secondary text-secondary-foreground px-3 py-2 text-sm font-medium whitespace-nowrap"
								>
									{tc(key)}
								</th>
							))}
						</tr>
					</thead>
					<tbody>
						{paths.map(([path, version, fromHub]) => (
							<tr key={path} className="border-t text-sm">
								<td className="py-2 px-3 whitespace-nowrap">{version}</td>
								<td className="py-2 px-3 select-text font-path wrap-anywhere min-w-48">
									{path}
								</td>
								<td className="py-2 px-3 whitespace-nowrap">
									{tc(
										fromHub
											? "settings:unity:source:unity hub"
											: "settings:unity:source:manual",
									)}
								</td>
							</tr>
						))}
					</tbody>
				</ScrollableCardTable>
			</div>
		</SettingsSection>
	);
}
