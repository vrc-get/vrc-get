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
		networkMode: "always",
		mutationFn: (value: TauriEnvironmentSettings[K]) => save(value),
		onMutate: async (value) => {
			await client.cancelQueries(environmentGetSettings);
			const settings = client.getQueryData(queryKey);
			if (!settings) return;
			// Structural sharing can give the cached field a different reference from value.
			const updated = client.setQueryData(queryKey, {
				...settings,
				[key]: value,
			});
			if (updated) return { previous: settings[key], optimistic: updated[key] };
		},
		onError: (error, _value, rollback) => {
			if (rollback) {
				client.setQueryData(queryKey, (old) =>
					old && old[key] === rollback.optimistic
						? { ...old, [key]: rollback.previous }
						: undefined,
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
