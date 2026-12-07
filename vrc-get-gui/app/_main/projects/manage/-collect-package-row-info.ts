/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

import { assertNever } from "@/lib/assert-never";
import type {
	TauriBasePackageInfo,
	TauriPackage,
	TauriProjectDetails,
	TauriUserRepository,
	TauriVersion,
} from "@/lib/bindings";
import { VRCSDK_PACKAGES } from "@/lib/constants";
import {
	compareUnityVersion,
	compareVersion,
	toVersionString,
} from "@/lib/version";
import { isUpgradingMajorly } from "./-use-package-change";

export type PackageLatestInfo =
	| {
			status: "none";
	  }
	| {
			status: "contains";
			pkg: TauriPackage;
			hasUnityIncompatibleLatest: boolean;
	  }
	| {
			status: "upgradable";
			pkg: TauriPackage;
			hasUnityIncompatibleLatest: boolean;
	  };

type UrlInfo = {
	// null source means URL comes from installed one which has the highest priority
	url: string;
	source: TauriVersion | null;
};

export interface PackageRowInfo {
	id: string;
	infoSource: TauriVersion;
	displayName: string;
	description: string;
	keywords: string[];
	unityCompatible: Map<string, TauriPackage>;
	unityIncompatible: Map<string, TauriPackage>;
	sources: Set<string>;
	isThereSource: boolean; // this will be true even if all sources are hidden
	visibleSources: Set<string>;
	installed: null | {
		version: TauriVersion;
		yanked: boolean;
	};
	latest: PackageLatestInfo;
	stableLatest: PackageLatestInfo;
	nonBreakingStableLatest: PackageLatestInfo;
	changelogUrl: null | UrlInfo;
	documentationUrl: null | UrlInfo;
}

export function combinePackagesAndProjectDetails(
	packages: TauriPackage[],
	project: TauriProjectDetails | null,
	hiddenRepositories?: string[] | null,
	hideLocalUserPackages?: boolean,
	definedRepositories: TauriUserRepository[] = [],
	showPrereleasePackages = false,
): PackageRowInfo[] {
	const hiddenRepositoriesSet = new Set(hiddenRepositories ?? []);

	function isUnityCompatible(
		pkg: TauriPackage,
		unityVersion: [number, number] | null,
	) {
		// Keep in sync with rust logic
		if (unityVersion == null) return true;
		if (pkg.unity == null) return true;

		// vrcsdk exceptions for unity version
		const isVrcSdk = VRCSDK_PACKAGES.includes(pkg.name);
		const isResolver = pkg.name === "com.vrchat.core.vpm-resolver";
		if (isVrcSdk) {
			if (pkg.version.major === 3 && pkg.version.minor <= 4) {
				return unityVersion[0] === 2019;
			}
		} else if (isResolver) {
			if (
				pkg.version.major === 0 &&
				pkg.version.minor === 1 &&
				pkg.version.patch <= 26
			) {
				return unityVersion[0] === 2019;
			}
		}

		if ((isVrcSdk || isResolver) && pkg.unity != null) {
			return (
				unityVersion[0] === pkg.unity[0] && unityVersion[1] === pkg.unity[1]
			);
		}

		return compareUnityVersion(pkg.unity, unityVersion) <= 0;
	}

	const yankedVersions = new Set<`${string}:${string}`>();
	const knownPackages = new Set<string>();
	const packagesPerRepository = new Map<string, TauriPackage[]>();
	const hiddenPackagesPerRepository = new Map<string, TauriPackage[]>();
	const userPackages: TauriPackage[] = [];
	const hiddenUserPackages: TauriPackage[] = [];

	for (const pkg of packages) {
		if (!showPrereleasePackages && pkg.version.pre) continue;

		if (pkg.is_yanked) {
			yankedVersions.add(`${pkg.name}:${toVersionString(pkg.version)}`);
			continue;
		}

		knownPackages.add(pkg.name);

		let packages: TauriPackage[];
		// check the repository is visible
		if (pkg.source === "LocalUser") {
			if (hideLocalUserPackages) {
				packages = hiddenUserPackages;
			} else {
				packages = userPackages;
			}
		} else if ("Remote" in pkg.source) {
			if (hiddenRepositoriesSet.has(pkg.source.Remote.id)) {
				packages = hiddenPackagesPerRepository.get(pkg.source.Remote.id) ?? [];
				hiddenPackagesPerRepository.set(pkg.source.Remote.id, packages);
			} else {
				packages = packagesPerRepository.get(pkg.source.Remote.id) ?? [];
				packagesPerRepository.set(pkg.source.Remote.id, packages);
			}
		} else {
			assertNever(pkg.source);
		}

		packages.push(pkg);
	}

	const packagesTable = new Map<string, PackageRowInfo>();

	const getRowInfo = (pkg: TauriBasePackageInfo): PackageRowInfo => {
		let packageRowInfo = packagesTable.get(pkg.name);
		if (packageRowInfo == null) {
			packagesTable.set(
				pkg.name,
				(packageRowInfo = {
					id: pkg.name,
					displayName: pkg.display_name ?? pkg.name,
					description: pkg.description ?? "",
					keywords: pkg.keywords,
					infoSource: pkg.version,
					unityCompatible: new Map(),
					unityIncompatible: new Map(),
					sources: new Set(),
					isThereSource: false,
					visibleSources: new Set(),
					installed: null,
					latest: { status: "none" },
					stableLatest: { status: "none" },
					nonBreakingStableLatest: { status: "none" },
					changelogUrl: null,
					documentationUrl: null,
				}),
			);
		}
		return packageRowInfo;
	};

	function addPackage(pkg: TauriPackage) {
		const packageRowInfo = getRowInfo(pkg);
		packageRowInfo.isThereSource = true;

		setUrlInfo(packageRowInfo, "changelogUrl", pkg.changelog_url, pkg.version);
		setUrlInfo(
			packageRowInfo,
			"documentationUrl",
			pkg.documentation_url,
			pkg.version,
		);

		if (compareVersion(pkg.version, packageRowInfo.infoSource) > 0) {
			// use display name from the latest version
			packageRowInfo.infoSource = pkg.version;
			packageRowInfo.displayName = pkg.display_name ?? pkg.name;
			packageRowInfo.description =
				pkg.description || packageRowInfo.description;
			packageRowInfo.keywords = pkg.keywords;
		}

		if (project == null || isUnityCompatible(pkg, project.unity)) {
			packageRowInfo.unityCompatible.set(toVersionString(pkg.version), pkg);
		} else {
			packageRowInfo.unityIncompatible.set(toVersionString(pkg.version), pkg);
		}

		if (pkg.source === "LocalUser") {
			packageRowInfo.sources.add("User");
			if (!hideLocalUserPackages) {
				packageRowInfo.visibleSources.add("User");
			}
		} else if ("Remote" in pkg.source) {
			packageRowInfo.sources.add(pkg.source.Remote.display_name);
			if (!hiddenRepositoriesSet.has(pkg.source.Remote.id)) {
				packageRowInfo.visibleSources.add(pkg.source.Remote.display_name);
			}
		}
	}

	// predefined repositories
	packagesPerRepository.get("com.vrchat.repos.official")?.forEach(addPackage);
	packagesPerRepository.get("com.vrchat.repos.curated")?.forEach(addPackage);
	userPackages.forEach(addPackage);
	hiddenUserPackages.forEach((pkg) => {
		const packageRowInfo = getRowInfo(pkg);
		packageRowInfo.isThereSource = true;
		if (pkg.source === "LocalUser") {
			packageRowInfo.sources.add("User");
		}
	});
	packagesPerRepository.delete("com.vrchat.repos.official");
	packagesPerRepository.delete("com.vrchat.repos.curated");

	// for repositories
	for (const definedRepository of definedRepositories) {
		packagesPerRepository.get(definedRepository.id)?.forEach(addPackage);
		packagesPerRepository.delete(definedRepository.id);
	}

	// in case of repository is not defined
	for (const packages of packagesPerRepository.values()) {
		packages.forEach(addPackage);
	}

	// process hidden repositories - only add to sources, not to version calculations
	for (const packages of hiddenPackagesPerRepository.values()) {
		packages.forEach((pkg) => {
			const packageRowInfo = getRowInfo(pkg);
			packageRowInfo.isThereSource = true;
			if (pkg.source !== "LocalUser") {
				packageRowInfo.sources.add(pkg.source.Remote.display_name);
			}
		});
	}

	// sort versions
	for (const value of packagesTable.values()) {
		value.unityCompatible = new Map(
			[...value.unityCompatible].sort(
				(a, b) => -compareVersion(a[1].version, b[1].version),
			),
		);
		value.unityIncompatible = new Map(
			[...value.unityIncompatible].sort(
				(a, b) => -compareVersion(a[1].version, b[1].version),
			),
		);
	}

	// set latest info
	for (const value of packagesTable.values()) {
		const hasLatest = value.unityCompatible.values().next();
		if (!hasLatest.done) {
			const latestPackage = hasLatest.value;
			let hasUnityIncompatibleLatest = false;

			const incompatibleLatestPackage = value.unityIncompatible
				.values()
				.next().value;
			if (
				incompatibleLatestPackage &&
				compareVersion(
					latestPackage.version,
					incompatibleLatestPackage.version,
				) < 0
			) {
				hasUnityIncompatibleLatest = true;
			}

			value.latest = {
				status: "contains",
				pkg: latestPackage,
				hasUnityIncompatibleLatest,
			};

			value.stableLatest = findStableLatest(value);
			value.nonBreakingStableLatest = value.stableLatest;
		}
	}

	// set installed info
	if (project) {
		for (const [_, pkg] of project.installed_packages) {
			const packageRowInfo = getRowInfo(pkg);

			setUrlInfo(packageRowInfo, "changelogUrl", pkg.changelog_url, null);
			setUrlInfo(
				packageRowInfo,
				"documentationUrl",
				pkg.documentation_url,
				null,
			);

			// if installed, use the installed version to get the display name
			packageRowInfo.displayName = pkg.display_name ?? pkg.name;
			packageRowInfo.keywords = [...pkg.keywords, ...packageRowInfo.keywords];
			packageRowInfo.installed = {
				version: pkg.version,
				yanked:
					pkg.is_yanked ||
					yankedVersions.has(`${pkg.name}:${toVersionString(pkg.version)}`),
			};
			packageRowInfo.isThereSource = true;

			// if we have the latest version, check if it's upgradable
			if (packageRowInfo.latest.status !== "none") {
				const compare = compareVersion(
					pkg.version,
					packageRowInfo.latest.pkg.version,
				);
				if (compare < 0) {
					packageRowInfo.latest = {
						status: "upgradable",
						pkg: packageRowInfo.latest.pkg,
						hasUnityIncompatibleLatest:
							packageRowInfo.latest.hasUnityIncompatibleLatest,
					};
				}
			}
			if (packageRowInfo.stableLatest.status !== "none") {
				const compare = compareVersion(
					pkg.version,
					packageRowInfo.stableLatest.pkg.version,
				);
				if (compare < 0) {
					packageRowInfo.stableLatest = {
						status: "upgradable",
						pkg: packageRowInfo.stableLatest.pkg,
						hasUnityIncompatibleLatest:
							packageRowInfo.stableLatest.hasUnityIncompatibleLatest,
					};
				}
			}

			const nonBreakingStableLatest = findStableLatest(
				packageRowInfo,
				(candidate) =>
					!isUpgradingMajorly(pkg.name, pkg.version, candidate.version),
			);
			if (
				nonBreakingStableLatest.status !== "none" &&
				compareVersion(pkg.version, nonBreakingStableLatest.pkg.version) < 0
			) {
				packageRowInfo.nonBreakingStableLatest = {
					...nonBreakingStableLatest,
					status: "upgradable",
				};
			} else {
				packageRowInfo.nonBreakingStableLatest = nonBreakingStableLatest;
			}
		}
	}

	const isAvatarsSdkInstalled =
		packagesTable.get("com.vrchat.avatars")?.installed != null;
	const isWorldsSdkInstalled =
		packagesTable.get("com.vrchat.worlds")?.installed != null;
	if (isAvatarsSdkInstalled !== isWorldsSdkInstalled) {
		// if either avatars or worlds sdk is installed, remove the packages for the other SDK.

		// collect dependant packages
		const dependantPackages = new Map<string, Set<string>>();
		for (const pkg of packagesTable.values()) {
			if (pkg.latest.status !== "none") {
				for (const dependency of pkg.latest.pkg.vpm_dependencies) {
					let packageInfo = dependantPackages.get(dependency);
					if (packageInfo === undefined) {
						dependantPackages.set(dependency, (packageInfo = new Set()));
					}
					packageInfo.add(pkg.id);
				}
			}
		}

		const toRemove = new Set<string>();

		// remove the other SDK
		if (isAvatarsSdkInstalled) {
			toRemove.add("com.vrchat.worlds");
		} else if (isWorldsSdkInstalled) {
			toRemove.add("com.vrchat.avatars");
		}

		// update forAvatars and forWorlds recursively
		while (toRemove.size > 0) {
			// biome-ignore lint/style/noNonNullAssertion: we know it's not empty
			const pkgId = [...toRemove].pop()!;
			toRemove.delete(pkgId);

			const packageRowInfo = packagesTable.get(pkgId);
			if (packageRowInfo?.installed != null) continue;
			if (!packagesTable.delete(pkgId)) continue; // already removed

			const dependants = dependantPackages.get(pkgId);
			if (dependants != null)
				for (const dependant of dependants) toRemove.add(dependant);
		}
	}

	if (project) {
		for (const [_, pkg] of project.installed_packages) {
			for (const legacyPackage of pkg.legacy_packages) {
				if (packagesTable.get(legacyPackage)?.installed != null) continue;
				packagesTable.delete(legacyPackage);
			}
		}
	}

	const asArray = Array.from(packagesTable.values());

	// put installed first
	asArray.sort((a, b) => {
		if (a.installed && !b.installed) return -1;
		if (!a.installed && b.installed) return 1;
		return 0;
	});

	return asArray;
}

// unityCompatible and unityIncompatible must be sorted from newest to oldest
function findStableLatest(
	row: PackageRowInfo,
	filter: (pkg: TauriPackage) => boolean = () => true,
): PackageLatestInfo {
	function findFirstStable(
		values: IterableIterator<TauriPackage>,
	): TauriPackage | null {
		for (const pkg of values) {
			if (pkg.version.pre === "" && filter(pkg)) return pkg;
		}
		return null;
	}

	const latest = findFirstStable(row.unityCompatible.values());
	if (latest == null) return { status: "none" };

	const incompatibleLatest = findFirstStable(row.unityIncompatible.values());

	return {
		status: "contains",
		pkg: latest,
		hasUnityIncompatibleLatest:
			incompatibleLatest != null &&
			compareVersion(latest.version, incompatibleLatest.version) < 0,
	};
}

function setUrlInfo<K extends string>(
	obj: { [P in K]: null | UrlInfo },
	key: K,
	url: string | null,
	version: TauriVersion | null,
) {
	if (url == null) return;
	const current = obj[key];
	if (current == null) {
		obj[key] = { url, source: version };
	} else {
		if (version == null) {
			obj[key] = { url, source: version };
		} else if (current.source == null) {
			// do not update
		} else if (compareVersion(current.source, version) < 0) {
			// if this version is newer than current, update
			obj[key] = { url, source: version };
		}
	}
}
