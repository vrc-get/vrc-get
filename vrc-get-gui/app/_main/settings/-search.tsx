/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

import { defaultFilter } from "cmdk";
import { type RefObject, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { SearchBox } from "@/components/SearchBox";
import {
	Command,
	CommandEmpty,
	CommandGroup,
	CommandInputRaw,
	CommandItem,
	CommandList,
} from "@/components/ui/command";
import { isFindKey, useDocumentEvent } from "@/lib/events";

// Keep paths, environment variables and other user values out of the index.
function readItem(target: HTMLElement) {
	const title =
		target.querySelector("[data-slot=setting-title]")?.textContent ??
		target.getAttribute("aria-label") ??
		target.textContent;
	const keywords = Array.from(
		target.querySelectorAll(
			"[data-slot=setting-description], button[data-slot=button]",
		),
		(node) => node.textContent,
	);
	return { target, title, keywords };
}

function readSettings(viewport: HTMLElement) {
	return Array.from(
		viewport.querySelectorAll<HTMLElement>("main > section"),
		(section) => {
			const group = section.querySelector("h2")?.textContent ?? "";
			const cards = Array.from(
				section.querySelectorAll(
					"[data-slot=settings-cards] > [data-slot=card]",
				),
				(card) => {
					const heading = card.querySelector("h3")?.textContent ?? "";
					const description =
						card.querySelector("[data-slot=settings-description]")
							?.textContent ?? "";
					const items = Array.from(
						card.querySelectorAll<HTMLElement>(
							"[data-slot=setting-item], [data-slot=settings-actions] button",
						),
						readItem,
					);
					return { heading, description, items };
				},
			);
			return { section, group, cards };
		},
	);
}

function searchSettings(
	settings: ReturnType<typeof readSettings>,
	query: string,
) {
	const term = query.trim().toLowerCase();
	if (!term) {
		return [
			{
				path: "",
				items: settings.map(({ group, section }) => ({
					title: group,
					target: section,
				})),
			},
		];
	}

	const matches = (text: string) => text.toLowerCase().includes(term);
	function scoreItem({ title, keywords }: ReturnType<typeof readItem>) {
		if (title.toLowerCase() === term) return 5;
		if (matches(title)) return 4;
		if (keywords.some(matches)) return 3;
		// Allow gaps in titles, e.g. "backup format" for "Backup Archive Format".
		if (term.length >= 3 && defaultFilter(title, term) > 0.1) return 2;
		return 0;
	}
	return settings
		.flatMap(({ group, cards }) => {
			const results = cards.map(({ heading, description, items }) => {
				const cardScore = matches(heading) || matches(description) ? 1 : 0;
				const ranked = items
					.map((item) => ({ ...item, score: scoreItem(item) || cardScore }))
					.sort((a, b) => b.score - a.score);
				return { path: `${group} › ${heading}`, ranked };
			});
			// A group name is a fallback. "Backups" shouldn't also return every
			// unrelated project setting under "Projects & Backups".
			const showGroup =
				group.toLowerCase() === term ||
				(matches(group) && !results.some(({ ranked }) => ranked[0]?.score));
			return results.map(({ path, ranked }) => ({
				path,
				items: showGroup ? ranked : ranked.filter(({ score }) => score > 0),
			}));
		})
		.filter(({ items }) => items.length)
		.sort((a, b) => b.items[0].score - a.items[0].score);
}

export function SettingsSearch({
	viewportRef,
	onSelect,
}: {
	viewportRef: RefObject<HTMLElement | null>;
	onSelect: (target: HTMLElement) => void;
}) {
	const { t } = useTranslation();
	const input = useRef<HTMLInputElement>(null);
	const [settings, setSettings] = useState<ReturnType<typeof readSettings>>([]);
	const [query, setQuery] = useState("");
	const open = settings.length > 0;

	useDocumentEvent(
		"keydown",
		(e) => {
			if (isFindKey(e) && !document.querySelector('[role="dialog"]')) {
				input.current?.focus();
				input.current?.select();
			}
		},
		[],
	);

	return (
		<Command
			label={t("settings:search")}
			shouldFilter={false}
			className="relative h-auto overflow-visible bg-card"
		>
			<CommandInputRaw
				asChild
				ref={input}
				value={query}
				onValueChange={setQuery}
				onFocus={() => {
					if (viewportRef.current)
						setSettings(readSettings(viewportRef.current));
				}}
				onBlur={() => {
					setQuery("");
					setSettings([]);
				}}
				onKeyDown={(e) => {
					if (e.key === "Home" || e.key === "End") e.stopPropagation();
					if (e.key === "Escape" && !e.nativeEvent.isComposing) {
						e.preventDefault();
						e.currentTarget.blur();
					}
				}}
			>
				<SearchBox aria-expanded={open} placeholder={t("settings:search")} />
			</CommandInputRaw>
			{open && (
				<CommandList
					label={t("settings:search")}
					onMouseDown={(event) => event.preventDefault()}
					className="absolute top-full right-0 mt-2 max-h-[min(22rem,65vh)] w-full overscroll-contain rounded-lg border bg-popover p-1 shadow-lg"
				>
					<CommandEmpty>{t("settings:search empty")}</CommandEmpty>
					{searchSettings(settings, query).map(({ path, items }) => (
						<CommandGroup key={path} heading={path || undefined}>
							{items.map(({ title, target }) => (
								<CommandItem
									key={title}
									value={path ? `${path} › ${title}` : title}
									onSelect={() => {
										input.current?.blur();
										onSelect(target);
									}}
									className="cursor-pointer rounded-md px-3 py-2 whitespace-normal compact:px-2 compact:py-1.5"
								>
									{title}
								</CommandItem>
							))}
						</CommandGroup>
					))}
				</CommandList>
			)}
		</Command>
	);
}
