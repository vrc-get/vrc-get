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
import { type ReactNode, useState } from "react";
import { WarningMessage } from "@/components/common-setting-parts";
import { Button } from "@/components/ui/button";
import { DialogFooter, DialogTitle } from "@/components/ui/dialog";
import { assertNever } from "@/lib/assert-never";
import { commands, type MissingUnityDependency } from "@/lib/bindings";
import {
	type DialogApi,
	type DialogContext,
	openSingleDialog,
} from "@/lib/dialog";
import { tc } from "@/lib/i18n";
import { toastThrownError } from "@/lib/toast";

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

function MissingUnityDependencyDialog({
	target,
	missing,
	dialog,
}: {
	target: CheckTarget;
	missing: MissingUnityDependency;
	dialog: DialogContext<"rechecked" | "continue" | "cancel">;
}) {
	const [stillMissing, setStillMissing] = useState(false);

	const recheck = useMutation({
		mutationFn: () => checkUnityDependencies(target),
		onMutate: () => setStillMissing(false),
		onSuccess: (result) => {
			if (result?.type === missing.type) setStillMissing(true);
			else dialog.close("rechecked");
		},
	});

	let body: ReactNode;
	switch (missing.type) {
		case "Rosetta":
			body = <RosettaBody stillMissing={stillMissing} />;
			break;
		default:
			assertNever(missing.type);
	}

	return (
		<>
			{body}
			<DialogFooter className={"gap-2"}>
				<Button
					onClick={() => recheck.mutate()}
					disabled={recheck.isPending}
					aria-busy={recheck.isPending}
				>
					<span className="inline-flex items-center gap-2">
						{recheck.isPending && (
							<LoaderCircle className="size-4 animate-spin" aria-hidden />
						)}
						{tc("projects:dialog:recheck unity dependency")}
					</span>
				</Button>
				<Button onClick={() => dialog.close("continue")}>
					{tc("projects:dialog:continue without unity dependency")}
				</Button>
				<Button onClick={() => dialog.close("cancel")} className="mr-1">
					{tc("general:button:close")}
				</Button>
			</DialogFooter>
		</>
	);
}

function RosettaBody({ stillMissing }: { stillMissing: boolean }) {
	const install = useMutation({
		mutationFn: commands.unityDependencyInstallRosetta,
		onError: toastThrownError,
	});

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
		</>
	);
}
