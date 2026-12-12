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
import { CircleCheck, LoaderCircle } from "lucide-react";
import { WarningMessage } from "@/components/common-setting-parts";
import { Button } from "@/components/ui/button";
import { commands, type TauriUnityVersions } from "@/lib/bindings";
import { tc } from "@/lib/i18n";
import { toastThrownError } from "@/lib/toast";
import { useRecheckUnity } from "@/lib/unity-detection";
import { compareUnityVersionString } from "@/lib/version";
import { SetupPageBase } from "../-setup-page-base";

export const Route = createFileRoute("/_setup/setup/unity/")({
	component: Page,
});

function Page() {
	return (
		<SetupPageBase
			heading={tc("setup:unity:heading")}
			Body={Body}
			pageId={"Unity"}
		/>
	);
}

function isRecommendedUnityInstalled(unityVersions: TauriUnityVersions) {
	return unityVersions.unity_paths.some(
		([_p, v]) =>
			compareUnityVersionString(v, unityVersions.recommended_6000_0_version) ===
			0,
	);
}

function Body() {
	const { data: unityVersions } = useQuery({
		queryKey: ["environmentUnityVersions"],
		queryFn: commands.environmentUnityVersions,
	});

	// once found, the query is updated and the installed message is shown
	const { rechecking, notFound, recheck } = useRecheckUnity((unityVersions) =>
		isRecommendedUnityInstalled(unityVersions) ? true : null,
	);

	if (unityVersions == null) return <p>{tc("setup:loading")}</p>;

	const unityVersion = unityVersions.recommended_6000_0_version;

	const openUnityHub = async () => {
		try {
			await commands.utilOpenUrlNocheck(
				unityVersions.install_recommended_6000_0_version_link,
			);
		} catch (e) {
			console.error(e);
			toastThrownError(e);
		}
	};

	return (
		<div className={"flex flex-col gap-3"}>
			<p className={"whitespace-normal"}>{tc("setup:unity:unity required")}</p>
			<p className={"whitespace-normal"}>
				{tc("sidebar:dialog:vrchat recommends unity", { unity: unityVersion })}
			</p>
			{isRecommendedUnityInstalled(unityVersions) ? (
				<p className={"flex items-center gap-2 whitespace-normal text-success"}>
					<CircleCheck className={"size-5 shrink-0"} />
					{tc("setup:unity:installed", { unity: unityVersion })}
				</p>
			) : (
				<>
					<p className={"whitespace-normal"}>
						{tc("sidebar:dialog:install with unity hub")}
					</p>
					{notFound && (
						<WarningMessage>
							{tc("projects:dialog:unity still not found", {
								unity: unityVersion,
							})}
						</WarningMessage>
					)}
					<div className={"flex flex-row flex-wrap gap-2"}>
						<Button onClick={openUnityHub}>
							{tc("projects:dialog:open unity hub")}
						</Button>
						<Button
							onClick={recheck}
							disabled={rechecking}
							aria-busy={rechecking}
						>
							<span className="inline-flex items-center gap-2">
								{rechecking && (
									<LoaderCircle className="size-4 animate-spin" aria-hidden />
								)}
								{tc("general:button:check installation")}
							</span>
						</Button>
					</div>
				</>
			)}
			<p className={"whitespace-normal text-sm text-muted-foreground"}>
				{tc("setup:unity:other versions")}
			</p>
		</div>
	);
}
