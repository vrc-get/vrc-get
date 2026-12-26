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
import { Suspense, useLayoutEffect, useRef } from "react";
import Loading from "@/app/-loading";
import { HNavBar, HNavBarText, VStack } from "@/components/layout";
import { ScrollPageContainer } from "@/components/ScrollPageContainer";
import type { ViewportRef } from "@/components/ui/scroll-area";
import { tc } from "@/lib/i18n";
import { environmentGuiAnimation } from "@/lib/settings/queries";
import { AboutSettings } from "./-about";
import { GeneralSettings } from "./-general";
import { PackageSettings } from "./-packages";
import { ProjectSettings } from "./-projects";
import { SettingsSearch } from "./-search";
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

	useLayoutEffect(() => {
		const viewport = viewportRef.current;
		if (!viewport) return;
		const sections = Array.from(
			viewport.querySelectorAll<HTMLElement>("main > section"),
		);
		const initial = sections.find((section) => section.id === hash);
		if (initial) {
			initial.focus({ preventScroll: true });
			viewport.scrollTo({ top: initial.offsetTop, behavior: "instant" });
		}

		let clipped: HTMLElement | null = null;
		const updateClip = () => {
			const { scrollTop } = viewport;
			const current = sections.find(
				(section) => section.offsetTop + section.offsetHeight > scrollTop,
			);
			if (!current) return;

			// The heading sticks while its cards move up by the section's scroll offset.
			// Clip just those cards so the page background shows through the corners.
			const offset = scrollTop - current.offsetTop;
			if (clipped?.parentElement !== current) {
				clipped?.style.removeProperty("clip-path");
				clipped = current.querySelector<HTMLElement>(
					"[data-slot=settings-cards]",
				);
			}
			if (clipped) {
				clipped.style.clipPath =
					offset > 0
						? `inset(${offset}px 0 0 round var(--radius-xl) var(--radius-xl) 0 0)`
						: "";
			}
		};
		const observer = new ResizeObserver(updateClip);
		observer.observe(viewport);
		for (const section of sections) observer.observe(section);
		viewport.addEventListener("scroll", updateClip);
		updateClip();
		return () => {
			observer.disconnect();
			viewport.removeEventListener("scroll", updateClip);
			clipped?.style.removeProperty("clip-path");
		};
	}, [hash]);

	function jumpTo(target: HTMLElement) {
		const viewport = viewportRef.current;
		const section = target.closest("section");
		if (!viewport || !section) return;

		target.focus({ preventScroll: true });
		const behavior = animate ? "auto" : "instant";
		if (target === section) {
			viewport.scrollTo({ top: section.offsetTop, behavior });
			return;
		}

		// Center the match below the sticky heading without scrolling back
		// into the previous group on tall windows.
		const rect = target.getBoundingClientRect();
		const top =
			viewport.scrollTop + rect.top - viewport.getBoundingClientRect().top;
		const padding = Number.parseFloat(
			getComputedStyle(viewport).scrollPaddingTop,
		);
		const space = Math.max(0, viewport.clientHeight - padding - rect.height);
		viewport.scrollTo({
			top: Math.max(section.offsetTop, top - padding - space / 2),
			behavior,
		});
		const highlight = {
			outline: "2px solid var(--info)",
			outlineOffset: "3px",
			borderRadius: "var(--radius-sm)",
		};
		target.animate(
			[
				highlight,
				{ ...highlight, offset: 0.55 },
				{ ...highlight, outlineColor: "transparent" },
			],
			{
				duration: 1800,
				easing:
					animate && !matchMedia("(prefers-reduced-motion: reduce)").matches
						? "ease-in"
						: "step-end",
			},
		);
	}

	return { viewportRef, jumpTo };
}

function SettingsPage() {
	const { viewportRef, jumpTo } = useSectionNavigation();
	return (
		<VStack className="min-w-0">
			<HNavBar
				className="relative z-30"
				leading={<HNavBarText>{tc("settings")}</HNavBarText>}
				trailingClassName="w-80 max-w-[65%]"
				trailing={
					<SettingsSearch viewportRef={viewportRef} onSelect={jumpTo} />
				}
			/>
			<ScrollPageContainer
				viewportRef={viewportRef}
				className="min-h-0 flex-1"
				viewportClassName="[container-type:size] rounded-b-xl scroll-pt-11 compact:scroll-pt-9 motion-reduce:scroll-auto"
			>
				<main className="@container relative flex flex-col gap-6 whitespace-normal compact:gap-4">
					{groups.map(({ id, label, content }) => (
						<section
							key={id}
							id={id}
							tabIndex={-1}
							aria-labelledby={`${id}-heading`}
							className="flex flex-col gap-3 compact:gap-2 last:min-h-[100cqh]"
						>
							<h2
								id={`${id}-heading`}
								className="sticky top-0 z-20 flex ps-1 font-bold"
							>
								<span className="text-2xl compact:text-xl">{label}</span>
							</h2>
							<div
								data-slot="settings-cards"
								className="flex flex-col gap-3 compact:gap-2"
							>
								{content}
							</div>
						</section>
					))}
				</main>
			</ScrollPageContainer>
		</VStack>
	);
}
