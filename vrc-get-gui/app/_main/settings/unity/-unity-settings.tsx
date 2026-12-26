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
import { useEffect, useEffectEvent, useTransition } from "react";
import { commands } from "@/lib/bindings";
import { environmentGetSettings } from "@/lib/settings/queries";
import { toastThrownError } from "@/lib/toast";
import { UnityHubSection } from "./-hub-section";
import { UnityInstallations } from "./-installations";
import { LaunchSection } from "./-launch-section";

export function UnitySettings() {
	const { data } = useSuspenseQuery(environmentGetSettings);
	const client = useQueryClient();
	const [waiting, startWaiting] = useTransition();
	const refresh = useMutation({
		mutationFn: () => commands.environmentUpdateUnityPathsFromUnityHub(),
		networkMode: "always",
		onError: toastThrownError,
		onSettled: () => client.invalidateQueries(environmentGetSettings),
	});

	// Opening this page can overlap with the initial Unity Hub scan.
	const waitForHubUpdate = useEffectEvent(() => {
		startWaiting(async () => {
			try {
				await commands.environmentWaitForUnityHubUpdate();
				await client.invalidateQueries(environmentGetSettings);
			} catch (error) {
				toastThrownError(error);
			}
		});
	});
	useEffect(() => waitForHubUpdate(), []);
	const updating = waiting || refresh.isPending;
	return (
		<>
			<UnityHubSection settings={data} onHubChanged={() => refresh.mutate()} />
			<UnityInstallations
				paths={data.unity_paths}
				updating={updating}
				onRefresh={() => refresh.mutate()}
			/>
			<LaunchSection settings={data} />
		</>
	);
}
