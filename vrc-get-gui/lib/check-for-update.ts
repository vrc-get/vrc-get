/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

import { queryOptions } from "@tanstack/react-query";
import { CheckForUpdateMessage } from "@/components/CheckForUpdateMessage";
import { commands } from "@/lib/bindings";
import { openSingleDialog } from "@/lib/dialog";
import { tc } from "@/lib/i18n";
import { queryClient } from "@/lib/query-client";
import { toastNormal, toastThrownError } from "@/lib/toast";

const CHECK_INTERVAL_MS = 6 * 60 * 60 * 1000;

/**
 * The version name of the available update, or null if there is none.
 *
 * The first check is done by `checkForUpdate` on startup, so this only fetches periodically.
 */
export const availableUpdateQuery = queryOptions<string | null>({
	queryKey: ["util_check_for_update_background"],
	queryFn: commands.utilCheckForUpdateBackground,
	enabled: !import.meta.env.DEV,
	initialData: null,
	staleTime: Number.POSITIVE_INFINITY,
	refetchInterval: CHECK_INTERVAL_MS,
	refetchIntervalInBackground: true,
	networkMode: "always",
	retry: false,
});

export async function checkForUpdate() {
	const response = await commands.utilCheckForUpdate();
	queryClient.setQueryData(
		availableUpdateQuery.queryKey,
		response?.latest_version ?? null,
	);
	return response;
}

/** Checks for update by user's request, and shows the result. */
export async function checkForUpdateAndShowResult() {
	try {
		const response = await checkForUpdate();
		if (response) {
			await openSingleDialog(CheckForUpdateMessage, { response });
		} else {
			toastNormal(tc("check update:toast:no updates"));
		}
	} catch (e) {
		toastThrownError(e);
		console.error(e);
	}
}
