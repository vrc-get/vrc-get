/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { commands } from "@/lib/bindings";
import i18next, { languages, tc } from "@/lib/i18n";
import { toastThrownError } from "@/lib/toast";
import {
	environmentGuiAnimation,
	environmentGuiCompact,
	environmentLanguage,
	environmentTheme,
} from "./queries";

export function useLanguageSetting() {
	const client = useQueryClient();
	const { data } = useQuery(environmentLanguage);
	const change = useMutation({
		mutationFn: (language: string) => commands.environmentSetLanguage(language),
		onMutate: async (language) => {
			await client.cancelQueries(environmentLanguage);
			const previous = i18next.language;
			client.setQueryData(environmentLanguage.queryKey, language);
			await i18next.changeLanguage(language);
			return previous;
		},
		onError: async (error, _, previous) => {
			if (previous) {
				client.setQueryData(environmentLanguage.queryKey, previous);
				await i18next.changeLanguage(previous);
			}
			toastThrownError(error);
		},
		onSettled: () => client.invalidateQueries(environmentLanguage),
	});
	return {
		value: data,
		disabled: change.isPending || data === undefined,
		onValueChange: change.mutate,
		options: languages.map((value) => ({
			value,
			label: tc("settings:langName", { lng: value }),
		})),
	};
}

export function useThemeSetting() {
	const client = useQueryClient();
	const { data } = useQuery(environmentTheme);
	const change = useMutation({
		mutationFn: (theme: string) => commands.environmentSetTheme(theme),
		onMutate: async (theme) => {
			await client.cancelQueries(environmentTheme);
			const previous = client.getQueryData(environmentTheme.queryKey);
			document.documentElement.className = theme;
			client.setQueryData(environmentTheme.queryKey, theme);
			return previous;
		},
		onError: (error, _, previous) => {
			if (previous) {
				document.documentElement.className = previous;
				client.setQueryData(environmentTheme.queryKey, previous);
			}
			toastThrownError(error);
		},
		onSettled: () => client.invalidateQueries(environmentTheme),
	});
	return {
		value: data,
		disabled: change.isPending || data === undefined,
		onValueChange: change.mutate,
		options: [
			{ value: "system", label: tc("settings:theme:system") },
			{ value: "light", label: tc("settings:theme:light") },
			{ value: "dark", label: tc("settings:theme:dark") },
		],
	};
}

function useGuiToggle(
	query: typeof environmentGuiAnimation | typeof environmentGuiCompact,
	save: (value: boolean) => Promise<null>,
	apply: (value: boolean) => void,
) {
	const client = useQueryClient();
	const { data } = useQuery(query);
	const change = useMutation({
		mutationFn: (value: boolean) => save(value),
		onMutate: async (value) => {
			await client.cancelQueries(query);
			const previous = client.getQueryData(query.queryKey);
			client.setQueryData(query.queryKey, value);
			return previous;
		},
		onError: (error, _, previous) => {
			client.setQueryData(query.queryKey, previous);
			toastThrownError(error);
		},
		onSuccess: (_, value) => apply(value),
		onSettled: () => client.invalidateQueries(query),
	});
	return {
		checked: data,
		disabled: change.isPending,
		onCheckedChange: change.mutate,
	};
}

export function useGuiAnimationSetting() {
	return useGuiToggle(
		environmentGuiAnimation,
		commands.environmentSetGuiAnimation,
		(enabled) => {
			document.dispatchEvent(
				new CustomEvent("gui-animation", { detail: enabled }),
			);
		},
	);
}

export function useGuiCompactSetting() {
	return useGuiToggle(
		environmentGuiCompact,
		commands.environmentSetGuiCompact,
		(enabled) => {
			document.documentElement.toggleAttribute("compact", enabled);
		},
	);
}
