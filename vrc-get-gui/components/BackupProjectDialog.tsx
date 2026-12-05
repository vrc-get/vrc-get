/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

import { useMutation } from "@tanstack/react-query";
import type React from "react";
import { useMemo, useRef, useState } from "react";
import { Button } from "@/components/ui/button";
import { DialogFooter, DialogTitle } from "@/components/ui/dialog";
import { Progress } from "@/components/ui/progress";
import {
	Select,
	SelectContent,
	SelectItem,
	SelectTrigger,
	SelectValue,
} from "@/components/ui/select";
import { assertNever } from "@/lib/assert-never";
import type {
	TauriCreateBackupProgress,
	TauriProjectBackupInformation,
} from "@/lib/bindings";
import { commands } from "@/lib/bindings";
import { callAsyncCommand } from "@/lib/call-async-command";
import type { DialogContext } from "@/lib/dialog";
import { tc, tt } from "@/lib/i18n";
import { nameFromPath } from "@/lib/os";
import {
	toastError,
	toastNormal,
	toastSuccess,
	toastThrownError,
} from "@/lib/toast";

export function BackupProjectDialog({
	projectPath,
	projectBackupInformation,
	dialog,
	header,
}: {
	projectPath: string;
	projectBackupInformation: TauriProjectBackupInformation;
	dialog: DialogContext<null | "cancelled">;
	header?: React.ReactNode;
}) {
	// Backup Location Selector
	const [backupBaseLocation, setBackupBaseLocation] = useState(
		projectBackupInformation.default_path,
	);
	const [lastPickedLocation, setLastPickedLocation] =
		useState(backupBaseLocation);

	const recentProjectLocations = useMemo(() => {
		const copied = [...projectBackupInformation.recent_backup_locations];
		copied.reverse();
		return copied;
	}, [projectBackupInformation]);

	const usePickBackupDefaultPath = useMutation({
		mutationFn: () => commands.environmentPickProjectBackupPath(),
		onSuccess: (result) => {
			switch (result.type) {
				case "NoFolderSelected":
					// no-op
					break;
				case "InvalidSelection":
					toastError(tt("general:toast:invalid directory"));
					break;
				case "Successful":
					setBackupBaseLocation(result.new_path);
					setLastPickedLocation(result.new_path);
					break;
				default:
					assertNever(result);
			}
		},
		onError: (e) => {
			console.error(e);
			toastThrownError(e);
		},
	});

	// Backup Operation
	const [isBackingUp, setIsBackingUp] = useState(false);
	const [progress, setProgress] = useState<TauriCreateBackupProgress>({
		proceed: 0,
		total: 1,
		last_proceed: "",
	});

	const cancelRef = useRef<() => void>(undefined);
	const startBackup = () => {
		setIsBackingUp(true);

		const [cancel, promise] = callAsyncCommand(
			commands.projectCreateBackup,
			[projectPath, backupBaseLocation],
			(progress) => {
				setProgress((prev) => {
					if (prev.proceed > progress.proceed) return prev;
					return progress;
				});
			},
		);

		cancelRef.current = cancel;

		promise
			.then((x) => {
				if (!header) {
					if (x === "cancelled") {
						toastNormal(tc("projects:toast:backup canceled"));
					} else {
						toastSuccess(
							tc("projects:toast:backup succeeded with name", {
								name: nameFromPath(x.backup_path),
							}),
						);
					}
				}
				return x === "cancelled" ? x : null;
			})
			.then(dialog.close, dialog.error);
	};

	return (
		<div className={"contents whitespace-normal"}>
			<DialogTitle>{header ?? tc("projects:dialog:backup header")}</DialogTitle>
			{isBackingUp ? (
				<div>
					<p>
						{tc("projects:dialog:creating backup of...", {
							name: nameFromPath(projectPath),
						})}
					</p>
					<p>
						{tc("projects:dialog:proceed k/n", {
							count: progress.proceed,
							total: progress.total,
						})}
					</p>
					<p className={"overflow-hidden w-full whitespace-pre"}>
						{progress.last_proceed || "Collecting files..."}
					</p>
					<Progress value={progress.proceed} max={progress.total} />
				</div>
			) : (
				<div className={"space-y-2"}>
					<p>{tc("projects:dialog:select backup location")}</p>
					<div className={"flex gap-1 items-center"}>
						<Select value={""} onValueChange={(v) => setBackupBaseLocation(v)}>
							<SelectTrigger>
								<SelectValue placeholder={backupBaseLocation} />
							</SelectTrigger>
							<SelectContent>
								{!recentProjectLocations.includes(lastPickedLocation) && (
									<SelectItem value={lastPickedLocation}>
										{lastPickedLocation}
									</SelectItem>
								)}
								{recentProjectLocations.map((path) => (
									<SelectItem value={path} key={path}>
										{path}
									</SelectItem>
								))}
							</SelectContent>
						</Select>
						<Button
							className="flex-none px-4"
							onClick={() => usePickBackupDefaultPath.mutate()}
						>
							{tc("general:button:select")}
						</Button>
					</div>
				</div>
			)}
			<DialogFooter className={"gap-2"}>
				<Button
					onClick={() =>
						isBackingUp ? cancelRef.current?.() : dialog.close("cancelled")
					}
				>
					{tc("general:button:cancel")}
				</Button>
				{!isBackingUp && (
					<Button variant={"success"} onClick={() => startBackup()}>
						{tc("projects:backup")}
					</Button>
				)}
			</DialogFooter>
		</div>
	);
}
