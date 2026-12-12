/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

"use client";

import { QueryClientProvider } from "@tanstack/react-query";
import { useNavigate } from "@tanstack/react-router";
import type React from "react";
import { Suspense, useCallback, useEffect, useEffectEvent } from "react";
import { useTranslation } from "react-i18next";
import { ToastContainer } from "react-toastify";
import Loading from "@/app/-loading";
import { CheckForUpdateMessage } from "@/components/CheckForUpdateMessage";
import { TooltipProvider } from "@/components/ui/tooltip";
import type { LogEntry, TauriImportTemplateResult } from "@/lib/bindings";
import { commands } from "@/lib/bindings";
import { checkForUpdate } from "@/lib/check-for-update";
import { DialogRoot, openSingleDialog } from "@/lib/dialog";
import { isFindKey, isLanguageCycleKey, useDocumentEvent } from "@/lib/events";
import { cycleLanguage, tc } from "@/lib/i18n";
import { processResult } from "@/lib/import-templates";
import { queryClient } from "@/lib/query-client";
import {
	toastError,
	toastSuccess,
	toastThrownError,
	toastWarning,
} from "@/lib/toast";
import { useTauriListen } from "@/lib/use-tauri-listen";

export function Providers({ children }: { children: React.ReactNode }) {
	const navigate = useNavigate();

	const showToastForLog = useEffectEvent((entry: LogEntry) => {
		if (entry.level === "Error" && (entry.gui_toast ?? true)) {
			toastError(entry.message);
		} else if (entry.level === "Warn" && (entry.gui_toast ?? false)) {
			toastWarning(entry.message);
		}
	});

	useTauriListen<LogEntry>("log", (event) => {
		showToastForLog(event.payload);
	});

	useEffect(() => {
		commands.utilGetLogEntries().then((value) => {
			for (const entry of value) {
				showToastForLog(entry);
			}
		});
	}, []);

	const moveToRepositories = useCallback(() => {
		if (location.pathname !== "/packages/repositories") {
			navigate({ to: "/packages/repositories" });
		}
	}, [navigate]);

	useTauriListen<null>("deep-link-add-repository", (_) => {
		moveToRepositories();
	});

	useEffect(() => {
		let cancel = false;
		commands.deepLinkHasAddRepository().then((has) => {
			if (cancel) return;
			if (has) {
				moveToRepositories();
			}
		});
		return () => {
			cancel = true;
		};
	}, [moveToRepositories]);

	useTauriListen<null>("unity-installations-updated", () => {
		void queryClient.invalidateQueries({
			queryKey: ["environmentUnityVersions"],
		});
	});

	useTauriListen<TauriImportTemplateResult>(
		"templates-imported",
		async ({ payload: result }) => {
			try {
				await processResult(result);
			} catch (e) {
				console.error(e);
				toastThrownError(e);
			}
		},
	);

	useEffect(() => {
		(async () => {
			const count = await commands.deepLinkImportedClearNonToastedCount();
			if (count !== 0) {
				toastSuccess(tc("templates:toast:imported n templates", { count }));
			}
		})();
	}, []);

	const { i18n } = useTranslation();

	useEffect(() => {
		let cancel = false;
		(async () => {
			try {
				if (import.meta.env.DEV) return;
				const checkVersion = await checkForUpdate();
				if (cancel) return;
				if (checkVersion) {
					await openSingleDialog(CheckForUpdateMessage, {
						response: checkVersion,
					});
				}
			} catch (e) {
				toastThrownError(e);
				console.error(e);
			}
		})();
		return () => {
			cancel = true;
		};
	}, []);

	useDocumentEvent(
		"keydown",
		(e) => {
			if (isFindKey(e)) {
				e.preventDefault();
			}
			if (import.meta.env.DEV && isLanguageCycleKey(e)) {
				e.preventDefault();
				void cycleLanguage(e.shiftKey ? -1 : 1);
			}
		},
		[],
	);

	return (
		<>
			<ToastContainer
				position="bottom-right"
				autoClose={3000}
				hideProgressBar={false}
				newestOnTop={false}
				closeOnClick
				rtl={false}
				pauseOnFocusLoss
				draggable
				pauseOnHover
				theme="light"
				className={"whitespace-normal"}
			/>
			<QueryClientProvider client={queryClient}>
				<TooltipProvider>
					<div lang={i18n.language} className="contents">
						<Suspense fallback={<Loading />}>{children}</Suspense>
					</div>
					<DialogRoot />
				</TooltipProvider>
			</QueryClientProvider>
		</>
	);
}
