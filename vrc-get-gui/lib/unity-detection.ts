/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

import { useMutation } from "@tanstack/react-query";
import { useState } from "react";
import { commands, type TauriUnityVersions } from "@/lib/bindings";
import { queryClient } from "@/lib/query-client";
import { toastThrownError } from "@/lib/toast";

export function useRecheckUnity<T>(
	find: (unityVersions: TauriUnityVersions) => T | null,
	onFound?: (found: T) => void,
) {
	const [notFound, setNotFound] = useState(false);

	const recheck = useMutation({
		mutationFn: async () => {
			await commands.environmentUpdateUnityPathsFromUnityHub();
			return await queryClient.query({
				queryKey: ["environmentUnityVersions"],
				queryFn: commands.environmentUnityVersions,
			});
		},
		onMutate: () => setNotFound(false),
		onSuccess: (unityVersions) => {
			const found = find(unityVersions);
			if (found != null) {
				onFound?.(found);
			} else {
				setNotFound(true);
			}
		},
		onError: (e) => {
			console.error(e);
			toastThrownError(e);
		},
	});

	return {
		rechecking: recheck.isPending,
		notFound,
		recheck: () => recheck.mutate(),
	};
}
