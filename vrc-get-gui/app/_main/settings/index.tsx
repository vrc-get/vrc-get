/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

import { useQuery } from "@tanstack/react-query";
import { createFileRoute, useLocation } from "@tanstack/react-router";
import { Suspense, useLayoutEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import Loading from "@/app/-loading";
import { HNavBarTab, HNavBarTabs } from "@/components/HNavBarTabs";
import { HNavBar, VStack } from "@/components/layout";
import { ScrollPageContainer } from "@/components/ScrollPageContainer";
import type { ViewportRef } from "@/components/ui/scroll-area";
import { tc } from "@/lib/i18n";
import { environmentGuiAnimation } from "@/lib/settings/queries";
import { AboutSettings } from "./-about";
import { GeneralSettings } from "./-general";
import { PackageSettings } from "./-packages";
import { ProjectSettings } from "./-projects";
import { UnitySettings } from "./unity/-unity-settings";

export const Route = createFileRoute("/_main/settings/")({ component: Page });

const groups = [
	{
		id: "general",
		label: tc("settings:group:general"),
		content: <GeneralSettings />,
	},
	{
		id: "projects",
		label: tc("settings:group:projects"),
		content: <ProjectSettings />,
	},
	{ id: "unity", label: "Unity", content: <UnitySettings /> },
	{
		id: "packages",
		label: tc("settings:packages"),
		content: <PackageSettings />,
	},
	{
		id: "about",
		label: tc("settings:group:about"),
		content: <AboutSettings />,
	},
];

function Page() {
	return (
		<Suspense fallback={<Loading loadingText={tc("general:loading...")} />}>
			<SettingsPage />
		</Suspense>
	);
}

function useSectionNavigation() {
	const { data: animate } = useQuery(environmentGuiAnimation);
	const hash = useLocation({ select: (location) => location.hash });
	const viewportRef = useRef<ViewportRef>(null);
	const [active, setActive] = useState(groups[0].id);
	const requested = useRef<HTMLElement | null>(null);

	useLayoutEffect(() => {
		const viewport = viewportRef.current;
		if (!viewport) return;
		const sections = Array.from(
			viewport.querySelectorAll<HTMLElement>("main > section"),
		).reverse();
		const initial = sections.find((section) => section.id === hash);
		requested.current = initial ?? null;
		if (initial) {
			initial.focus({ preventScroll: true });
			viewport.scrollTo({ top: initial.offsetTop, behavior: "instant" });
		}

		let previousTop = viewport.scrollTop;
		const updateActive = () => {
			const { scrollTop, scrollHeight, clientHeight } = viewport;
			if (scrollTop < previousTop) requested.current = null;
			previousTop = scrollTop;
			// On tall windows more than one heading can share the last scroll position.
			if (scrollTop + clientHeight >= scrollHeight - 1) {
				const target = requested.current;
				const fallback = scrollTop > 0 ? sections[0].id : groups[0].id;
				setActive(
					target && target.offsetTop >= scrollTop - 1 ? target.id : fallback,
				);
				return;
			}
			const threshold = scrollTop + Math.min(clientHeight / 5, 160);
			const current = sections.find(
				(section) => section.offsetTop <= threshold,
			);
			setActive(current?.id ?? groups[0].id);
		};
		const observer = new ResizeObserver(updateActive);
		observer.observe(viewport);
		for (const section of sections) observer.observe(section);
		viewport.addEventListener("scroll", updateActive);
		updateActive();
		return () => {
			observer.disconnect();
			viewport.removeEventListener("scroll", updateActive);
		};
	}, [hash]);

	function jumpTo(id: string) {
		const viewport = viewportRef.current;
		const target = viewport?.querySelector<HTMLElement>(`section#${id}`);
		if (!viewport || !target) return;
		requested.current = target;
		target.focus({ preventScroll: true });
		// A second jump to the same scroll position won't fire a scroll event.
		const top = Math.min(
			target.offsetTop,
			viewport.scrollHeight - viewport.clientHeight,
		);
		if (Math.abs(viewport.scrollTop - top) < 1) setActive(id);
		viewport.scrollTo({
			top,
			behavior: animate ? "auto" : "instant",
		});
	}

	return { viewportRef, active, jumpTo };
}

function SettingsPage() {
	const { t } = useTranslation();
	const { viewportRef, active, jumpTo } = useSectionNavigation();
	return (
		<VStack className="min-w-0">
			<HNavBar
				leadingClassName="@container min-w-0"
				leading={
					<HNavBarTabs
						aria-label={t("settings")}
						className="@max-[56rem]:flex @max-[56rem]:flex-wrap @max-[34rem]:gap-0.5"
					>
						{groups.map(({ id, label }) => (
							<HNavBarTab key={id} active={active === id}>
								<button
									type="button"
									aria-current={active === id ? "location" : undefined}
									aria-controls={id}
									onClick={() => jumpTo(id)}
									className="grow @max-[34rem]:px-1.5 @max-[34rem]:text-sm"
								>
									{label}
								</button>
							</HNavBarTab>
						))}
					</HNavBarTabs>
				}
			/>
			<ScrollPageContainer
				viewportRef={viewportRef}
				className="min-h-0 flex-1"
				viewportClassName="motion-reduce:scroll-auto"
			>
				<main className="@container relative flex flex-col gap-6 whitespace-normal compact:gap-4">
					{groups.map(({ id, label, content }) => (
						<section
							key={id}
							id={id}
							tabIndex={-1}
							aria-labelledby={`${id}-heading`}
							className="flex flex-col gap-3 compact:gap-2"
						>
							<h2 id={`${id}-heading`} className="ps-1 font-bold">
								<span className="text-2xl compact:text-xl">{label}</span>
							</h2>
							{content}
						</section>
					))}
				</main>
			</ScrollPageContainer>
		</VStack>
	);
}
