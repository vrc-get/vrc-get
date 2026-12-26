/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

"use client";

import { useQuery } from "@tanstack/react-query";
import { createFileRoute } from "@tanstack/react-router";
import { Checkbox } from "@/components/ui/checkbox";
import { commands } from "@/lib/bindings";
import { useGlobalInfo } from "@/lib/global-info";
import { tc } from "@/lib/i18n";
import { useSettingMutation } from "@/lib/settings/use-setting-mutation";
import { type BodyProps, SetupPageBase } from "../-setup-page-base";

export const Route = createFileRoute("/_setup/setup/system-setting/")({
	component: Page,
});
function Page() {
	return (
		<SetupPageBase
			heading={tc("setup:system-setting:heading")}
			Body={Body}
			pageId={"SystemSetting"}
		/>
	);
}

function Body({ environment }: BodyProps) {
	const useAlcomForVccProtocol = environment.use_alcom_for_vcc_protocol;

	const isBadHostName = useQuery({
		queryKey: ["util_is_bad_hostname"],
		queryFn: commands.utilIsBadHostname,
		initialData: false,
	});

	const setUseAlcomForVccProtocol = useSettingMutation(
		"use_alcom_for_vcc_protocol",
		commands.environmentSetUseAlcomForVccProtocol,
	);

	const globalInfo = useGlobalInfo();
	const isMac = globalInfo.osType === "Darwin";
	const registersAlcomScheme = globalInfo.registersAlcomScheme;

	return (
		<>
			{!isMac ? (
				<div>
					<label className={"flex items-center gap-2"}>
						<Checkbox
							checked={useAlcomForVccProtocol}
							disabled={setUseAlcomForVccProtocol.isPending}
							onCheckedChange={(e) =>
								setUseAlcomForVccProtocol.mutate(e === true)
							}
						/>
						{tc(
							registersAlcomScheme
								? "settings:register vcc and alcom scheme handlers"
								: "settings:use alcom for vcc scheme",
						)}
					</label>
					<p className={"text-sm whitespace-normal text-muted-foreground"}>
						{tc(
							registersAlcomScheme
								? "setup:system-setting:vcc and alcom scheme description"
								: "setup:system-setting:vcc scheme description",
						)}
					</p>
				</div>
			) : (
				<div>
					<p className={"text-sm whitespace-normal text-muted-foreground"}>
						{tc("setup:system-setting:macos bug message")}
					</p>
				</div>
			)}
			{isBadHostName.data && (
				<div className={"mt-3"}>
					<p className={"text-sm whitespace-normal text-warning"}>
						{tc("setup:system-setting:hostname-with-non-ascii")}
					</p>
				</div>
			)}
		</>
	);
}
