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
import {
	type RegisteredRouter,
	useLocation,
	useNavigate,
} from "@tanstack/react-router";
import {
	AlignLeft,
	CircleAlert,
	CircleArrowUp,
	Info,
	List,
	Package,
	Settings,
	Wrench,
} from "lucide-react";
import type React from "react";
import {
	GuiAnimationSwitch,
	GuiCompactSwitch,
	LanguageSelector,
	ThemeSelector,
} from "@/components/common-setting-parts";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import {
	Dialog,
	DialogClose,
	DialogContent,
	DialogFooter,
	DialogHeader,
	DialogTrigger,
} from "@/components/ui/dialog";
import {
	Popover,
	PopoverContent,
	PopoverTrigger,
} from "@/components/ui/popover";
import {
	Tooltip,
	TooltipContent,
	TooltipTrigger,
} from "@/components/ui/tooltip";
import { commands } from "@/lib/bindings";
import {
	availableUpdateQuery,
	checkForUpdateAndShowResult,
} from "@/lib/check-for-update";
import { useGlobalInfo } from "@/lib/global-info";
import { tc } from "@/lib/i18n";
import { toastNormal } from "@/lib/toast";

export function SideBar({ className }: { className?: string }) {
	"use client";

	const globalInfo = useGlobalInfo();

	const isBadHostName = useQuery({
		queryKey: ["util_is_bad_hostname"],
		queryFn: commands.utilIsBadHostname,
		refetchOnMount: false,
		refetchOnReconnect: false,
		refetchOnWindowFocus: false,
		refetchInterval: false,
		initialData: false,
	});

	const availableUpdate = useQuery(availableUpdateQuery);

	const copyVersionName = () => {
		if (globalInfo.version != null) {
			void navigator.clipboard.writeText(globalInfo.version);
			toastNormal(tc("sidebar:toast:version copied"));
		}
	};
	const isDev = import.meta.env.DEV;

	return (
		<Card
			className={`${className} flex w-auto max-w-80 p-3 shadow-xl shadow-primary/5 ml-3 my-3 shrink-0 overflow-auto compact:p-2 compact:ml-2 compact:my-2`}
		>
			<div className="flex flex-col gap-1 min-w-40 grow compact:min-w-0">
				<SideBarItem href={"/projects"} text={tc("projects")} icon={List} />
				<SideBarItem
					href={"/packages/repositories"}
					text={tc("resources")}
					icon={Package}
				/>
				<SideBarItem href={"/settings"} text={tc("settings")} icon={Settings} />
				<SideBarItem href={"/log"} text={tc("logs")} icon={AlignLeft} />
				{isDev && <DevMenu />}
				<div className={"grow"} />
				{isBadHostName.data && <BadHostNameDialogButton />}
				{availableUpdate.data != null && (
					<SideBarButton
						icon={CircleArrowUp}
						className="bg-info/20 hover:bg-info/30 dark:hover:bg-info/30 [&_svg]:text-info"
						onClick={checkForUpdateAndShowResult}
					>
						{tc("sidebar:update alcom")}
					</SideBarButton>
				)}
				<SideBarButton
					icon={Info}
					showIconOnlyWhenCompact
					className="hover:bg-card"
					onClick={copyVersionName}
				>
					{globalInfo.version ? `v${globalInfo.version}` : "unknown"}
				</SideBarButton>
			</div>
		</Card>
	);
}

function SideBarItem({
	href,
	text,
	icon,
}: {
	href: keyof RegisteredRouter["routeTree"]["types"]["fileRouteTypes"]["fileRoutesByTo"];
	text: React.ReactNode;
	icon: React.ComponentType<{ className?: string }>;
}) {
	const location = useLocation();
	const navigate = useNavigate();
	const getFirstPathSegment = (path: string) => {
		return path.split("/")[1] || "";
	};
	const isActive =
		getFirstPathSegment(location.pathname || "") === getFirstPathSegment(href);
	return (
		<SideBarButton
			icon={icon}
			className={
				isActive ? "bg-secondary border border-primary" : "bg-transparent"
			}
			onClick={() => navigate({ to: href })}
		>
			{text}
		</SideBarButton>
	);
}

function BadHostNameDialogButton() {
	return (
		<Dialog>
			<DialogTrigger asChild>
				<SideBarButton
					icon={CircleAlert}
					className="bg-warning/20 hover:bg-warning/30 dark:hover:bg-warning/30"
				>
					{tc("sidebar:bad hostname")}
				</SideBarButton>
			</DialogTrigger>
			<DialogContent className={"max-w-[50vw]"}>
				<DialogHeader>
					<h1 className={"text-warning text-center"}>
						{tc("sidebar:dialog:bad hostname")}
					</h1>
				</DialogHeader>
				<div className={"whitespace-normal"}>
					{tc("sidebar:dialog:bad hostname description")}
				</div>
				<DialogFooter>
					<DialogClose asChild>
						<Button>{tc("general:button:close")}</Button>
					</DialogClose>
				</DialogFooter>
			</DialogContent>
		</Dialog>
	);
}

function SideBarButton({
	icon,
	showIconOnlyWhenCompact,
	className,
	children,
	...props
}: {
	icon: React.ComponentType<{ className?: string }>;
	showIconOnlyWhenCompact?: boolean;
	className?: string;
	children: React.ReactNode;
} & React.ComponentProps<typeof Button>) {
	const IconElement = icon;
	return (
		<Tooltip>
			<TooltipTrigger asChild>
				<Button
					variant="ghost"
					className={`justify-start ${className} compact:justify-center px-2 compact:px- compact:size-10`}
					{...props}
				>
					<div
						className={`${showIconOnlyWhenCompact ? "hidden compact:block" : ""}`}
					>
						<IconElement className="size-5 m-1" />
					</div>
					<span className="compact:hidden">{children}</span>
				</Button>
			</TooltipTrigger>
			<TooltipContent side="right">{children}</TooltipContent>
		</Tooltip>
	);
}

function DevMenu() {
	const navigate = useNavigate();

	return (
		<Popover>
			<PopoverTrigger asChild>
				<SideBarButton icon={Wrench}>(Dev)</SideBarButton>
			</PopoverTrigger>
			<PopoverContent
				side="right"
				align="start"
				className="w-96 flex flex-col gap-3 [&>label]:flex-col [&>label]:items-start [&>div]:space-y-1 [&>button]:justify-start max-h-[80vh] overflow-y-auto"
			>
				<span className={"font-bold text-lg"}>Dev Menu</span>
				<LanguageSelector />
				<ThemeSelector />
				<GuiAnimationSwitch />
				<GuiCompactSwitch />
				<Button
					onClick={async () => {
						await commands.environmentClearSetupProcess();
						navigate({ to: "/setup/appearance" });
					}}
				>
					Restart Setup
				</Button>
				<Button onClick={() => navigate({ to: "/dev-palette" })}>
					Open UI Palette
				</Button>
			</PopoverContent>
		</Popover>
	);
}
