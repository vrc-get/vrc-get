/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useLocation, useRouter } from "@tanstack/react-router";
import { useState } from "react";
import { Button } from "@/components/ui/button";
import { DialogFooter, DialogTitle } from "@/components/ui/dialog";
import { commands } from "@/lib/bindings";
import type { DialogContext } from "@/lib/dialog";
import { tc, tt } from "@/lib/i18n";
import { nameFromPath } from "@/lib/os";
import { toastSuccess, toastThrownError } from "@/lib/toast";

type Project = {
	path: string;
	is_exists: boolean;
};

export function RemoveProjectDialog({
	project,
	dialog,
}: {
	project: Project;
	dialog: DialogContext<boolean>;
}) {
	const queryClient = useQueryClient();
	const router = useRouter();
	const location = useLocation();

	// error message if moving the project directory to the trash failed.
	// In that case, the project is kept in the list and the user can choose what to do next.
	const [directoryRemovalError, setDirectoryRemovalError] = useState<
		string | null
	>(null);

	const removeProject = useMutation({
		mutationFn: async ({
			project,
			removeDir,
		}: {
			project: Project;
			removeDir: boolean;
		}) => {
			return await commands.environmentRemoveProjectByPath(
				project.path,
				removeDir,
			);
		},
		onMutate: () => {
			setDirectoryRemovalError(null);
		},
		onSuccess: async (result) => {
			if (result.type === "DirectoryRemovalFailed") {
				setDirectoryRemovalError(result.message);
				return;
			}
			dialog.close(true);
			toastSuccess(tt("projects:toast:project removed"));
			await queryClient.invalidateQueries({
				queryKey: ["environmentProjects"],
			});
			if (
				location.pathname === "/projects/manage" &&
				location.search.projectPath === project.path
			) {
				router.history.back();
			}
		},
		onError: async (e) => {
			console.error(e);
			dialog.close(false);
			toastThrownError(e);
			await queryClient.invalidateQueries({
				queryKey: ["environmentProjects"],
			});
		},
	});

	return (
		<div className={"contents whitespace-normal"}>
			<DialogTitle>{tc("projects:remove project")}</DialogTitle>
			<div>
				{removeProject.isPending ? (
					<p className={"font-normal"}>
						{tc("projects:dialog:removing project...", {
							name: nameFromPath(project.path),
						})}
					</p>
				) : directoryRemovalError != null ? (
					<>
						<p>
							{tc("projects:dialog:remove directory failed description", {
								name: nameFromPath(project.path),
							})}
						</p>
						<p className={"mt-2 text-sm text-muted-foreground break-all"}>
							{directoryRemovalError}
						</p>
					</>
				) : (
					<p className={"font-normal"}>
						{tc("projects:dialog:warn removing project", {
							name: nameFromPath(project.path),
						})}
					</p>
				)}
			</div>
			<DialogFooter className={"flex gap-2"}>
				<Button
					onClick={() => dialog.close(false)}
					disabled={removeProject.isPending}
				>
					{tc("general:button:cancel")}
				</Button>
				<Button
					onClick={() => removeProject.mutate({ project, removeDir: false })}
					className="px-2"
					disabled={removeProject.isPending}
				>
					{tc("projects:button:remove from list")}
				</Button>
				<Button
					onClick={() => removeProject.mutate({ project, removeDir: true })}
					variant={"destructive"}
					className="px-2"
					disabled={!project.is_exists || removeProject.isPending}
				>
					{!(directoryRemovalError != null && !removeProject.isPending)
						? tc("projects:button:remove directory")
						: tc("projects:button:retry remove directory")}
				</Button>
			</DialogFooter>
		</div>
	);
}
