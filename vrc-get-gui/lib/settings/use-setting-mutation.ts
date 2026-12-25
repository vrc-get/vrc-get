/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

import { useMutation, useQueryClient } from "@tanstack/react-query";
import type { TauriEnvironmentSettings } from "@/lib/bindings";
import { toastThrownError } from "@/lib/toast";
import { environmentGetSettings } from "./queries";

const mutationKey = ["environmentSetSetting"];

// All fields share one cached settings object. Roll back only the field that
// failed, and avoid refetching over other in-flight optimistic edits.
export function useSettingMutation<K extends keyof TauriEnvironmentSettings>(
	key: K,
	save: (value: TauriEnvironmentSettings[K]) => Promise<unknown>,
	options: {
		onError?: (error: unknown) => void;
		onSuccess?: () => void;
		onSettled?: () => Promise<void>;
	} = {},
) {
	const client = useQueryClient();
	const { queryKey } = environmentGetSettings;
	return useMutation({
		mutationKey: [...mutationKey, key],
		mutationFn: (value: TauriEnvironmentSettings[K]) => save(value),
		onMutate: async (value) => {
			await client.cancelQueries(environmentGetSettings);
			const previous = client.getQueryData(queryKey)?.[key];
			client.setQueryData(queryKey, (old) => old && { ...old, [key]: value });
			return previous;
		},
		onError: (error, value, previous) => {
			if (previous !== undefined) {
				client.setQueryData(queryKey, (old) =>
					old && old[key] === value ? { ...old, [key]: previous } : old,
				);
			}
			(options.onError ?? toastThrownError)(error);
		},
		onSuccess: options.onSuccess,
		onSettled: async () => {
			await options.onSettled?.();
			if (client.isMutating({ mutationKey }) === 1)
				await client.invalidateQueries(environmentGetSettings);
		},
	});
}
