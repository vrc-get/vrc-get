/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

import { LoaderCircle } from "lucide-react";
import { WarningMessage } from "@/components/common-setting-parts";
import { Button } from "@/components/ui/button";
import { DialogFooter, DialogTitle } from "@/components/ui/dialog";
import { UnitySelectorDialog } from "@/components/unity-selector-dialog";
import { commands, type TauriUnityVersions } from "@/lib/bindings";
import { type DialogContext, openSingleDialog } from "@/lib/dialog";
import i18next, { tc } from "@/lib/i18n";
import { toastError, toastNormal, toastThrownError } from "@/lib/toast";
import { confirmUnityDependencies } from "@/lib/unity-dependency";
import { useRecheckUnity } from "@/lib/unity-detection";
import { parseUnityVersion } from "@/lib/version";

type UnityInstallations = TauriUnityVersions["unity_paths"];

type FoundUnity =
	| { type: "exact"; installations: UnityInstallations }
	| {
			type: "alternative";
			alternativeVersion: string;
			installations: UnityInstallations;
	  };

function findUnityToOpen(
	unityVersions: TauriUnityVersions,
	unityVersion: string,
): FoundUnity | null {
	const installations = unityVersions.unity_paths.filter(
		([_p, v, _i]) => v === unityVersion,
	);
	if (installations.length !== 0) return { type: "exact", installations };

	const alternativeVersion =
		parseUnityVersion(unityVersion)?.chinaIncrement == null
			? `${unityVersion}c1`
			: unityVersion.replace(/c\d+$/, "");
	const altInstallations = unityVersions.unity_paths.filter(
		([_p, v, _i]) => v === alternativeVersion,
	);
	if (altInstallations.length !== 0)
		return {
			type: "alternative",
			alternativeVersion,
			installations: altInstallations,
		};

	return null;
}

export async function openUnity(
	projectPath: string,
	unityVersion: string | null,
	unityRevision?: string | null,
) {
	if (unityVersion == null) {
		toastError(i18next.t("projects:toast:invalid project unity version"));
		return;
	}
	let [unityVersions, selectedPath] = await Promise.all([
		commands.environmentUnityVersions(),
		commands.projectGetUnityPath(projectPath),
	]);
	if (unityVersions == null) {
		toastError(
			i18next.t("projects:toast:match version unity not found", {
				unity: unityVersion,
			}),
		);
		return;
	}

	let found = findUnityToOpen(unityVersions, unityVersion);

	if (found?.type !== "exact") {
		if (await commands.environmentIsLoadingFromUnityHubInProgress()) {
			toastNormal(tc("projects:toast:loading unity from unity hub"));
			await commands.environmentWaitForUnityHubUpdate();
			unityVersions = await commands.environmentUnityVersions();
			found = findUnityToOpen(unityVersions, unityVersion);
		}
	}

	if (found == null) {
		// If there is revision information, we can ask unity hub for install
		if (!unityRevision) {
			toastError(
				tc("projects:toast:match version unity not found", {
					unity: unityVersion,
				}),
			);
			return;
		}
		found = await openSingleDialog(UnityInstallWindow, {
			expectedVersion: unityVersion,
			installWithUnityHubLink: `unityhub://${unityVersion}/${unityRevision}`,
		});
		if (found == null) return;
	}

	if (found.type === "alternative") {
		// if requested version is not china version and china version is available, suggest using china version
		// if requested version is china version and international version is available, suggest using international version
		const askForChina = parseUnityVersion(unityVersion)?.chinaIncrement == null;
		const useAlternative = await openSingleDialog(
			askForChina ? AskForChinaRevision : AskForInternationalRevision,
			{
				expectedVersion: unityVersion,
				alternativeVersion: found.alternativeVersion,
			},
		);
		if (!useAlternative) return;
	}

	await openUnityWith(found.installations, selectedPath, projectPath);
}

async function openUnityWith(
	foundVersions: UnityInstallations,
	selectedPath: string | null,
	projectPath: string,
) {
	try {
		if (foundVersions.length === 1) {
			if (selectedPath) {
				if (foundVersions[0][0] !== selectedPath) {
					// if only unity is not
					void commands.projectSetUnityPath(projectPath, null);
				}
			}
			await launchUnity(projectPath, foundVersions[0]);
		} else {
			if (selectedPath) {
				const found = foundVersions.find(([p, _v, _i]) => p === selectedPath);
				if (found) {
					await launchUnity(projectPath, found);
					return;
				}
			}
			const selected = await openSingleDialog(UnitySelectorDialog, {
				unityVersions: foundVersions,
				supportKeepUsing: true,
			});
			if (selected == null) return;
			if (selected.keepUsingThisVersion) {
				void commands.projectSetUnityPath(projectPath, selected.unityPath);
			}
			await launchUnity(
				projectPath,
				foundVersions.find(([p]) => p === selected.unityPath) ?? [
					selected.unityPath,
					null,
				],
			);
		}
	} catch (e) {
		toastThrownError(e);
	}
}

async function launchUnity(
	projectPath: string,
	[unityPath, unityVersion]: readonly [string, string | null, ...unknown[]],
) {
	if (!(await confirmUnityDependencies(unityPath, unityVersion))) return;
	const result = await commands.projectOpenUnity(projectPath, unityPath);
	if (result) toastNormal(i18next.t("projects:toast:opening unity..."));
	else toastError(i18next.t("projects:toast:unity already running"));
}

function UnityInstallWindow({
	expectedVersion,
	installWithUnityHubLink,
	dialog,
}: {
	expectedVersion: string;
	installWithUnityHubLink: string;
	dialog: DialogContext<FoundUnity | null>;
}) {
	const { rechecking, notFound, recheck } = useRecheckUnity(
		(unityVersions) => findUnityToOpen(unityVersions, expectedVersion),
		(found) => dialog.close(found),
	);

	const openUnityHub = async () => {
		await commands.utilOpenUrlNocheck(installWithUnityHubLink);
	};

	return (
		<>
			<DialogTitle>{tc("projects:dialog:unity not found")}</DialogTitle>
			<div>
				<p>
					{tc("projects:dialog:unity version of the project not found", {
						unity: expectedVersion,
					})}
				</p>
				{notFound && (
					<div className={"mt-2"}>
						<WarningMessage>
							{tc("projects:dialog:unity still not found", {
								unity: expectedVersion,
							})}
						</WarningMessage>
					</div>
				)}
			</div>
			<DialogFooter className={"gap-2"}>
				<Button onClick={openUnityHub}>
					{tc("projects:dialog:open unity hub")}
				</Button>
				<Button onClick={recheck} disabled={rechecking} aria-busy={rechecking}>
					<span className="inline-flex items-center gap-2">
						{rechecking && (
							<LoaderCircle className="size-4 animate-spin" aria-hidden />
						)}
						{tc("general:button:check installation")}
					</span>
				</Button>
				<Button onClick={() => dialog.close(null)} className="mr-1">
					{tc("general:button:close")}
				</Button>
			</DialogFooter>
		</>
	);
}

function AskForChinaRevision({
	expectedVersion,
	alternativeVersion,
	dialog,
}: {
	expectedVersion: string;
	alternativeVersion: string;
	dialog: DialogContext<boolean>;
}) {
	return (
		<>
			<DialogTitle>
				{tc("projects:dialog:unity not found but china found")}
			</DialogTitle>
			<div>
				<p>
					{tc(
						"projects:dialog:unity version of the project not found but china found",
						{
							expectedUnity: expectedVersion,
							chinaUnity: alternativeVersion,
						},
					)}
				</p>
			</div>
			<DialogFooter className={"gap-2"}>
				<Button onClick={() => dialog.close(true)}>
					{tc("projects:dialog:use china version")}
				</Button>
				<Button onClick={() => dialog.close(false)} className="mr-1">
					{tc("general:button:close")}
				</Button>
			</DialogFooter>
		</>
	);
}

function AskForInternationalRevision({
	expectedVersion,
	alternativeVersion,
	dialog,
}: {
	expectedVersion: string;
	alternativeVersion: string;
	dialog: DialogContext<boolean>;
}) {
	return (
		<>
			<DialogTitle>
				{tc("projects:dialog:unity not found but international found")}
			</DialogTitle>
			<div>
				<p>
					{tc(
						"projects:dialog:unity version of the project not found but international found",
						{
							expectedUnity: expectedVersion,
							internationalUnity: alternativeVersion,
						},
					)}
				</p>
			</div>
			<DialogFooter className={"gap-2"}>
				<Button onClick={() => dialog.close(true)}>
					{tc("projects:dialog:use international version")}
				</Button>
				<Button onClick={() => dialog.close(false)} className="mr-1">
					{tc("general:button:close")}
				</Button>
			</DialogFooter>
		</>
	);
}
