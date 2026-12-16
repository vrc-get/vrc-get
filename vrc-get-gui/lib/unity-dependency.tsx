/*
 * Copyright (c) 2026 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

import { useMutation } from "@tanstack/react-query";
import { LoaderCircle } from "lucide-react";
import { Accordion as AccordionPrimitive } from "radix-ui";
import { type ReactNode, useState } from "react";
import { WarningMessage } from "@/components/common-setting-parts";
import {
	Accordion,
	AccordionItem,
	AccordionTrigger,
} from "@/components/ui/accordion";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { DialogFooter, DialogTitle } from "@/components/ui/dialog";
import { assertNever } from "@/lib/assert-never";
import {
	commands,
	type Libxml2MissingAction,
	type Libxml2Solution,
	type MissingUnityDependency,
	type SavedLibxml2Package,
} from "@/lib/bindings";
import {
	type DialogApi,
	type DialogContext,
	openSingleDialog,
} from "@/lib/dialog";
import { tc } from "@/lib/i18n";
import { toastNormal, toastThrownError } from "@/lib/toast";

interface CheckTarget {
	unityPath: string;
	unityVersion: string | null;
	batchMode: boolean;
}

async function checkUnityDependencies({
	unityPath,
	unityVersion,
	batchMode,
}: CheckTarget): Promise<MissingUnityDependency | null> {
	try {
		return await commands.unityDependencyCheck(
			unityPath,
			unityVersion,
			batchMode,
		);
	} catch (e) {
		// The check must not block opening Unity
		console.error(e);
		return null;
	}
}

/**
 * Returns false if the user cancelled launching Unity.
 * Pass `dialog` to show in the dialog already open.
 */
export async function confirmUnityDependencies(
	unityPath: string,
	unityVersion: string | null,
	dialog: DialogApi | null = null,
	{ batchMode = false }: { batchMode?: boolean } = {},
): Promise<boolean> {
	const target = { unityPath, unityVersion, batchMode };
	while (true) {
		const missing = await checkUnityDependencies(target);
		if (missing == null) return true;
		const props = { target, missing };
		const result = dialog
			? await dialog.ask(MissingUnityDependencyDialog, props)
			: await openSingleDialog(MissingUnityDependencyDialog, props);
		if (result !== "rechecked") return result === "continue";
	}
}

/**
 * Returns false if saving failed.
 */
async function setLibxml2MissingAction(
	action: Libxml2MissingAction,
): Promise<boolean> {
	try {
		await commands.environmentSetLibxml2MissingAction(action);
		return true;
	} catch (e) {
		console.error(e);
		toastThrownError(e);
		return false;
	}
}

function useRecheckUnityDependencies(
	target: CheckTarget,
	lastCheckResult: MissingUnityDependency,
	setStillMissing: (value: boolean) => void,
	setCheckPassed: () => void,
) {
	return useMutation({
		mutationFn: () => checkUnityDependencies(target),
		onMutate: () => setStillMissing(false),
		onSuccess: (result) => {
			if (result?.type === lastCheckResult.type) setStillMissing(true);
			else setCheckPassed();
		},
	});
}

function MissingUnityDependencyDialog({
	target,
	missing,
	dialog,
}: {
	target: CheckTarget;
	missing: MissingUnityDependency;
	dialog: DialogContext<"rechecked" | "continue" | "cancel">;
}) {
	const continueLaunch = () => dialog.close("continue");
	const cancelLaunch = () => dialog.close("cancel");
	const setCheckPassed = () => dialog.close("rechecked");

	switch (missing.type) {
		case "Rosetta":
			return (
				<RosettaBody
					target={target}
					missing={missing}
					continueLaunch={continueLaunch}
					cancelLaunch={cancelLaunch}
					setCheckPassed={setCheckPassed}
				/>
			);
		case "Libxml2":
			return (
				<Libxml2Body
					solutions={missing.solutions}
					target={target}
					missing={missing}
					continueLaunch={continueLaunch}
					cancelLaunch={cancelLaunch}
					setCheckPassed={setCheckPassed}
				/>
			);
		default:
			assertNever(missing);
	}
}

type MissingUnityDependencyDialogBodyProps = {
	target: CheckTarget;
	missing: MissingUnityDependency;
	continueLaunch: () => void;
	setCheckPassed: () => void;
	cancelLaunch: () => void;
};

function RosettaBody({
	target,
	missing,
	continueLaunch,
	setCheckPassed,
	cancelLaunch,
}: MissingUnityDependencyDialogBodyProps) {
	const install = useMutation({
		mutationFn: commands.unityDependencyInstallRosetta,
		onError: toastThrownError,
	});

	const [stillMissing, setStillMissing] = useState(false);
	const recheck = useRecheckUnityDependencies(
		target,
		missing,
		setStillMissing,
		setCheckPassed,
	);

	return (
		<>
			<DialogTitle>{tc("projects:dialog:rosetta required")}</DialogTitle>
			<div>
				<p>{tc("projects:dialog:rosetta required description")}</p>
				{stillMissing && (
					<div className={"mt-2"}>
						<WarningMessage>
							{tc("projects:dialog:rosetta still not installed")}
						</WarningMessage>
					</div>
				)}
				<Button
					className={"mt-2"}
					onClick={() => install.mutate()}
					disabled={install.isPending}
				>
					{tc("projects:dialog:install rosetta")}
				</Button>
			</div>
			<DialogFooter className={"gap-2"}>
				<Button onClick={() => cancelLaunch()}>
					{tc("general:button:close")}
				</Button>
				<Button
					onClick={() => recheck.mutate()}
					disabled={recheck.isPending}
					aria-busy={recheck.isPending}
					variant={"info"}
				>
					<span className="inline-flex items-center gap-2">
						{recheck.isPending && (
							<LoaderCircle className="size-4 animate-spin" aria-hidden />
						)}
						{tc("general:button:check installation")}
					</span>
				</Button>
				<Button onClick={() => continueLaunch()} variant={"destructive"}>
					{tc("projects:dialog:continue without unity dependency")}
				</Button>
			</DialogFooter>
		</>
	);
}

function Libxml2Body({
	solutions,
	target,
	missing,
	continueLaunch,
	setCheckPassed,
	cancelLaunch,
}: {
	solutions: Libxml2Solution[];
} & MissingUnityDependencyDialogBodyProps) {
	const [stillMissing, setStillMissing] = useState(false);
	const recheck = useRecheckUnityDependencies(
		target,
		missing,
		setStillMissing,
		setCheckPassed,
	);

	const [dontAskAgain, setDontAskAgain] = useState(false);

	return (
		<>
			<DialogTitle>{tc("projects:dialog:libxml2 required")}</DialogTitle>
			<div className={"flex flex-col gap-2"}>
				<p>
					{solutions.length === 0
						? tc(
								"projects:dialog:libxml2 required description without workarounds",
							)
						: tc("projects:dialog:libxml2 required description")}
				</p>
				{stillMissing && (
					<WarningMessage>
						{tc("projects:dialog:libxml2 still not installed")}
					</WarningMessage>
				)}
				<Accordion type="single" collapsible defaultValue={solutions[0]?.type}>
					{solutions.map((solution) => (
						<Libxml2SolutionView
							key={solution.type}
							solution={solution}
							continueLaunch={continueLaunch}
						/>
					))}
				</Accordion>
				<div className={"flex justify-end"}>
					<label className={"flex items-center gap-2"}>
						<Checkbox
							checked={dontAskAgain}
							onCheckedChange={(checked) => setDontAskAgain(checked === true)}
						/>
						{tc("projects:dialog:button:dont ask again")}
					</label>
				</div>
				<DialogFooter className={"gap-2"}>
					<Button onClick={() => cancelLaunch()}>
						{tc("general:button:close")}
					</Button>
					<Button
						onClick={() => recheck.mutate()}
						disabled={recheck.isPending}
						aria-busy={recheck.isPending}
						variant={"info"}
					>
						<span className="inline-flex items-center gap-2">
							{recheck.isPending && (
								<LoaderCircle className="size-4 animate-spin" aria-hidden />
							)}
							{tc("general:button:check installation")}
						</span>
					</Button>
					<Button
						onClick={async () => {
							if (dontAskAgain) await setLibxml2MissingAction("Ignore");

							continueLaunch();
						}}
						variant={"destructive"}
					>
						{tc("projects:dialog:continue without unity dependency")}
					</Button>
				</DialogFooter>
			</div>
		</>
	);
}

function Libxml2SolutionView({
	solution,
	continueLaunch,
}: {
	solution: Libxml2Solution;
	continueLaunch: () => void;
}) {
	switch (solution.type) {
		case "PacmanLibxml2Legacy":
			return (
				<Libxml2InstallPackage
					value={solution.type}
					packageName={"libxml2-legacy"}
					command={"sudo pacman -S libxml2-legacy"}
				/>
			);
		case "DnfCompatPackage":
			return (
				<Libxml2InstallPackage
					value={solution.type}
					packageName={solution.package}
					command={`sudo dnf install ${solution.package}`}
				/>
			);
		case "DebPackage":
			return (
				<Libxml2SolutionItem
					value={solution.type}
					title={tc("projects:dialog:libxml2 symlink deb package title")}
				>
					<Libxml2SavePackage
						savePackage={commands.unityDependencySaveLibxml2DebPackage}
					/>
				</Libxml2SolutionItem>
			);
		case "RpmPackage":
			return (
				<Libxml2SolutionItem
					value={solution.type}
					title={tc("projects:dialog:libxml2 symlink rpm package title")}
				>
					<Libxml2SavePackage
						savePackage={commands.unityDependencySaveLibxml2RpmPackage}
					/>
				</Libxml2SolutionItem>
			);
		case "Bundled":
			return (
				<Libxml2SolutionItem
					value={solution.type}
					title={tc("projects:dialog:libxml2 bundled title")}
				>
					<p>{tc("projects:dialog:libxml2 bundled")}</p>
					<WarningMessage>
						{tc("projects:dialog:libxml2 bundled warning")}
					</WarningMessage>
					<Button
						className={"self-start"}
						onClick={async () => {
							// Unity is launched with the bundled one only if this is saved
							if (await setLibxml2MissingAction("UseBundled")) continueLaunch();
						}}
					>
						{tc("projects:dialog:button:use bundled libxml2")}
					</Button>
				</Libxml2SolutionItem>
			);
		case "ManualSymlink":
			return (
				<Libxml2SolutionItem
					value={solution.type}
					title={tc("projects:dialog:libxml2 create symlink title")}
				>
					<p>{tc("projects:dialog:libxml2 create symlink")}</p>
					<CommandBlock command={solution.command} />
				</Libxml2SolutionItem>
			);
		default:
			assertNever(solution);
	}
}

function Libxml2SolutionItem({
	value,
	title,
	children,
}: {
	value: string;
	title: ReactNode;
	children: ReactNode;
}) {
	// Kept mounted with forceMount not to lose state like the saved package while closed.
	// The shadcn AccordionContent cannot animate then, so we animate grid rows instead.
	// The transition is on the inner element since Radix disables transitions of the content
	// element itself while it measures the content on open and close.
	return (
		<AccordionItem value={value}>
			<AccordionTrigger className={"py-2"}>{title}</AccordionTrigger>
			<AccordionPrimitive.Content forceMount className={"group/content"}>
				<div
					className={
						"grid transition-[grid-template-rows,visibility] duration-100 group-data-[state=closed]/content:invisible group-data-[state=closed]/content:grid-rows-[0fr] group-data-[state=open]/content:grid-rows-[1fr]"
					}
				>
					<div className={"min-h-0 overflow-hidden"}>
						<div className={"flex flex-col gap-1 pb-4 text-sm"}>{children}</div>
					</div>
				</div>
			</AccordionPrimitive.Content>
		</AccordionItem>
	);
}

function Libxml2InstallPackage({
	value,
	packageName,
	command,
}: {
	value: string;
	packageName: string;
	command: string;
}) {
	return (
		<Libxml2SolutionItem
			value={value}
			title={tc("projects:dialog:libxml2 install package title", {
				package: packageName,
			})}
		>
			<p>
				{tc("projects:dialog:libxml2 install package", {
					package: packageName,
				})}
			</p>
			<CommandBlock command={command} />
		</Libxml2SolutionItem>
	);
}

function Libxml2SavePackage({
	savePackage,
}: {
	savePackage: () => Promise<SavedLibxml2Package>;
}) {
	const save = useMutation({
		mutationFn: savePackage,
		onError: toastThrownError,
	});

	return (
		<>
			<p>{tc("projects:dialog:libxml2 symlink package")}</p>
			{save.data == null ? (
				<Button
					className={"self-start"}
					onClick={() => save.mutate()}
					disabled={save.isPending}
				>
					{tc("projects:dialog:button:save package")}
				</Button>
			) : (
				<>
					<p>{tc("projects:dialog:libxml2 install saved package")}</p>
					<CommandBlock command={save.data.install_command} />
				</>
			)}
		</>
	);
}

function CommandBlock({ command }: { command: string }) {
	const copy = () => {
		void navigator.clipboard.writeText(command);
		toastNormal(tc("projects:toast:command copied"));
	};

	return (
		<div className={"flex items-center gap-2"}>
			<code
				className={
					"grow whitespace-pre-wrap break-all bg-secondary text-secondary-foreground px-2 py-2 compact:py-1.5 rounded-sm select-text text-sm"
				}
			>
				{command}
			</code>
			<Button variant={"ghost"} onClick={copy}>
				{tc("general:button:copy")}
			</Button>
		</div>
	);
}
