/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

use common::*;
use std::collections::HashSet;
use std::io;
use std::path::Path;
use vrc_get_vpm::PackageManifest;
use vrc_get_vpm::io::IoTrait;
use vrc_get_vpm::unity_project::pending_project_changes::RemoveReason;
use vrc_get_vpm::unity_project::{AddPackageErr, AddPackageOperation};
use vrc_get_vpm::version::Version;

mod common;

// region basic operations

#[test]
fn add_to_dependencies() {
    block_on(async {
        let project = VirtualProjectBuilder::new().build().await.unwrap();

        let collection = PackageCollectionBuilder::new()
            .add(
                PackageManifest::new("com.vrchat.avatars", Version::new(1, 0, 0))
                    .add_vpm_dependency("com.vrchat.base", "1.0.0"),
            )
            .add(PackageManifest::new(
                "com.vrchat.base",
                Version::new(1, 0, 0),
            ))
            .build();

        let avatars_package = collection.get_package("com.vrchat.avatars", Version::new(1, 0, 0));
        let base_package = collection.get_package("com.vrchat.base", Version::new(1, 0, 0));

        let result = project
            .add_package_request(
                &collection,
                &[avatars_package],
                AddPackageOperation::InstallToDependencies,
                false,
            )
            .await
            .unwrap();

        assert_len!(result.package_changes(), 2);
        assert_len!(result.remove_legacy_folders(), 0);
        assert_len!(result.remove_legacy_files(), 0);
        assert_len!(result.conflicts(), 0);

        assert_installing_to_both(&result, &avatars_package);
        assert_installing_to_locked_only(&result, &base_package);
    })
}

#[test]
fn install_already_installed_in_locked_to_locked() {
    block_on(async {
        let project = VirtualProjectBuilder::new()
            .add_dependency("com.vrchat.avatars", Version::new(1, 0, 0))
            .add_locked(
                "com.vrchat.avatars",
                Version::new(1, 0, 0),
                &[("com.vrchat.base", "1.0.0")],
            )
            .add_locked("com.vrchat.base", Version::new(1, 0, 0), &[])
            .build()
            .await
            .unwrap();

        let collection = PackageCollectionBuilder::new()
            .add(
                PackageManifest::new("com.vrchat.avatars", Version::new(1, 0, 0))
                    .add_vpm_dependency("com.vrchat.base", "1.0.0"),
            )
            .add(PackageManifest::new(
                "com.vrchat.base",
                Version::new(1, 0, 0),
            ))
            .build();

        let avatars_package = collection.get_package("com.vrchat.avatars", Version::new(1, 0, 0));

        let result = project
            .add_package_request(
                &collection,
                &[avatars_package],
                AddPackageOperation::UpgradeLocked,
                false,
            )
            .await
            .unwrap();

        assert_len!(result.package_changes(), 0);
        assert_len!(result.remove_legacy_folders(), 0);
        assert_len!(result.remove_legacy_files(), 0);
        assert_len!(result.conflicts(), 0);
    })
}

#[test]
fn install_already_installed_in_locked_to_dependencies() {
    block_on(async {
        let project = VirtualProjectBuilder::new()
            .add_dependency("com.vrchat.avatars", Version::new(1, 0, 0))
            .add_locked(
                "com.vrchat.avatars",
                Version::new(1, 0, 0),
                &[("com.vrchat.base", "1.0.0")],
            )
            .add_locked("com.vrchat.base", Version::new(1, 0, 0), &[])
            .build()
            .await
            .unwrap();

        let collection = PackageCollectionBuilder::new()
            .add(
                PackageManifest::new("com.vrchat.avatars", Version::new(1, 0, 0))
                    .add_vpm_dependency("com.vrchat.base", "1.0.0"),
            )
            .add(PackageManifest::new(
                "com.vrchat.base",
                Version::new(1, 0, 0),
            ))
            .build();

        let base_package = collection.get_package("com.vrchat.base", Version::new(1, 0, 0));

        let result = project
            .add_package_request(
                &collection,
                &[base_package],
                AddPackageOperation::InstallToDependencies,
                false,
            )
            .await
            .unwrap();

        assert_len!(result.package_changes(), 1);
        assert_len!(result.remove_legacy_folders(), 0);
        assert_len!(result.remove_legacy_files(), 0);
        assert_len!(result.conflicts(), 0);

        assert_installing_to_dependencies_only(&result, "com.vrchat.base", Version::new(1, 0, 0));
    })
}

#[test]
fn install_already_installed_in_dependencies_to_dependencies() {
    block_on(async {
        let project = VirtualProjectBuilder::new()
            .add_dependency("com.vrchat.avatars", Version::new(1, 0, 0))
            .add_locked(
                "com.vrchat.avatars",
                Version::new(1, 0, 0),
                &[("com.vrchat.base", "1.0.0")],
            )
            .add_locked("com.vrchat.base", Version::new(1, 0, 0), &[])
            .build()
            .await
            .unwrap();

        let collection = PackageCollectionBuilder::new()
            .add(
                PackageManifest::new("com.vrchat.avatars", Version::new(1, 0, 0))
                    .add_vpm_dependency("com.vrchat.base", "1.0.0"),
            )
            .add(PackageManifest::new(
                "com.vrchat.base",
                Version::new(1, 0, 0),
            ))
            .build();

        let avatars_package = collection.get_package("com.vrchat.avatars", Version::new(1, 0, 0));

        let result = project
            .add_package_request(
                &collection,
                &[avatars_package],
                AddPackageOperation::InstallToDependencies,
                false,
            )
            .await
            .unwrap();

        assert_len!(result.package_changes(), 0);
        assert_len!(result.remove_legacy_folders(), 0);
        assert_len!(result.remove_legacy_files(), 0);
        assert_len!(result.conflicts(), 0);
    })
}

#[test]
fn upgrading_unused_packages() {
    block_on(async {
        let project = VirtualProjectBuilder::new()
            .add_locked(
                "com.vrchat.avatars",
                Version::new(1, 0, 0),
                &[("com.vrchat.base", "1.0.0")],
            )
            .add_locked("com.vrchat.base", Version::new(1, 0, 0), &[])
            .build()
            .await
            .unwrap();

        let collection = PackageCollectionBuilder::new()
            .add(
                PackageManifest::new("com.vrchat.avatars", Version::new(1, 1, 0))
                    .add_vpm_dependency("com.vrchat.base", "1.1.0"),
            )
            .add(PackageManifest::new(
                "com.vrchat.base",
                Version::new(1, 1, 0),
            ))
            .build();

        let avatars_package = collection.get_package("com.vrchat.avatars", Version::new(1, 1, 0));
        let base_package = collection.get_package("com.vrchat.base", Version::new(1, 1, 0));

        let result = project
            .add_package_request(
                &collection,
                &[avatars_package],
                AddPackageOperation::UpgradeLocked,
                false,
            )
            .await
            .unwrap();

        assert_len!(result.package_changes(), 2);
        assert_len!(result.remove_legacy_folders(), 0);
        assert_len!(result.remove_legacy_files(), 0);
        assert_len!(result.conflicts(), 0);

        assert_installing_to_locked_only(&result, &avatars_package);
        assert_installing_to_locked_only(&result, &base_package);
    })
}

// endregion

// region remove unused

#[test]
fn transitive_unused_remove_with_upgrade() {
    block_on(async {
        let project = VirtualProjectBuilder::new()
            .add_dependency("com.anatawa12.package", Version::new(1, 0, 0))
            .add_locked(
                "com.anatawa12.package",
                Version::new(1, 0, 0),
                &[("com.anatawa12.library", "1.0.0")],
            )
            .add_locked("com.anatawa12.library", Version::new(1, 0, 0), &[])
            .build()
            .await
            .unwrap();

        let collection = PackageCollectionBuilder::new()
            .add(PackageManifest::new(
                "com.anatawa12.package",
                Version::new(1, 1, 0),
            ))
            .build();

        let package = collection.get_package("com.anatawa12.package", Version::new(1, 1, 0));

        let result = project
            .add_package_request(
                &collection,
                &[package],
                AddPackageOperation::UpgradeLocked,
                false,
            )
            .await
            .unwrap();

        assert_len!(result.package_changes(), 2);
        assert_len!(result.remove_legacy_folders(), 0);
        assert_len!(result.remove_legacy_files(), 0);
        assert_len!(result.conflicts(), 0);

        assert_installing_to_locked_only(&result, &package);
        assert_removed(&result, "com.anatawa12.library", RemoveReason::Unused);
    })
}

#[test]
fn do_not_remove_transitively_when_untouched() {
    block_on(async {
        let project = VirtualProjectBuilder::new()
            .add_dependency("com.anatawa12.package", Version::new(1, 0, 0))
            .add_locked(
                "com.anatawa12.package",
                Version::new(1, 0, 0),
                &[("com.anatawa12.library", "1.0.0")],
            )
            .add_locked("com.anatawa12.library", Version::new(1, 0, 0), &[])
            .add_locked(
                "com.anatawa12.untouched_library",
                Version::new(1, 0, 0),
                &[],
            )
            .build()
            .await
            .unwrap();

        let collection = PackageCollectionBuilder::new()
            .add(PackageManifest::new(
                "com.anatawa12.package",
                Version::new(1, 1, 0),
            ))
            .build();

        let package = collection.get_package("com.anatawa12.package", Version::new(1, 1, 0));

        let result = project
            .add_package_request(
                &collection,
                &[package],
                AddPackageOperation::UpgradeLocked,
                false,
            )
            .await
            .unwrap();

        assert_len!(result.package_changes(), 2);
        assert_len!(result.remove_legacy_folders(), 0);
        assert_len!(result.remove_legacy_files(), 0);
        assert_len!(result.conflicts(), 0);

        assert_installing_to_locked_only(&result, &package);
        assert_removed(&result, "com.anatawa12.library", RemoveReason::Unused);
    })
}

#[test]
fn remove_legacy_package_when_install() {
    block_on(async {
        let project = VirtualProjectBuilder::new()
            .add_dependency("com.anatawa12.legacy-package", Version::new(1, 0, 0))
            .add_locked("com.anatawa12.legacy-package", Version::new(1, 0, 0), &[])
            .build()
            .await
            .unwrap();

        let collection = PackageCollectionBuilder::new()
            .add(
                PackageManifest::new("com.anatawa12.package", Version::new(1, 1, 0))
                    .add_legacy_package("com.anatawa12.legacy-package"),
            )
            .build();

        let package = collection.get_package("com.anatawa12.package", Version::new(1, 1, 0));

        let result = project
            .add_package_request(
                &collection,
                &[package],
                AddPackageOperation::InstallToDependencies,
                false,
            )
            .await
            .unwrap();

        assert_len!(result.package_changes(), 2);
        assert_len!(result.remove_legacy_folders(), 0);
        assert_len!(result.remove_legacy_files(), 0);
        assert_len!(result.conflicts(), 0);

        assert_installing_to_both(&result, &package);
        assert_removed(
            &result,
            "com.anatawa12.legacy-package",
            RemoveReason::Legacy,
        );
    })
}

#[test]
fn remove_legacy_package_when_upgrade() {
    block_on(async {
        let project = VirtualProjectBuilder::new()
            .add_dependency("com.anatawa12.package", Version::new(1, 0, 0))
            .add_locked("com.anatawa12.legacy-package", Version::new(1, 0, 0), &[])
            .add_locked("com.anatawa12.package", Version::new(1, 0, 0), &[])
            .build()
            .await
            .unwrap();

        let collection = PackageCollectionBuilder::new()
            .add(
                PackageManifest::new("com.anatawa12.package", Version::new(1, 1, 0))
                    .add_legacy_package("com.anatawa12.legacy-package"),
            )
            .build();

        let package = collection.get_package("com.anatawa12.package", Version::new(1, 1, 0));

        let result = project
            .add_package_request(
                &collection,
                &[package],
                AddPackageOperation::UpgradeLocked,
                false,
            )
            .await
            .unwrap();

        assert_len!(result.package_changes(), 2);
        assert_len!(result.remove_legacy_folders(), 0);
        assert_len!(result.remove_legacy_files(), 0);
        assert_len!(result.conflicts(), 0);

        assert_installing_to_locked_only(&result, &package);
        assert_removed(
            &result,
            "com.anatawa12.legacy-package",
            RemoveReason::Legacy,
        );
    })
}

#[test]
fn remove_referenced_legacy_package_when_install() {
    block_on(async {
        let project = VirtualProjectBuilder::new()
            .add_dependency("com.anatawa12.user", Version::new(1, 0, 0))
            .add_dependency("com.anatawa12.legacy-package", Version::new(1, 0, 0))
            .add_locked(
                "com.anatawa12.user",
                Version::new(1, 0, 0),
                &[("com.anatawa12.legacy-package", "^1.0.0")],
            )
            .add_locked("com.anatawa12.legacy-package", Version::new(1, 0, 0), &[])
            .build()
            .await
            .unwrap();

        let collection = PackageCollectionBuilder::new()
            .add(
                PackageManifest::new("com.anatawa12.package", Version::new(1, 1, 0))
                    .add_legacy_package("com.anatawa12.legacy-package"),
            )
            .build();

        let package = collection.get_package("com.anatawa12.package", Version::new(1, 1, 0));

        let result = project
            .add_package_request(
                &collection,
                &[package],
                AddPackageOperation::InstallToDependencies,
                false,
            )
            .await
            .unwrap();

        assert_len!(result.package_changes(), 2);
        assert_len!(result.remove_legacy_folders(), 0);
        assert_len!(result.remove_legacy_files(), 0);
        assert_len!(result.conflicts(), 0);

        assert_installing_to_both(&result, &package);
        assert_removed(
            &result,
            "com.anatawa12.legacy-package",
            RemoveReason::Legacy,
        );
    })
}

// endregion

//region legacy assets

#[test]
fn legacy_assets_by_path() {
    block_on(async {
        let project = VirtualProjectBuilder::new()
            .add_dir("Assets/LegacyFolder")
            .add_dir("Packages/legacy.package") // VRCSDK Worlds uses legacy dir for removing package
            .add_file("Assets/LegacyAsset.cs", "// empty file")
            .build()
            .await
            .unwrap();

        let collection = PackageCollectionBuilder::new()
            .add(
                PackageManifest::new("com.anatawa12.package", Version::new(1, 0, 0))
                    .add_legacy_folder("Assets\\LegacyFolder", "")
                    .add_legacy_folder("Assets\\NotExists", "")
                    .add_legacy_folder("Packages\\legacy.package", "")
                    .add_legacy_file("Assets\\LegacyAsset.cs", ""),
            )
            .build();

        let package = collection.get_package("com.anatawa12.package", Version::new(1, 0, 0));

        let result = project
            .add_package_request(
                &collection,
                &[package],
                AddPackageOperation::InstallToDependencies,
                false,
            )
            .await
            .unwrap();

        assert_len!(result.package_changes(), 1);
        assert_len!(result.conflicts(), 0);

        assert_eq!(
            result
                .remove_legacy_folders()
                .iter()
                .collect::<HashSet<_>>(),
            [
                (
                    Path::new("Assets/LegacyFolder").into(),
                    "com.anatawa12.package",
                ),
                (
                    Path::new("Packages/legacy.package").into(),
                    "com.anatawa12.package",
                ),
            ]
            .iter()
            .collect::<HashSet<_>>()
        );

        assert_eq!(
            result.remove_legacy_files().iter().collect::<HashSet<_>>(),
            [(
                Path::new("Assets/LegacyAsset.cs").into(),
                "com.anatawa12.package",
            )]
            .iter()
            .collect::<HashSet<_>>()
        );
    })
}

#[test]
fn legacy_assets_by_guid() {
    block_on(async {
        let project = VirtualProjectBuilder::new()
            .add_dir("Assets/MovedLegacyFolder")
            .add_file(
                "Assets/MovedLegacyFolder.meta",
                "guid: 1c54b633da4d4d2abc01c6dedae67e09",
            )
            .add_file("Assets/MovedLegacyAsset.cs", "// empty file")
            .add_file(
                "Assets/MovedLegacyAsset.cs.meta",
                "guid: ca06b0788d62432083b3577cc2346126",
            )
            .build()
            .await
            .unwrap();

        let collection = PackageCollectionBuilder::new()
            .add(
                PackageManifest::new("com.anatawa12.package", Version::new(1, 0, 0))
                    .add_legacy_folder("Assets\\LegacyFolder", "1c54b633da4d4d2abc01c6dedae67e09")
                    .add_legacy_folder("Assets\\NotExists", "62a9615044174c818622c19d0181d036")
                    .add_legacy_file("Assets\\LegacyAsset.cs", "ca06b0788d62432083b3577cc2346126"),
            )
            .build();

        let package = collection.get_package("com.anatawa12.package", Version::new(1, 0, 0));

        let result = project
            .add_package_request(
                &collection,
                &[package],
                AddPackageOperation::InstallToDependencies,
                false,
            )
            .await
            .unwrap();

        assert_len!(result.package_changes(), 1);
        assert_len!(result.conflicts(), 0);

        assert_eq!(
            result
                .remove_legacy_folders()
                .iter()
                .collect::<HashSet<_>>(),
            [(
                Path::new("Assets/MovedLegacyFolder").into(),
                "com.anatawa12.package",
            )]
            .iter()
            .collect::<HashSet<_>>()
        );

        assert_eq!(
            result.remove_legacy_files().iter().collect::<HashSet<_>>(),
            [(
                Path::new("Assets/MovedLegacyAsset.cs").into(),
                "com.anatawa12.package",
            )]
            .iter()
            .collect::<HashSet<_>>()
        );
    })
}

#[test]
fn deny_remove_files_not_in_assets_or_packages() {
    block_on(async {
        let project = VirtualProjectBuilder::new()
            .add_dir("Assets1/LegacyFolder")
            .add_dir("Packages1/legacy.package") // VRCSDK Worlds uses legacy dir for removing package
            .add_file("Assets1/LegacyAsset.cs", "// empty file")
            .build()
            .await
            .unwrap();

        let collection = PackageCollectionBuilder::new()
            .add(
                PackageManifest::new("com.anatawa12.package", Version::new(1, 0, 0))
                    .add_legacy_folder("Assets1\\LegacyFolder", "")
                    .add_legacy_folder("Assets1\\NotExists", "")
                    .add_legacy_folder("Packages1\\legacy.package", "")
                    .add_legacy_file("Assets1\\LegacyAsset.cs", ""),
            )
            .build();

        let package = collection.get_package("com.anatawa12.package", Version::new(1, 0, 0));

        let result = project
            .add_package_request(
                &collection,
                &[package],
                AddPackageOperation::InstallToDependencies,
                false,
            )
            .await
            .unwrap();

        assert_len!(result.package_changes(), 1);
        assert_len!(result.conflicts(), 0);

        assert_eq!(result.remove_legacy_folders(), &[]);
        assert_eq!(result.remove_legacy_files(), &[]);
    })
}

#[test]
fn deny_remove_parent_folders() {
    block_on(async {
        let project = VirtualProjectBuilder::new().build().await.unwrap();

        let collection = PackageCollectionBuilder::new()
            .add(
                PackageManifest::new("com.anatawa12.package", Version::new(1, 0, 0))
                    .add_legacy_folder("..", "")
                    .add_legacy_folder("Assets/..", "")
                    .add_legacy_folder("", ""),
            )
            .build();

        let package = collection.get_package("com.anatawa12.package", Version::new(1, 0, 0));

        let result = project
            .add_package_request(
                &collection,
                &[package],
                AddPackageOperation::InstallToDependencies,
                false,
            )
            .await
            .unwrap();

        assert_len!(result.package_changes(), 1);
        assert_len!(result.conflicts(), 0);

        assert_eq!(result.remove_legacy_folders(), &[]);
        assert_eq!(result.remove_legacy_files(), &[]);
    })
}

#[test]
fn deny_absolute_legacy_assets() {
    block_on(async {
        let project = VirtualProjectBuilder::new().build().await.unwrap();

        let collection = PackageCollectionBuilder::new()
            .add(
                PackageManifest::new("com.anatawa12.package", Version::new(1, 0, 0))
                    .add_legacy_folder("/", ""),
            )
            .build();

        let package = collection.get_package("com.anatawa12.package", Version::new(1, 0, 0));

        let result = project
            .add_package_request(
                &collection,
                &[package],
                AddPackageOperation::InstallToDependencies,
                false,
            )
            .await
            .unwrap();

        assert_len!(result.package_changes(), 1);
        assert_len!(result.conflicts(), 0);

        assert_eq!(result.remove_legacy_folders(), &[]);
        assert_eq!(result.remove_legacy_files(), &[]);
    })
}

#[test]
fn do_remove_legacy_files_that_guid_mismatches() {
    block_on(async {
        let project = VirtualProjectBuilder::new()
            .add_dir("Assets/LegacyGuidMismatchFolder")
            .add_file(
                "Assets/LegacyGuidMismatchFolder.meta",
                "guid: 75ead46ee7514680afd1ed9008423371",
            )
            .add_dir("Assets/LegacyGuidMatchFolder")
            .add_file(
                "Assets/LegacyGuidMatchFolder.meta",
                "guid: cbac8a2877e64d75af9b3b61fe946b40",
            )
            .add_file("Assets/LegacyGuidMismatchAsset.cs", "// empty file")
            .add_file(
                "Assets/LegacyGuidMismatchAsset.cs.meta",
                "guid: 85cc942c4a8a487ebe7df9937d15bdf8",
            )
            .add_file("Assets/LegacyGuidMatchAsset.cs", "// empty file")
            .add_file(
                "Assets/LegacyGuidMatchAsset.cs.meta",
                "guid: 85cc942c4a8a487ebe7df9937d15bdf8",
            )
            .build()
            .await
            .unwrap();

        let collection = PackageCollectionBuilder::new()
            .add(
                PackageManifest::new("com.anatawa12.package", Version::new(1, 0, 0))
                    .add_legacy_folder(
                        "Assets\\LegacyGuidMismatchFolder",
                        "39bfddf4f3ac48c6845997a81fc5262c",
                    )
                    .add_legacy_folder(
                        "Assets\\LegacyGuidMatchFolder",
                        "cbac8a2877e64d75af9b3b61fe946b40",
                    )
                    .add_legacy_file(
                        "Assets\\LegacyGuidMismatchAsset.cs",
                        "417a8085479b433792a67b2dfefb1982",
                    )
                    .add_legacy_file(
                        "Assets\\LegacyGuidMatchAsset.cs",
                        "85cc942c4a8a487ebe7df9937d15bdf8",
                    ),
            )
            .build();

        let package = collection.get_package("com.anatawa12.package", Version::new(1, 0, 0));

        let result = project
            .add_package_request(
                &collection,
                &[package],
                AddPackageOperation::InstallToDependencies,
                false,
            )
            .await
            .unwrap();

        assert_len!(result.package_changes(), 1);
        assert_len!(result.conflicts(), 0);

        assert_eq!(
            result
                .remove_legacy_folders()
                .iter()
                .collect::<HashSet<_>>(),
            [
                (
                    Path::new("Assets/LegacyGuidMatchFolder").into(),
                    "com.anatawa12.package",
                ),
                (
                    Path::new("Assets/LegacyGuidMismatchFolder").into(),
                    "com.anatawa12.package",
                ),
            ]
            .iter()
            .collect::<HashSet<_>>()
        );

        assert_eq!(
            result.remove_legacy_files().iter().collect::<HashSet<_>>(),
            [
                (
                    Path::new("Assets/LegacyGuidMatchAsset.cs").into(),
                    "com.anatawa12.package",
                ),
                (
                    Path::new("Assets/LegacyGuidMismatchAsset.cs").into(),
                    "com.anatawa12.package",
                ),
            ]
            .iter()
            .collect::<HashSet<_>>()
        );
    })
}

#[test]
fn do_not_remove_udonsharp_folder_if_guid_mismatch() {
    block_on(async {
        let project = VirtualProjectBuilder::new()
            .add_dir("Assets/UdonSharp")
            .add_file(
                "Assets/UdonSharp.meta",
                "guid: e2095dec983b4d9481723c263fd5b6c0",
            )
            .build()
            .await
            .unwrap();

        let collection = PackageCollectionBuilder::new()
            .add(
                PackageManifest::new("com.vrchat.worlds", Version::new(1, 0, 0))
                    .add_legacy_folder("Assets\\UdonSharp", "b031f928e5c709b4887f6513084aaa51"),
            )
            .build();

        let package = collection.get_package("com.vrchat.worlds", Version::new(1, 0, 0));

        let result = project
            .add_package_request(
                &collection,
                &[package],
                AddPackageOperation::InstallToDependencies,
                false,
            )
            .await
            .unwrap();

        assert_len!(result.package_changes(), 1);
        assert_len!(result.conflicts(), 0);
        assert_len!(result.remove_legacy_folders(), 0);
        assert_len!(result.remove_legacy_files(), 0);
    })
}

//endregion

// region errors

#[test]
fn not_found_err() {
    block_on(async {
        let project = VirtualProjectBuilder::new().build().await.unwrap();

        let collection = PackageCollectionBuilder::new()
            .add(
                PackageManifest::new("com.vrchat.avatars", Version::new(1, 0, 0))
                    .add_vpm_dependency("com.vrchat.base", "1.0.0"),
            )
            .build();

        let avatars_package = collection.get_package("com.vrchat.avatars", Version::new(1, 0, 0));

        let err = project
            .add_package_request(
                &collection,
                &[avatars_package],
                AddPackageOperation::InstallToDependencies,
                false,
            )
            .await
            .expect_err("should fail");

        match &err {
            AddPackageErr::DependenciesNotFound { dependencies } => {
                assert_eq!(dependencies.len(), 1);
                assert_eq!(dependencies[0].0.as_ref(), "com.vrchat.base");
            }
            _ => panic!("unexpected error: {err:?}"),
        }
    })
}

#[test]
fn updating_non_locked_package_should_cause_error() {
    block_on(async {
        let project = VirtualProjectBuilder::new().build().await.unwrap();

        let collection = PackageCollectionBuilder::new()
            .add(PackageManifest::new(
                "com.vrchat.avatars",
                Version::new(1, 0, 0),
            ))
            .build();

        let avatars_package = collection.get_package("com.vrchat.avatars", Version::new(1, 0, 0));

        let err = project
            .add_package_request(
                &collection,
                &[avatars_package],
                AddPackageOperation::UpgradeLocked,
                false,
            )
            .await
            .expect_err("should fail");

        match &err {
            AddPackageErr::UpgradingNonLockedPackage { package_name } => {
                assert_eq!(package_name.as_ref(), "com.vrchat.avatars");
            }
            _ => panic!("unexpected error: {err:?}"),
        }
    })
}

#[test]
fn downgrade_basic() {
    block_on(async {
        let project = VirtualProjectBuilder::new()
            .add_locked("com.vrchat.base", Version::new(1, 1, 0), &[])
            .add_dependency("com.vrchat.base", Version::new(1, 0, 0))
            .build()
            .await
            .unwrap();

        let collection = PackageCollectionBuilder::new()
            .add(PackageManifest::new(
                "com.vrchat.base",
                Version::new(1, 0, 0),
            ))
            .build();

        let base_package = collection.get_package("com.vrchat.base", Version::new(1, 0, 0));

        let result = project
            .add_package_request(
                &collection,
                &[base_package],
                AddPackageOperation::Downgrade,
                false,
            )
            .await
            .unwrap();

        assert_len!(result.package_changes(), 1);
        assert_len!(result.remove_legacy_folders(), 0);
        assert_len!(result.remove_legacy_files(), 0);
        assert_len!(result.conflicts(), 0);

        assert_installing_to_locked_only(&result, &base_package);
    })
}

#[test]
fn downgrade_dependencies() {
    block_on(async {
        let project = VirtualProjectBuilder::new()
            .add_locked("com.vrchat.base", Version::new(1, 1, 0), &[])
            .add_dependency("com.vrchat.base", Version::new(1, 1, 0))
            .build()
            .await
            .unwrap();

        let collection = PackageCollectionBuilder::new()
            .add(PackageManifest::new(
                "com.vrchat.base",
                Version::new(1, 0, 0),
            ))
            .build();

        let base_package = collection.get_package("com.vrchat.base", Version::new(1, 0, 0));

        let result = project
            .add_package_request(
                &collection,
                &[base_package],
                AddPackageOperation::Downgrade,
                false,
            )
            .await
            .unwrap();

        assert_len!(result.package_changes(), 1);
        assert_len!(result.remove_legacy_folders(), 0);
        assert_len!(result.remove_legacy_files(), 0);
        assert_len!(result.conflicts(), 0);

        assert_installing_to_both(&result, &base_package);
    })
}

fn downgrade_with_dependencies(operation: AddPackageOperation) {
    block_on(async {
        let project = VirtualProjectBuilder::new()
            .add_dependency("com.vrchat.avatars", Version::new(1, 1, 0))
            .add_locked(
                "com.vrchat.avatars",
                Version::new(1, 1, 0),
                &[("com.vrchat.base", "1.1.0")],
            )
            .add_locked("com.vrchat.base", Version::new(1, 1, 0), &[])
            .build()
            .await
            .unwrap();

        let collection = PackageCollectionBuilder::new()
            .add(
                PackageManifest::new("com.vrchat.avatars", Version::new(1, 0, 0))
                    .add_vpm_dependency("com.vrchat.base", "1.0.0"),
            )
            .add(
                PackageManifest::new("com.vrchat.avatars", Version::new(1, 1, 0))
                    .add_vpm_dependency("com.vrchat.base", "1.1.0"),
            )
            .add(PackageManifest::new(
                "com.vrchat.base",
                Version::new(1, 0, 0),
            ))
            .add(PackageManifest::new(
                "com.vrchat.base",
                Version::new(1, 1, 0),
            ))
            .build();

        let avatars_1_0_0 = collection.get_package("com.vrchat.avatars", Version::new(1, 0, 0));
        let base_1_0_0 = collection.get_package("com.vrchat.base", Version::new(1, 0, 0));

        let result = project
            .add_package_request(&collection, &[avatars_1_0_0], operation, false)
            .await
            .unwrap();

        // Downgrading a package is the only way to downgrade its dependencies
        assert_len!(result.package_changes(), 2);
        assert_len!(result.remove_legacy_folders(), 0);
        assert_len!(result.remove_legacy_files(), 0);
        assert_len!(result.conflicts(), 0);

        assert_installing_to_both(&result, &avatars_1_0_0);
        assert_installing_to_locked_only(&result, &base_1_0_0);
    })
}

#[test]
fn downgrade_downgrades_dependencies_of_the_package() {
    // Those share the directory of the project so we must not run them in parallel.
    downgrade_with_dependencies(AddPackageOperation::Downgrade);
    downgrade_with_dependencies(AddPackageOperation::AutoDetected);
}

// endregion

// region conflicts

fn do_not_downgrade_installed_package_on_install(operation: AddPackageOperation) {
    block_on(async {
        let project = VirtualProjectBuilder::new()
            .add_dependency("com.vrchat.avatars", Version::new(1, 1, 0))
            .add_locked(
                "com.vrchat.avatars",
                Version::new(1, 1, 0),
                &[("com.vrchat.base", "1.1.0")],
            )
            .add_locked("com.vrchat.base", Version::new(1, 1, 0), &[])
            .build()
            .await
            .unwrap();

        let collection = PackageCollectionBuilder::new()
            .add(
                PackageManifest::new("com.vrchat.avatars", Version::new(1, 0, 0))
                    .add_vpm_dependency("com.vrchat.base", "1.0.0"),
            )
            .add(
                PackageManifest::new("com.vrchat.avatars", Version::new(1, 1, 0))
                    .add_vpm_dependency("com.vrchat.base", "1.1.0"),
            )
            .add(PackageManifest::new(
                "com.vrchat.base",
                Version::new(1, 0, 0),
            ))
            .add(PackageManifest::new(
                "com.vrchat.base",
                Version::new(1, 1, 0),
            ))
            .add(
                PackageManifest::new("com.anatawa12.tool", Version::new(1, 0, 0))
                    .add_vpm_dependency("com.vrchat.avatars", "1.0.x"),
            )
            .build();

        let tool = collection.get_package("com.anatawa12.tool", Version::new(1, 0, 0));

        let resolve = project
            .add_package_request(&collection, &[tool], operation, false)
            .await
            .unwrap();

        // avatars (and base) must not be downgraded to satisfy the requirement of the tool.
        assert_len!(resolve.package_changes(), 1);
        assert_len!(resolve.remove_legacy_folders(), 0);
        assert_len!(resolve.remove_legacy_files(), 0);
        assert_len!(resolve.conflicts(), 1);

        assert_installing_to_both(&resolve, &tool);

        let avatars_conflict = resolve.conflicts().get("com.vrchat.avatars").unwrap();
        assert_eq!(
            avatars_conflict.conflicting_packages(),
            &["com.anatawa12.tool".into()]
        )
    })
}

#[test]
fn install_does_not_downgrade_installed_package() {
    // Those share the directory of the project so we must not run them in parallel.
    do_not_downgrade_installed_package_on_install(AddPackageOperation::InstallToDependencies);
    do_not_downgrade_installed_package_on_install(AddPackageOperation::AutoDetected);
}

fn do_not_downgrade_installed_package_on_upgrade(operation: AddPackageOperation) {
    block_on(async {
        let project = VirtualProjectBuilder::new()
            .add_dependency("com.anatawa12.tool", Version::new(1, 0, 0))
            .add_dependency("com.vrchat.base", Version::new(1, 1, 0))
            .add_locked(
                "com.anatawa12.tool",
                Version::new(1, 0, 0),
                &[("com.vrchat.base", "^1.0.0")],
            )
            .add_locked("com.vrchat.base", Version::new(1, 1, 0), &[])
            .build()
            .await
            .unwrap();

        let collection = PackageCollectionBuilder::new()
            .add(PackageManifest::new(
                "com.vrchat.base",
                Version::new(1, 0, 0),
            ))
            .add(PackageManifest::new(
                "com.vrchat.base",
                Version::new(1, 1, 0),
            ))
            .add(
                PackageManifest::new("com.anatawa12.tool", Version::new(1, 0, 0))
                    .add_vpm_dependency("com.vrchat.base", "^1.0.0"),
            )
            .add(
                PackageManifest::new("com.anatawa12.tool", Version::new(1, 1, 0))
                    .add_vpm_dependency("com.vrchat.base", "1.0.x"),
            )
            .build();

        let tool_1_1_0 = collection.get_package("com.anatawa12.tool", Version::new(1, 1, 0));

        let resolve = project
            .add_package_request(&collection, &[tool_1_1_0], operation, false)
            .await
            .unwrap();

        // base must not be downgraded to satisfy the requirement of the upgraded tool.
        assert_len!(resolve.package_changes(), 1);
        assert_len!(resolve.remove_legacy_folders(), 0);
        assert_len!(resolve.remove_legacy_files(), 0);
        assert_len!(resolve.conflicts(), 1);

        assert_installing_to_locked_only(&resolve, &tool_1_1_0);

        let base_conflict = resolve.conflicts().get("com.vrchat.base").unwrap();
        assert_eq!(
            base_conflict.conflicting_packages(),
            &["com.anatawa12.tool".into()]
        )
    })
}

#[test]
fn upgrade_does_not_downgrade_installed_package() {
    // Those share the directory of the project so we must not run them in parallel.
    do_not_downgrade_installed_package_on_upgrade(AddPackageOperation::UpgradeLocked);
    do_not_downgrade_installed_package_on_upgrade(AddPackageOperation::AutoDetected);
}

#[test]
fn prerelease_dependency_of_prerelease_package_is_not_conflict() {
    block_on(async {
        let project = VirtualProjectBuilder::new().build().await.unwrap();

        let library_version = "1.2.0-beta.1".parse::<Version>().unwrap();
        let tool_version = "1.0.0-beta.1".parse::<Version>().unwrap();

        let collection = PackageCollectionBuilder::new()
            .add(PackageManifest::new(
                "com.anatawa12.library",
                library_version.clone(),
            ))
            .add(
                PackageManifest::new("com.anatawa12.tool", tool_version.clone())
                    .add_vpm_dependency("com.anatawa12.library", "^1.0.0"),
            )
            .build();

        let library = collection.get_package("com.anatawa12.library", library_version);
        let tool = collection.get_package("com.anatawa12.tool", tool_version);

        let resolve = project
            .add_package_request(
                &collection,
                &[tool],
                AddPackageOperation::InstallToDependencies,
                false,
            )
            .await
            .unwrap();

        // There is no stable version of the library, so we select the prerelease version
        // since the tool is prerelease. We selected it for the tool, so it's not a conflict.
        assert_installing_to_both(&resolve, &tool);
        assert_installing_to_locked_only(&resolve, &library);

        assert_len!(resolve.package_changes(), 2);
        assert_len!(resolve.remove_legacy_folders(), 0);
        assert_len!(resolve.remove_legacy_files(), 0);
        assert_len!(resolve.conflicts(), 0);
    })
}

#[test]
fn upgrade_dependency_even_if_another_requirement_needs_downgrade() {
    block_on(async {
        let project = VirtualProjectBuilder::new()
            .add_dependency("com.vrchat.base", Version::new(1, 1, 0))
            .add_locked("com.vrchat.base", Version::new(1, 1, 0), &[])
            .build()
            .await
            .unwrap();

        let collection = PackageCollectionBuilder::new()
            .add(PackageManifest::new(
                "com.vrchat.base",
                Version::new(1, 0, 0),
            ))
            .add(PackageManifest::new(
                "com.vrchat.base",
                Version::new(1, 1, 0),
            ))
            .add(PackageManifest::new(
                "com.vrchat.base",
                Version::new(1, 2, 0),
            ))
            .add(
                PackageManifest::new("com.anatawa12.new", Version::new(1, 0, 0))
                    .add_vpm_dependency("com.vrchat.base", "^1.2.0"),
            )
            .add(
                PackageManifest::new("com.anatawa12.old", Version::new(1, 0, 0))
                    .add_vpm_dependency("com.vrchat.base", "1.0.x"),
            )
            .build();

        let new = collection.get_package("com.anatawa12.new", Version::new(1, 0, 0));
        let old = collection.get_package("com.anatawa12.old", Version::new(1, 0, 0));
        let base_1_2_0 = collection.get_package("com.vrchat.base", Version::new(1, 2, 0));

        // The result must not depend on the order of packages
        for packages in [[new, old], [old, new]] {
            let resolve = project
                .add_package_request(
                    &collection,
                    &packages,
                    AddPackageOperation::InstallToDependencies,
                    false,
                )
                .await
                .unwrap();

            // base is upgraded for 'new' but never downgraded for 'old'.
            assert_len!(resolve.package_changes(), 3);
            assert_len!(resolve.remove_legacy_folders(), 0);
            assert_len!(resolve.remove_legacy_files(), 0);
            assert_len!(resolve.conflicts(), 1);

            assert_installing_to_both(&resolve, &new);
            assert_installing_to_both(&resolve, &old);
            assert_installing_to_locked_only(&resolve, &base_1_2_0);

            let base_conflict = resolve.conflicts().get("com.vrchat.base").unwrap();
            assert_eq!(
                base_conflict.conflicting_packages(),
                &["com.anatawa12.old".into()]
            )
        }
    })
}

#[test]
fn conflict_requirements_of_installed_and_installing() {
    block_on(async {
        let project = VirtualProjectBuilder::new()
            .add_dependency("com.vrchat.avatars", Version::new(1, 0, 0))
            .add_locked(
                "com.vrchat.avatars",
                Version::new(1, 0, 0),
                &[("com.vrchat.base", "1.0.0")],
            )
            .add_locked("com.vrchat.base", Version::new(1, 0, 0), &[])
            .build()
            .await
            .unwrap();

        let collection = PackageCollectionBuilder::new()
            .add(
                PackageManifest::new("com.vrchat.avatars", Version::new(1, 0, 0))
                    .add_vpm_dependency("com.vrchat.base", "1.0.0"),
            )
            .add(PackageManifest::new(
                "com.vrchat.base",
                Version::new(1, 0, 0),
            ))
            .add(PackageManifest::new(
                "com.vrchat.base",
                Version::new(1, 1, 0),
            ))
            .add(
                PackageManifest::new("com.anatawa12.tool", Version::new(1, 0, 0))
                    .add_vpm_dependency("com.vrchat.base", "^1.1.0"),
            )
            .build();

        let tool = collection.get_package("com.anatawa12.tool", Version::new(1, 0, 0));
        let base_1_1_0 = collection.get_package("com.vrchat.base", Version::new(1, 1, 0));

        let resolve = project
            .add_package_request(
                &collection,
                &[tool],
                AddPackageOperation::InstallToDependencies,
                false,
            )
            .await
            .unwrap();

        assert_len!(resolve.package_changes(), 2);
        assert_len!(resolve.remove_legacy_folders(), 0);
        assert_len!(resolve.remove_legacy_files(), 0);
        assert_len!(resolve.conflicts(), 1);

        assert_installing_to_both(&resolve, &tool);
        assert_installing_to_locked_only(&resolve, &base_1_1_0);

        let base_conflict = resolve.conflicts().get("com.vrchat.base").unwrap();
        assert_eq!(
            base_conflict.conflicting_packages(),
            &["com.vrchat.avatars".into()]
        )
    })
}

#[test]
fn conflict_already_conflicted_and_no_new_conflict() {
    block_on(async {
        let project = VirtualProjectBuilder::new()
            .add_dependency("com.vrchat.avatars", Version::new(1, 0, 0))
            .add_locked(
                "com.vrchat.avatars",
                Version::new(1, 0, 0),
                &[("com.vrchat.base", "1.0.0")],
            )
            .add_locked("com.vrchat.base", Version::new(1, 1, 0), &[])
            .build()
            .await
            .unwrap();

        let collection = PackageCollectionBuilder::new()
            .add(
                PackageManifest::new("com.vrchat.avatars", Version::new(1, 0, 0))
                    .add_vpm_dependency("com.vrchat.base", "1.0.0"),
            )
            .add(PackageManifest::new(
                "com.vrchat.base",
                Version::new(1, 0, 0),
            ))
            .add(PackageManifest::new(
                "com.vrchat.base",
                Version::new(1, 1, 0),
            ))
            .add(
                PackageManifest::new("com.anatawa12.tool", Version::new(1, 0, 0))
                    .add_vpm_dependency("com.vrchat.base", "^1.1.0"),
            )
            .build();

        let tool = collection.get_package("com.anatawa12.tool", Version::new(1, 0, 0));

        let resolve = project
            .add_package_request(
                &collection,
                &[tool],
                AddPackageOperation::InstallToDependencies,
                false,
            )
            .await
            .unwrap();

        assert_len!(resolve.package_changes(), 1);
        assert_len!(resolve.remove_legacy_folders(), 0);
        assert_len!(resolve.remove_legacy_files(), 0);
        assert_len!(resolve.conflicts(), 0);

        assert_installing_to_both(&resolve, &tool);
    })
}

#[test]
fn conflict_requirements_of_installed_and_installing_related_to_dependencies() {
    block_on(async {
        let project = VirtualProjectBuilder::new()
            .add_dependency_range("com.vrchat.avatars", "~3.5.x")
            .add_locked(
                "com.vrchat.avatars",
                Version::new(3, 4, 2),
                &[("com.vrchat.base", "3.4.2")],
            )
            .add_locked("com.vrchat.base", Version::new(3, 4, 2), &[])
            .build()
            .await
            .unwrap();

        let collection = PackageCollectionBuilder::new()
            .add(
                PackageManifest::new("com.vrchat.base", Version::new(3, 4, 2))
                    .add_vpm_dependency("com.vrchat.avatars", "3.4.2"),
            )
            .add(PackageManifest::new(
                "com.vrchat.base",
                Version::new(3, 4, 2),
            ))
            .add(
                PackageManifest::new("com.anatawa12.tool", Version::new(1, 0, 0))
                    .add_vpm_dependency("com.vrchat.avatars", "^3.3.0"),
            )
            .build();

        let tool = collection.get_package("com.anatawa12.tool", Version::new(1, 0, 0));

        let resolve = project
            .add_package_request(
                &collection,
                &[tool],
                AddPackageOperation::InstallToDependencies,
                false,
            )
            .await
            .unwrap();

        assert_len!(resolve.package_changes(), 1);
        assert_len!(resolve.remove_legacy_folders(), 0);
        assert_len!(resolve.remove_legacy_files(), 0);
        assert_len!(resolve.conflicts(), 0);

        assert_installing_to_both(&resolve, &tool);
    })
}

#[test]
fn prefer_version_satisfies_installed_packages() {
    block_on(async {
        let project = VirtualProjectBuilder::new()
            .add_dependency("com.vrchat.avatars", Version::new(1, 0, 0))
            .add_locked(
                "com.vrchat.avatars",
                Version::new(1, 0, 0),
                &[("com.vrchat.base", "^1.0.0")],
            )
            .add_locked("com.vrchat.base", Version::new(1, 0, 0), &[])
            .build()
            .await
            .unwrap();

        // The collection for tests returns the first match so newer versions come first.
        let collection = PackageCollectionBuilder::new()
            .add(PackageManifest::new(
                "com.vrchat.base",
                Version::new(2, 0, 0),
            ))
            .add(PackageManifest::new(
                "com.vrchat.base",
                Version::new(1, 1, 0),
            ))
            .add(PackageManifest::new(
                "com.vrchat.base",
                Version::new(1, 0, 0),
            ))
            .add(
                PackageManifest::new("com.anatawa12.tool", Version::new(1, 0, 0))
                    .add_vpm_dependency("com.vrchat.base", ">=1.1.0"),
            )
            .build();

        let tool = collection.get_package("com.anatawa12.tool", Version::new(1, 0, 0));
        let base_1_1_0 = collection.get_package("com.vrchat.base", Version::new(1, 1, 0));

        let resolve = project
            .add_package_request(
                &collection,
                &[tool],
                AddPackageOperation::InstallToDependencies,
                false,
            )
            .await
            .unwrap();

        // 2.0.0 is the newest version for the tool, but that conflicts with installed avatars.
        // 1.1.0 satisfies both so it should be used.
        assert_len!(resolve.package_changes(), 2);
        assert_len!(resolve.remove_legacy_folders(), 0);
        assert_len!(resolve.remove_legacy_files(), 0);
        assert_len!(resolve.conflicts(), 0);

        assert_installing_to_both(&resolve, &tool);
        assert_installing_to_locked_only(&resolve, &base_1_1_0);
    })
}

#[test]
fn prefer_version_satisfies_all_installing_packages() {
    block_on(async {
        let project = VirtualProjectBuilder::new()
            .add_dependency("com.vrchat.base", Version::new(1, 0, 0))
            .add_locked("com.vrchat.base", Version::new(1, 0, 0), &[])
            .build()
            .await
            .unwrap();

        // The collection for tests returns the first match so newer versions come first.
        let collection = PackageCollectionBuilder::new()
            .add(PackageManifest::new(
                "com.vrchat.base",
                Version::new(2, 0, 0),
            ))
            .add(PackageManifest::new(
                "com.vrchat.base",
                Version::new(1, 1, 0),
            ))
            .add(PackageManifest::new(
                "com.vrchat.base",
                Version::new(1, 0, 0),
            ))
            .add(
                PackageManifest::new("com.anatawa12.new", Version::new(1, 0, 0))
                    .add_vpm_dependency("com.vrchat.base", ">=1.1.0"),
            )
            .add(
                PackageManifest::new("com.anatawa12.old", Version::new(1, 0, 0))
                    .add_vpm_dependency("com.vrchat.base", "^1.0.0"),
            )
            .build();

        let new = collection.get_package("com.anatawa12.new", Version::new(1, 0, 0));
        let old = collection.get_package("com.anatawa12.old", Version::new(1, 0, 0));
        let base_1_1_0 = collection.get_package("com.vrchat.base", Version::new(1, 1, 0));

        // The result must not depend on the order of packages
        for packages in [[new, old], [old, new]] {
            let resolve = project
                .add_package_request(
                    &collection,
                    &packages,
                    AddPackageOperation::InstallToDependencies,
                    false,
                )
                .await
                .unwrap();

            // 1.1.0 is the only version satisfies both 'new' and 'old'
            assert_len!(resolve.package_changes(), 3);
            assert_len!(resolve.remove_legacy_folders(), 0);
            assert_len!(resolve.remove_legacy_files(), 0);
            assert_len!(resolve.conflicts(), 0);

            assert_installing_to_both(&resolve, &new);
            assert_installing_to_both(&resolve, &old);
            assert_installing_to_locked_only(&resolve, &base_1_1_0);
        }
    })
}

#[test]
fn prefer_version_conflict_over_unity_conflict() {
    block_on(async {
        // The project is for unity 2019 by default.
        let project = VirtualProjectBuilder::new().build().await.unwrap();

        // The library 1.1.0 is the only version satisfies both 'new' and 'old',
        // but it requires newer unity.
        // The collection for tests returns the first match so newer versions come first.
        let library_1_1_0: PackageManifest = serde_json::from_str(
            r#"{"name":"com.anatawa12.library","version":"1.1.0","unity":"2022.3"}"#,
        )
        .unwrap();
        let collection = PackageCollectionBuilder::new()
            .add(PackageManifest::new(
                "com.anatawa12.library",
                Version::new(1, 2, 0),
            ))
            .add(library_1_1_0)
            .add(PackageManifest::new(
                "com.anatawa12.library",
                Version::new(1, 0, 0),
            ))
            .add(
                PackageManifest::new("com.anatawa12.new", Version::new(1, 0, 0))
                    .add_vpm_dependency("com.anatawa12.library", ">=1.1.0"),
            )
            .add(
                PackageManifest::new("com.anatawa12.old", Version::new(1, 0, 0))
                    .add_vpm_dependency("com.anatawa12.library", "<1.2.0"),
            )
            .build();

        let new = collection.get_package("com.anatawa12.new", Version::new(1, 0, 0));
        let old = collection.get_package("com.anatawa12.old", Version::new(1, 0, 0));

        let library_1_2_0 = collection.get_package("com.anatawa12.library", Version::new(1, 2, 0));
        let library_1_0_0 = collection.get_package("com.anatawa12.library", Version::new(1, 0, 0));

        // A version compatible with the unity is used even if it conflicts with one of them.
        // The version selected for the package processed later wins.
        for (packages, library, conflicting) in [
            ([new, old], library_1_0_0, new),
            ([old, new], library_1_2_0, old),
        ] {
            let resolve = project
                .add_package_request(
                    &collection,
                    &packages,
                    AddPackageOperation::InstallToDependencies,
                    false,
                )
                .await
                .unwrap();

            assert_installing_to_both(&resolve, &new);
            assert_installing_to_both(&resolve, &old);
            assert_installing_to_locked_only(&resolve, &library);

            assert_len!(resolve.package_changes(), 3);
            assert_len!(resolve.remove_legacy_folders(), 0);
            assert_len!(resolve.remove_legacy_files(), 0);

            assert_len!(resolve.conflicts(), 1);
            let library_conflict = resolve.conflicts().get("com.anatawa12.library").unwrap();
            assert!(!library_conflict.conflicts_with_unity());
            assert_eq!(
                library_conflict.conflicting_packages(),
                &[conflicting.name().into()]
            );
        }
    })
}

#[test]
fn keep_unity_compatible_version_over_requirement() {
    block_on(async {
        let base_version = "3.11.0-beta.1".parse::<Version>().unwrap();
        let project = VirtualProjectBuilder::new()
            .with_unity("6000.0.23f1", "1c4764c07fb4")
            .add_dependency("com.vrchat.base", base_version.clone())
            .add_locked("com.vrchat.base", base_version.clone(), &[])
            .add_dependency("com.example.gesture", Version::new(3, 9, 0))
            .add_locked(
                "com.example.gesture",
                Version::new(3, 9, 0),
                &[("com.vrchat.base", ">=3.5.2")],
            )
            .build()
            .await
            .unwrap();

        // The base for unity 6000 is only 3.11.0-beta.1, and the older gesture doesn't support it.
        // The collection for tests returns the first match so newer versions come first.
        let base_for_6000: PackageManifest = serde_json::from_str(
            r#"{"name":"com.vrchat.base","version":"3.11.0-beta.1","unity":"6000.0"}"#,
        )
        .unwrap();
        let base_for_2022: PackageManifest = serde_json::from_str(
            r#"{"name":"com.vrchat.base","version":"3.10.0","unity":"2022.3"}"#,
        )
        .unwrap();
        let collection = PackageCollectionBuilder::new()
            .add(base_for_6000)
            .add(base_for_2022)
            .add(
                PackageManifest::new("com.example.gesture", Version::new(3, 9, 0))
                    .add_vpm_dependency("com.vrchat.base", ">=3.5.2"),
            )
            .add(
                PackageManifest::new("com.example.gesture", Version::new(3, 8, 0))
                    .add_vpm_dependency("com.vrchat.base", ">=3.5.2 <3.11.X"),
            )
            .build();

        let gesture = collection.get_package("com.example.gesture", Version::new(3, 8, 0));

        let resolve = project
            .add_package_request(
                &collection,
                &[gesture],
                AddPackageOperation::Downgrade,
                false,
            )
            .await
            .unwrap();

        // Downgrading the gesture usually downgrades its dependencies, but the base 3.10.0
        // doesn't work with unity 6000 so we keep the installed base even if it conflicts.
        assert_installing_to_both(&resolve, &gesture);

        assert_len!(resolve.package_changes(), 1);
        assert_len!(resolve.remove_legacy_folders(), 0);
        assert_len!(resolve.remove_legacy_files(), 0);

        assert_len!(resolve.conflicts(), 1);
        let base_conflict = resolve.conflicts().get("com.vrchat.base").unwrap();
        assert!(!base_conflict.conflicts_with_unity());
        assert_eq!(
            base_conflict.conflicting_packages(),
            &["com.example.gesture".into()]
        );
    })
}

#[test]
fn select_unity_compatible_version_over_requirement() {
    block_on(async {
        let project = VirtualProjectBuilder::new()
            .with_unity("6000.0.23f1", "1c4764c07fb4")
            .build()
            .await
            .unwrap();

        // The base for unity 6000 is only 3.11.0-beta.1, and the gesture doesn't support it.
        // The collection for tests returns the first match so newer versions come first.
        let base_for_6000: PackageManifest = serde_json::from_str(
            r#"{"name":"com.vrchat.base","version":"3.11.0-beta.1","unity":"6000.0"}"#,
        )
        .unwrap();
        let base_for_2022: PackageManifest = serde_json::from_str(
            r#"{"name":"com.vrchat.base","version":"3.10.0","unity":"2022.3"}"#,
        )
        .unwrap();
        let collection = PackageCollectionBuilder::new()
            .add(base_for_6000)
            .add(base_for_2022)
            .add(
                PackageManifest::new("com.example.gesture", Version::new(3, 8, 0))
                    .add_vpm_dependency("com.vrchat.base", ">=3.5.2 <3.11.X"),
            )
            .build();

        let gesture = collection.get_package("com.example.gesture", Version::new(3, 8, 0));
        let base = collection.get_package(
            "com.vrchat.base",
            "3.11.0-beta.1".parse::<Version>().unwrap(),
        );

        let resolve = project
            .add_package_request(
                &collection,
                &[gesture],
                AddPackageOperation::InstallToDependencies,
                false,
            )
            .await
            .unwrap();

        // The base 3.10.0 satisfies the gesture, but it doesn't work with unity 6000,
        // so we install the base for unity 6000 even if it conflicts with the gesture.
        assert_installing_to_both(&resolve, &gesture);
        assert_installing_to_locked_only(&resolve, &base);

        assert_len!(resolve.package_changes(), 2);
        assert_len!(resolve.remove_legacy_folders(), 0);
        assert_len!(resolve.remove_legacy_files(), 0);

        assert_len!(resolve.conflicts(), 1);
        let base_conflict = resolve.conflicts().get("com.vrchat.base").unwrap();
        assert!(!base_conflict.conflicts_with_unity());
        assert_eq!(
            base_conflict.conflicting_packages(),
            &["com.example.gesture".into()]
        );
    })
}

#[test]
fn select_unity_compatible_prerelease_version() {
    block_on(async {
        let project = VirtualProjectBuilder::new()
            .with_unity("6000.0.23f1", "1c4764c07fb4")
            .build()
            .await
            .unwrap();

        // The base for unity 6000 is only 3.11.0-beta.1, and the tool is a stable package.
        // The collection for tests returns the first match so newer versions come first.
        let base_for_6000: PackageManifest = serde_json::from_str(
            r#"{"name":"com.vrchat.base","version":"3.11.0-beta.1","unity":"6000.0"}"#,
        )
        .unwrap();
        let base_for_2022: PackageManifest = serde_json::from_str(
            r#"{"name":"com.vrchat.base","version":"3.10.0","unity":"2022.3"}"#,
        )
        .unwrap();
        let collection = PackageCollectionBuilder::new()
            .add(base_for_6000)
            .add(base_for_2022)
            .add(
                PackageManifest::new("com.example.tool", Version::new(1, 0, 0))
                    .add_vpm_dependency("com.vrchat.base", ">=3.7.0"),
            )
            .build();

        let tool = collection.get_package("com.example.tool", Version::new(1, 0, 0));
        let base = collection.get_package(
            "com.vrchat.base",
            "3.11.0-beta.1".parse::<Version>().unwrap(),
        );

        let resolve = project
            .add_package_request(
                &collection,
                &[tool],
                AddPackageOperation::InstallToDependencies,
                false,
            )
            .await
            .unwrap();

        // The tool doesn't accept prerelease versions, but the base 3.10.0 doesn't work
        // with unity 6000, so we install the prerelease base for unity 6000.
        assert_installing_to_both(&resolve, &tool);
        assert_installing_to_locked_only(&resolve, &base);

        assert_len!(resolve.package_changes(), 2);
        assert_len!(resolve.remove_legacy_folders(), 0);
        assert_len!(resolve.remove_legacy_files(), 0);

        assert_len!(resolve.conflicts(), 0);
    })
}

#[test]
fn prefer_version_conflict_over_unaccepted_prerelease_version() {
    block_on(async {
        // 'old' doesn't support library 2.x.
        let project = VirtualProjectBuilder::new()
            .add_dependency("com.anatawa12.old", Version::new(1, 0, 0))
            .add_locked(
                "com.anatawa12.old",
                Version::new(1, 0, 0),
                &[("com.anatawa12.library", "^1.0.0")],
            )
            .add_locked("com.anatawa12.library", Version::new(1, 1, 0), &[])
            .build()
            .await
            .unwrap();

        // Only 1.2.1-beta.1 satisfies both 'old' and 'new', e.g. 1.2.0 is yanked.
        // The collection for tests returns the first match so newer versions come first.
        let collection = PackageCollectionBuilder::new()
            .add(PackageManifest::new(
                "com.anatawa12.library",
                Version::new(2, 0, 0),
            ))
            .add(PackageManifest::new(
                "com.anatawa12.library",
                "1.2.1-beta.1".parse().unwrap(),
            ))
            .add(PackageManifest::new(
                "com.anatawa12.library",
                Version::new(1, 1, 0),
            ))
            .add(
                PackageManifest::new("com.anatawa12.old", Version::new(1, 0, 0))
                    .add_vpm_dependency("com.anatawa12.library", "^1.0.0"),
            )
            .add(
                PackageManifest::new("com.anatawa12.new", Version::new(1, 0, 0))
                    .add_vpm_dependency("com.anatawa12.library", ">=1.2.0"),
            )
            .build();

        let new = collection.get_package("com.anatawa12.new", Version::new(1, 0, 0));
        let library = collection.get_package("com.anatawa12.library", Version::new(2, 0, 0));

        let resolve = project
            .add_package_request(
                &collection,
                &[new],
                AddPackageOperation::InstallToDependencies,
                false,
            )
            .await
            .unwrap();

        // We don't install the prerelease version the packages don't accept
        // only to resolve the conflict.
        assert_installing_to_both(&resolve, &new);
        assert_installing_to_locked_only(&resolve, &library);

        assert_len!(resolve.package_changes(), 2);
        assert_len!(resolve.remove_legacy_folders(), 0);
        assert_len!(resolve.remove_legacy_files(), 0);

        assert_len!(resolve.conflicts(), 1);
        let library_conflict = resolve.conflicts().get("com.anatawa12.library").unwrap();
        assert!(!library_conflict.conflicts_with_unity());
        assert_eq!(
            library_conflict.conflicting_packages(),
            &["com.anatawa12.old".into()]
        );
    })
}

fn ignore_requirements_already_not_satisfied(upgrade_capped: bool) {
    block_on(async {
        // 'capped' doesn't support base 2.x, but the user is already ignoring that.
        let project = VirtualProjectBuilder::new()
            .add_dependency("com.anatawa12.capped", Version::new(1, 0, 0))
            .add_dependency("com.vrchat.avatars", Version::new(2, 0, 0))
            .add_locked(
                "com.anatawa12.capped",
                Version::new(1, 0, 0),
                &[("com.vrchat.base", "^1.0.0")],
            )
            .add_locked(
                "com.vrchat.avatars",
                Version::new(2, 0, 0),
                &[("com.vrchat.base", "^2.0.0")],
            )
            .add_locked("com.vrchat.base", Version::new(2, 0, 0), &[])
            .build()
            .await
            .unwrap();

        // The collection for tests returns the first match so newer versions come first.
        let collection = PackageCollectionBuilder::new()
            .add(PackageManifest::new(
                "com.vrchat.base",
                Version::new(3, 0, 0),
            ))
            .add(PackageManifest::new(
                "com.vrchat.base",
                Version::new(2, 1, 0),
            ))
            .add(PackageManifest::new(
                "com.vrchat.base",
                Version::new(2, 0, 0),
            ))
            .add(PackageManifest::new(
                "com.vrchat.base",
                Version::new(1, 0, 0),
            ))
            .add(
                PackageManifest::new("com.anatawa12.capped", Version::new(1, 1, 0))
                    .add_vpm_dependency("com.vrchat.base", "^1.0.0"),
            )
            .add(
                PackageManifest::new("com.anatawa12.tool", Version::new(1, 0, 0))
                    .add_vpm_dependency("com.vrchat.base", ">=2.1.0"),
            )
            .build();

        let tool = collection.get_package("com.anatawa12.tool", Version::new(1, 0, 0));
        let capped_1_1_0 = collection.get_package("com.anatawa12.capped", Version::new(1, 1, 0));
        let base_2_1_0 = collection.get_package("com.vrchat.base", Version::new(2, 1, 0));

        let requests = if upgrade_capped {
            // The requirement is still ignored even if we upgrade the package at the same time.
            vec![vec![capped_1_1_0, tool], vec![tool, capped_1_1_0]]
        } else {
            vec![vec![tool]]
        };

        for packages in requests {
            let resolve = project
                .add_package_request(
                    &collection,
                    &packages,
                    AddPackageOperation::InstallToDependencies,
                    false,
                )
                .await
                .unwrap();

            // No version satisfies everyone. The requirement of 'capped' is ignored and
            // 2.1.0 satisfies all others, where the newest 3.0.0 doesn't satisfy avatars.
            assert_installing_to_both(&resolve, &tool);
            assert_installing_to_locked_only(&resolve, &base_2_1_0);
            if upgrade_capped {
                assert_installing_to_both(&resolve, &capped_1_1_0);
            }

            assert_len!(resolve.package_changes(), packages.len() + 1);
            assert_len!(resolve.remove_legacy_folders(), 0);
            assert_len!(resolve.remove_legacy_files(), 0);

            // The ignored requirement is the only conflict
            assert_len!(resolve.conflicts(), 1);
            let base_conflict = resolve.conflicts().get("com.vrchat.base").unwrap();
            assert_eq!(
                base_conflict.conflicting_packages(),
                &["com.anatawa12.capped".into()]
            );
        }
    })
}

#[test]
fn ignore_requirements_already_not_satisfied_in_project() {
    // Those share the directory of the project so we must not run them in parallel.
    ignore_requirements_already_not_satisfied(false);
    ignore_requirements_already_not_satisfied(true);
}

#[test]
fn satisfy_requirements_already_not_satisfied_if_possible() {
    block_on(async {
        // base is older than avatars requires
        let project = VirtualProjectBuilder::new()
            .add_dependency("com.vrchat.avatars", Version::new(2, 0, 0))
            .add_locked(
                "com.vrchat.avatars",
                Version::new(2, 0, 0),
                &[("com.vrchat.base", "^2.0.0")],
            )
            .add_locked("com.vrchat.base", Version::new(1, 0, 0), &[])
            .build()
            .await
            .unwrap();

        // The collection for tests returns the first match so newer versions come first.
        let collection = PackageCollectionBuilder::new()
            .add(PackageManifest::new(
                "com.vrchat.base",
                Version::new(3, 0, 0),
            ))
            .add(PackageManifest::new(
                "com.vrchat.base",
                Version::new(2, 0, 0),
            ))
            .add(PackageManifest::new(
                "com.vrchat.base",
                Version::new(1, 1, 0),
            ))
            .add(PackageManifest::new(
                "com.vrchat.base",
                Version::new(1, 0, 0),
            ))
            .add(
                PackageManifest::new("com.anatawa12.tool", Version::new(1, 0, 0))
                    .add_vpm_dependency("com.vrchat.base", ">=1.1.0"),
            )
            .build();

        let tool = collection.get_package("com.anatawa12.tool", Version::new(1, 0, 0));
        let base_2_0_0 = collection.get_package("com.vrchat.base", Version::new(2, 0, 0));

        let resolve = project
            .add_package_request(
                &collection,
                &[tool],
                AddPackageOperation::InstallToDependencies,
                false,
            )
            .await
            .unwrap();

        // The requirement of avatars is not satisfied now, but 2.0.0 satisfies both
        // so that is not ignored: the newest 3.0.0 must not be used.
        assert_installing_to_both(&resolve, &tool);
        assert_installing_to_locked_only(&resolve, &base_2_0_0);

        assert_len!(resolve.package_changes(), 2);
        assert_len!(resolve.remove_legacy_folders(), 0);
        assert_len!(resolve.remove_legacy_files(), 0);
        assert_len!(resolve.conflicts(), 0);
    })
}

#[test]
fn dependency_of_replaced_package_is_not_installed() {
    block_on(async {
        let project = VirtualProjectBuilder::new()
            .add_dependency("com.vrchat.base", Version::new(2, 0, 0))
            .add_locked("com.vrchat.base", Version::new(2, 0, 0), &[])
            .build()
            .await
            .unwrap();

        // The collection for tests returns the first match so newer versions come first.
        let collection = PackageCollectionBuilder::new()
            .add(PackageManifest::new(
                "com.vrchat.base",
                Version::new(2, 0, 0),
            ))
            .add(PackageManifest::new(
                "com.vrchat.base",
                Version::new(1, 0, 0),
            ))
            .add(
                PackageManifest::new("com.anatawa12.library", Version::new(2, 0, 0))
                    .add_vpm_dependency("com.anatawa12.extra", "^1.0.0"),
            )
            .add(PackageManifest::new(
                "com.anatawa12.library",
                Version::new(1, 1, 0),
            ))
            .add(
                PackageManifest::new("com.anatawa12.extra", Version::new(1, 0, 0))
                    .add_vpm_dependency("com.vrchat.base", "^1.0.0"),
            )
            .add(
                PackageManifest::new("com.anatawa12.helper", Version::new(1, 0, 0))
                    .add_vpm_dependency("com.anatawa12.library", "^1.0.0"),
            )
            .add(
                PackageManifest::new("com.anatawa12.app", Version::new(1, 0, 0))
                    .add_vpm_dependency("com.anatawa12.library", ">=1.0.0")
                    .add_vpm_dependency("com.anatawa12.helper", "^1.0.0"),
            )
            .build();

        let app = collection.get_package("com.anatawa12.app", Version::new(1, 0, 0));
        let helper = collection.get_package("com.anatawa12.helper", Version::new(1, 0, 0));
        let library = collection.get_package("com.anatawa12.library", Version::new(1, 1, 0));

        let resolve = project
            .add_package_request(
                &collection,
                &[app],
                AddPackageOperation::InstallToDependencies,
                false,
            )
            .await
            .unwrap();

        // The library 2.0.0 is selected for the app at first, and replaced with 1.1.0 for
        // the helper. The 'extra' is only for the library 2.0.0 so it must not be installed,
        // and its requirement for the base must not be reported as a conflict.
        assert_installing_to_both(&resolve, &app);
        assert_installing_to_locked_only(&resolve, &helper);
        assert_installing_to_locked_only(&resolve, &library);

        assert_len!(resolve.package_changes(), 3);
        assert_len!(resolve.remove_legacy_folders(), 0);
        assert_len!(resolve.remove_legacy_files(), 0);
        assert_len!(resolve.conflicts(), 0);
    })
}

#[test]
fn package_got_back_to_installed_version_is_not_reinstalled() {
    block_on(async {
        let project = VirtualProjectBuilder::new()
            .add_dependency("com.anatawa12.library", Version::new(1, 1, 0))
            .add_locked("com.anatawa12.library", Version::new(1, 1, 0), &[])
            .build()
            .await
            .unwrap();

        // The collection for tests returns the first match so newer versions come first.
        let collection = PackageCollectionBuilder::new()
            .add(PackageManifest::new(
                "com.anatawa12.library",
                Version::new(2, 0, 0),
            ))
            .add(PackageManifest::new(
                "com.anatawa12.library",
                Version::new(1, 1, 0),
            ))
            .add(
                PackageManifest::new("com.anatawa12.helper", Version::new(1, 0, 0))
                    .add_vpm_dependency("com.anatawa12.library", "^1.0.0"),
            )
            .add(
                PackageManifest::new("com.anatawa12.app", Version::new(1, 0, 0))
                    .add_vpm_dependency("com.anatawa12.library", ">=2.0.0")
                    .add_vpm_dependency("com.anatawa12.helper", "^1.0.0"),
            )
            .build();

        let app = collection.get_package("com.anatawa12.app", Version::new(1, 0, 0));
        let helper = collection.get_package("com.anatawa12.helper", Version::new(1, 0, 0));

        let resolve = project
            .add_package_request(
                &collection,
                &[app],
                AddPackageOperation::InstallToDependencies,
                false,
            )
            .await
            .unwrap();

        // The library 2.0.0 is selected for the app at first, and it gets back to 1.1.0 for
        // the helper. That is the installed version so the library must not be reinstalled.
        assert_installing_to_both(&resolve, &app);
        assert_installing_to_locked_only(&resolve, &helper);

        assert_len!(resolve.package_changes(), 2);
        assert_len!(resolve.remove_legacy_folders(), 0);
        assert_len!(resolve.remove_legacy_files(), 0);

        // No version of the library satisfies both the app and the helper
        assert_len!(resolve.conflicts(), 1);
        let library_conflict = resolve.conflicts().get("com.anatawa12.library").unwrap();
        assert_eq!(
            library_conflict.conflicting_packages(),
            &["com.anatawa12.app".into()]
        );
    })
}

#[test]
fn package_only_for_replaced_package_is_removed_as_unused() {
    block_on(async {
        let project = VirtualProjectBuilder::new()
            .add_dependency("com.anatawa12.library", Version::new(1, 0, 0))
            .add_locked(
                "com.anatawa12.library",
                Version::new(1, 0, 0),
                &[("com.anatawa12.core", "^1.0.0")],
            )
            .add_locked("com.anatawa12.core", Version::new(1, 0, 0), &[])
            .build()
            .await
            .unwrap();

        // The collection for tests returns the first match so newer versions come first.
        let collection = PackageCollectionBuilder::new()
            .add(
                PackageManifest::new("com.anatawa12.library", Version::new(3, 0, 0))
                    .add_vpm_dependency("com.anatawa12.core", "^2.0.0"),
            )
            .add(PackageManifest::new(
                "com.anatawa12.library",
                Version::new(2, 0, 0),
            ))
            .add(
                PackageManifest::new("com.anatawa12.library", Version::new(1, 0, 0))
                    .add_vpm_dependency("com.anatawa12.core", "^1.0.0"),
            )
            .add(
                PackageManifest::new("com.anatawa12.core", Version::new(2, 0, 0))
                    .add_vpm_dependency("com.anatawa12.extra", "^1.0.0"),
            )
            .add(PackageManifest::new(
                "com.anatawa12.core",
                Version::new(1, 0, 0),
            ))
            .add(PackageManifest::new(
                "com.anatawa12.extra",
                Version::new(1, 0, 0),
            ))
            .add(
                PackageManifest::new("com.anatawa12.helper", Version::new(1, 0, 0))
                    .add_vpm_dependency("com.anatawa12.library", "^2.0.0"),
            )
            .add(
                PackageManifest::new("com.anatawa12.app", Version::new(1, 0, 0))
                    .add_vpm_dependency("com.anatawa12.library", ">=2.0.0")
                    .add_vpm_dependency("com.anatawa12.helper", "^1.0.0"),
            )
            .build();

        let app = collection.get_package("com.anatawa12.app", Version::new(1, 0, 0));
        let helper = collection.get_package("com.anatawa12.helper", Version::new(1, 0, 0));
        let library = collection.get_package("com.anatawa12.library", Version::new(2, 0, 0));

        let resolve = project
            .add_package_request(
                &collection,
                &[app],
                AddPackageOperation::InstallToDependencies,
                false,
            )
            .await
            .unwrap();

        // The library 3.0.0 is selected for the app at first, and replaced with 2.0.0 for
        // the helper. The core is upgraded for the library 3.0.0, but the library 2.0.0
        // doesn't need the core, so the core must be removed instead of upgraded.
        assert_installing_to_both(&resolve, &app);
        assert_installing_to_locked_only(&resolve, &helper);
        assert_installing_to_locked_only(&resolve, &library);
        assert_removed(&resolve, "com.anatawa12.core", RemoveReason::Unused);

        assert_len!(resolve.package_changes(), 4);
        assert_len!(resolve.remove_legacy_folders(), 0);
        assert_len!(resolve.remove_legacy_files(), 0);
        assert_len!(resolve.conflicts(), 0);
    })
}

#[test]
fn locked_only_package_is_kept_as_is() {
    block_on(async {
        // The core is locked but nobody requires it since the manifest is inconsistent.
        let project = VirtualProjectBuilder::new()
            .add_dependency("com.anatawa12.library", Version::new(1, 0, 0))
            .add_locked("com.anatawa12.library", Version::new(1, 0, 0), &[])
            .add_locked("com.anatawa12.core", Version::new(1, 0, 0), &[])
            .build()
            .await
            .unwrap();

        // The collection for tests returns the first match so newer versions come first.
        let collection = PackageCollectionBuilder::new()
            .add(
                PackageManifest::new("com.anatawa12.library", Version::new(3, 0, 0))
                    .add_vpm_dependency("com.anatawa12.core", "^2.0.0"),
            )
            .add(PackageManifest::new(
                "com.anatawa12.library",
                Version::new(2, 0, 0),
            ))
            .add(PackageManifest::new(
                "com.anatawa12.library",
                Version::new(1, 0, 0),
            ))
            .add(
                PackageManifest::new("com.anatawa12.core", Version::new(2, 0, 0))
                    .add_vpm_dependency("com.anatawa12.extra", "^1.0.0"),
            )
            .add(PackageManifest::new(
                "com.anatawa12.core",
                Version::new(1, 0, 0),
            ))
            .add(PackageManifest::new(
                "com.anatawa12.extra",
                Version::new(1, 0, 0),
            ))
            .add(
                PackageManifest::new("com.anatawa12.helper", Version::new(1, 0, 0))
                    .add_vpm_dependency("com.anatawa12.library", "^2.0.0"),
            )
            .add(
                PackageManifest::new("com.anatawa12.app", Version::new(1, 0, 0))
                    .add_vpm_dependency("com.anatawa12.library", ">=2.0.0")
                    .add_vpm_dependency("com.anatawa12.helper", "^1.0.0"),
            )
            .build();

        let app = collection.get_package("com.anatawa12.app", Version::new(1, 0, 0));
        let helper = collection.get_package("com.anatawa12.helper", Version::new(1, 0, 0));
        let library = collection.get_package("com.anatawa12.library", Version::new(2, 0, 0));

        let resolve = project
            .add_package_request(
                &collection,
                &[app],
                AddPackageOperation::InstallToDependencies,
                false,
            )
            .await
            .unwrap();

        // The library 3.0.0 is selected for the app at first, and replaced with 2.0.0 for
        // the helper. The core is upgraded for the library 3.0.0, but the library 2.0.0
        // doesn't need the core. The core was not for the library so we must not touch it:
        // it must not be upgraded, and must not be removed.
        assert_installing_to_both(&resolve, &app);
        assert_installing_to_locked_only(&resolve, &helper);
        assert_installing_to_locked_only(&resolve, &library);
        assert!(!(resolve.package_changes()).contains_key("com.anatawa12.core"));

        assert_len!(resolve.package_changes(), 3);
        assert_len!(resolve.remove_legacy_folders(), 0);
        assert_len!(resolve.remove_legacy_files(), 0);
        assert_len!(resolve.conflicts(), 0);
    })
}

#[test]
fn dependency_of_locked_only_package_is_not_unused() {
    block_on(async {
        // The tool is locked but nobody requires it since the manifest is inconsistent.
        // Both the library 1.0.0 and the tool require the core, and the core requires the base.
        let project = VirtualProjectBuilder::new()
            .add_dependency("com.anatawa12.library", Version::new(1, 0, 0))
            .add_locked(
                "com.anatawa12.library",
                Version::new(1, 0, 0),
                &[("com.anatawa12.core", "^1.0.0")],
            )
            .add_locked(
                "com.anatawa12.tool",
                Version::new(1, 0, 0),
                &[("com.anatawa12.core", "^1.0.0")],
            )
            .add_locked(
                "com.anatawa12.core",
                Version::new(1, 0, 0),
                &[("com.anatawa12.base", "^1.0.0")],
            )
            .add_locked("com.anatawa12.base", Version::new(1, 0, 0), &[])
            .build()
            .await
            .unwrap();

        let collection = PackageCollectionBuilder::new()
            .add(PackageManifest::new(
                "com.anatawa12.library",
                Version::new(2, 0, 0),
            ))
            .build();

        let library = collection.get_package("com.anatawa12.library", Version::new(2, 0, 0));

        let resolve = project
            .add_package_request(
                &collection,
                &[library],
                AddPackageOperation::UpgradeLocked,
                false,
            )
            .await
            .unwrap();

        // The library 2.0.0 doesn't need the core, but we keep the tool so the tool needs it.
        assert_installing_to_locked_only(&resolve, &library);

        assert_len!(resolve.package_changes(), 1);
        assert_len!(resolve.remove_legacy_folders(), 0);
        assert_len!(resolve.remove_legacy_files(), 0);
        assert_len!(resolve.conflicts(), 0);
    })
}

#[test]
fn requirement_of_unused_package_is_not_conflict() {
    block_on(async {
        let project = VirtualProjectBuilder::new()
            .add_dependency("com.anatawa12.library", Version::new(1, 0, 0))
            .add_locked(
                "com.anatawa12.library",
                Version::new(1, 0, 0),
                &[("com.anatawa12.core", "^1.0.0")],
            )
            .add_locked(
                "com.anatawa12.core",
                Version::new(1, 0, 0),
                &[("com.vrchat.base", "^1.0.0")],
            )
            .add_locked("com.vrchat.base", Version::new(1, 0, 0), &[])
            .build()
            .await
            .unwrap();

        // The collection for tests returns the first match so newer versions come first.
        let collection = PackageCollectionBuilder::new()
            .add(
                PackageManifest::new("com.anatawa12.library", Version::new(2, 0, 0))
                    .add_vpm_dependency("com.vrchat.base", "^2.0.0"),
            )
            .add(PackageManifest::new(
                "com.vrchat.base",
                Version::new(2, 0, 0),
            ))
            .add(PackageManifest::new(
                "com.vrchat.base",
                Version::new(1, 0, 0),
            ))
            .build();

        let library = collection.get_package("com.anatawa12.library", Version::new(2, 0, 0));
        let base = collection.get_package("com.vrchat.base", Version::new(2, 0, 0));

        let resolve = project
            .add_package_request(
                &collection,
                &[library],
                AddPackageOperation::UpgradeLocked,
                false,
            )
            .await
            .unwrap();

        // The library 2.0.0 doesn't need the core so the core is removed.
        // The base 2.0.0 doesn't satisfy the core, but that's not a conflict.
        assert_installing_to_locked_only(&resolve, &library);
        assert_installing_to_locked_only(&resolve, &base);
        assert_removed(&resolve, "com.anatawa12.core", RemoveReason::Unused);

        assert_len!(resolve.package_changes(), 3);
        assert_len!(resolve.remove_legacy_folders(), 0);
        assert_len!(resolve.remove_legacy_files(), 0);
        assert_len!(resolve.conflicts(), 0);
    })
}

#[test]
fn package_adding_to_dependencies_is_not_unused() {
    block_on(async {
        let project = VirtualProjectBuilder::new()
            .add_dependency("com.anatawa12.library", Version::new(1, 0, 0))
            .add_locked(
                "com.anatawa12.library",
                Version::new(1, 0, 0),
                &[("com.anatawa12.core", "^1.0.0")],
            )
            .add_locked("com.anatawa12.core", Version::new(1, 0, 0), &[])
            .build()
            .await
            .unwrap();

        let collection = PackageCollectionBuilder::new()
            .add(PackageManifest::new(
                "com.anatawa12.library",
                Version::new(2, 0, 0),
            ))
            .add(PackageManifest::new(
                "com.anatawa12.core",
                Version::new(1, 0, 0),
            ))
            .build();

        let library = collection.get_package("com.anatawa12.library", Version::new(2, 0, 0));
        let core = collection.get_package("com.anatawa12.core", Version::new(1, 0, 0));

        let resolve = project
            .add_package_request(
                &collection,
                &[library, core],
                AddPackageOperation::InstallToDependencies,
                false,
            )
            .await
            .unwrap();

        // The library 2.0.0 doesn't need the core, but the core is requested to be added to
        // dependencies of the project. The core is already installed so it's kept as is.
        assert_installing_to_both(&resolve, &library);
        assert_installing_to_dependencies_only(
            &resolve,
            "com.anatawa12.core",
            Version::new(1, 0, 0),
        );

        assert_len!(resolve.package_changes(), 2);
        assert_len!(resolve.remove_legacy_folders(), 0);
        assert_len!(resolve.remove_legacy_files(), 0);
        assert_len!(resolve.conflicts(), 0);
    })
}

#[test]
fn requested_package_is_not_replaced_with_older_version() {
    block_on(async {
        let project = VirtualProjectBuilder::new().build().await.unwrap();

        // The collection for tests returns the first match so newer versions come first.
        let collection = PackageCollectionBuilder::new()
            .add(PackageManifest::new(
                "com.anatawa12.library",
                Version::new(2, 0, 0),
            ))
            .add(PackageManifest::new(
                "com.anatawa12.library",
                Version::new(1, 0, 0),
            ))
            .add(
                PackageManifest::new("com.anatawa12.tool", Version::new(1, 0, 0))
                    .add_vpm_dependency("com.anatawa12.library", "^1.0.0"),
            )
            .build();

        let library = collection.get_package("com.anatawa12.library", Version::new(2, 0, 0));
        let tool = collection.get_package("com.anatawa12.tool", Version::new(1, 0, 0));

        let resolve = project
            .add_package_request(
                &collection,
                &[library, tool],
                AddPackageOperation::InstallToDependencies,
                false,
            )
            .await
            .unwrap();

        // The tool requires the library 1.x, but the library 2.0.0 is requested.
        // We install the requested version, and tell the conflict to the user.
        assert_installing_to_both(&resolve, &library);
        assert_installing_to_both(&resolve, &tool);

        assert_len!(resolve.package_changes(), 2);
        assert_len!(resolve.remove_legacy_folders(), 0);
        assert_len!(resolve.remove_legacy_files(), 0);

        assert_len!(resolve.conflicts(), 1);
        let library_conflict = resolve.conflicts().get("com.anatawa12.library").unwrap();
        assert_eq!(
            library_conflict.conflicting_packages(),
            &["com.anatawa12.tool".into()]
        );
    })
}

#[test]
fn requested_package_is_not_replaced_with_newer_version() {
    block_on(async {
        let project = VirtualProjectBuilder::new().build().await.unwrap();

        // The collection for tests returns the first match so newer versions come first.
        let collection = PackageCollectionBuilder::new()
            .add(PackageManifest::new(
                "com.anatawa12.library",
                Version::new(2, 0, 0),
            ))
            .add(PackageManifest::new(
                "com.anatawa12.library",
                Version::new(1, 0, 0),
            ))
            .add(
                PackageManifest::new("com.anatawa12.tool", Version::new(1, 0, 0))
                    .add_vpm_dependency("com.anatawa12.library", "^2.0.0"),
            )
            .build();

        let library = collection.get_package("com.anatawa12.library", Version::new(1, 0, 0));
        let tool = collection.get_package("com.anatawa12.tool", Version::new(1, 0, 0));

        let resolve = project
            .add_package_request(
                &collection,
                &[library, tool],
                AddPackageOperation::InstallToDependencies,
                false,
            )
            .await
            .unwrap();

        // The tool requires the library 2.x, but the library 1.0.0 is requested.
        // We install the requested version, and tell the conflict to the user.
        assert_installing_to_both(&resolve, &library);
        assert_installing_to_both(&resolve, &tool);

        assert_len!(resolve.package_changes(), 2);
        assert_len!(resolve.remove_legacy_folders(), 0);
        assert_len!(resolve.remove_legacy_files(), 0);

        assert_len!(resolve.conflicts(), 1);
        let library_conflict = resolve.conflicts().get("com.anatawa12.library").unwrap();
        assert_eq!(
            library_conflict.conflicting_packages(),
            &["com.anatawa12.tool".into()]
        );
    })
}

#[test]
fn requested_installed_version_is_not_replaced_with_newer_version() {
    block_on(async {
        let project = VirtualProjectBuilder::new()
            .add_dependency("com.anatawa12.library", Version::new(1, 0, 0))
            .add_locked("com.anatawa12.library", Version::new(1, 0, 0), &[])
            .build()
            .await
            .unwrap();

        // The collection for tests returns the first match so newer versions come first.
        let collection = PackageCollectionBuilder::new()
            .add(PackageManifest::new(
                "com.anatawa12.library",
                Version::new(2, 0, 0),
            ))
            .add(PackageManifest::new(
                "com.anatawa12.library",
                Version::new(1, 0, 0),
            ))
            .add(
                PackageManifest::new("com.anatawa12.tool", Version::new(1, 0, 0))
                    .add_vpm_dependency("com.anatawa12.library", "^2.0.0"),
            )
            .build();

        let library = collection.get_package("com.anatawa12.library", Version::new(1, 0, 0));
        let tool = collection.get_package("com.anatawa12.tool", Version::new(1, 0, 0));

        let resolve = project
            .add_package_request(
                &collection,
                &[library, tool],
                AddPackageOperation::InstallToDependencies,
                false,
            )
            .await
            .unwrap();

        // The library 1.0.0 is requested and installed, so we keep it as same as
        // we do when it's not installed, and tell the conflict to the user.
        assert_installing_to_both(&resolve, &tool);

        assert_len!(resolve.package_changes(), 1);
        assert_len!(resolve.remove_legacy_folders(), 0);
        assert_len!(resolve.remove_legacy_files(), 0);

        assert_len!(resolve.conflicts(), 1);
        let library_conflict = resolve.conflicts().get("com.anatawa12.library").unwrap();
        assert_eq!(
            library_conflict.conflicting_packages(),
            &["com.anatawa12.tool".into()]
        );
    })
}

#[test]
fn requested_upgrade_is_not_skipped() {
    block_on(async {
        let project = VirtualProjectBuilder::new()
            .add_dependency("com.anatawa12.library", Version::new(1, 0, 0))
            .add_locked("com.anatawa12.library", Version::new(1, 0, 0), &[])
            .build()
            .await
            .unwrap();

        // The collection for tests returns the first match so newer versions come first.
        let collection = PackageCollectionBuilder::new()
            .add(PackageManifest::new(
                "com.anatawa12.library",
                Version::new(2, 0, 0),
            ))
            .add(PackageManifest::new(
                "com.anatawa12.library",
                Version::new(1, 0, 0),
            ))
            .add(
                PackageManifest::new("com.anatawa12.tool", Version::new(1, 0, 0))
                    .add_vpm_dependency("com.anatawa12.library", "^1.0.0"),
            )
            .build();

        let library = collection.get_package("com.anatawa12.library", Version::new(2, 0, 0));
        let tool = collection.get_package("com.anatawa12.tool", Version::new(1, 0, 0));

        let resolve = project
            .add_package_request(
                &collection,
                &[library, tool],
                AddPackageOperation::AutoDetected,
                false,
            )
            .await
            .unwrap();

        // The installed library satisfies the tool, but upgrading the library is requested.
        // We must not keep the installed version silently.
        assert_installing_to_locked_only(&resolve, &library);
        assert_installing_to_both(&resolve, &tool);

        assert_len!(resolve.package_changes(), 2);
        assert_len!(resolve.remove_legacy_folders(), 0);
        assert_len!(resolve.remove_legacy_files(), 0);

        assert_len!(resolve.conflicts(), 1);
        let library_conflict = resolve.conflicts().get("com.anatawa12.library").unwrap();
        assert_eq!(
            library_conflict.conflicting_packages(),
            &["com.anatawa12.tool".into()]
        );
    })
}

/// Adds the tool and the user, and checks the packages we always install.
///
/// The tool requires any library so the library 2.0.0 is selected first,
/// and then the helper, which the user requires, requires the library 1.x
/// so the library is replaced with 1.0.0.
async fn add_tool_and_user<'env>(
    project: &vrc_get_vpm::unity_project::UnityProject,
    collection: &'env PackageCollection,
) -> vrc_get_vpm::unity_project::PendingProjectChanges<'env> {
    let tool = collection.get_package("com.anatawa12.tool", Version::new(1, 0, 0));
    let user = collection.get_package("com.anatawa12.user", Version::new(1, 0, 0));

    let resolve = project
        .add_package_request(
            collection,
            &[tool, user],
            AddPackageOperation::InstallToDependencies,
            false,
        )
        .await
        .unwrap();

    let library = collection.get_package("com.anatawa12.library", Version::new(1, 0, 0));
    let helper = collection.get_package("com.anatawa12.helper", Version::new(1, 0, 0));
    assert_installing_to_both(&resolve, &tool);
    assert_installing_to_both(&resolve, &user);
    assert_installing_to_locked_only(&resolve, &helper);
    assert_installing_to_locked_only(&resolve, &library);

    resolve
}

#[test]
fn missing_dependency_of_replaced_version_is_not_reported() {
    block_on(async {
        let project = VirtualProjectBuilder::new().build().await.unwrap();

        // The library 2.0.0 requires the missing package, but the library 1.0.0 is installed.
        // The collection for tests returns the first match so newer versions come first.
        let collection = PackageCollectionBuilder::new()
            .add(
                PackageManifest::new("com.anatawa12.library", Version::new(2, 0, 0))
                    .add_vpm_dependency("com.anatawa12.missing", "^1.0.0"),
            )
            .add(PackageManifest::new(
                "com.anatawa12.library",
                Version::new(1, 0, 0),
            ))
            .add(
                PackageManifest::new("com.anatawa12.helper", Version::new(1, 0, 0))
                    .add_vpm_dependency("com.anatawa12.library", "^1.0.0"),
            )
            .add(
                PackageManifest::new("com.anatawa12.tool", Version::new(1, 0, 0))
                    .add_vpm_dependency("com.anatawa12.library", ">=1.0.0"),
            )
            .add(
                PackageManifest::new("com.anatawa12.user", Version::new(1, 0, 0))
                    .add_vpm_dependency("com.anatawa12.helper", "^1.0.0"),
            )
            .build();

        let resolve = add_tool_and_user(&project, &collection).await;

        assert_len!(resolve.package_changes(), 4);
        assert_len!(resolve.conflicts(), 0);
    })
}

#[test]
fn cyclic_version_replacement_terminates() {
    block_on(async {
        let project = VirtualProjectBuilder::new().build().await.unwrap();

        // Each version of the library and the helper requires the version of the other
        // that requires another version, so replacing versions never settles.
        // The collection for tests returns the first match so newer versions come first.
        let collection = PackageCollectionBuilder::new()
            .add(
                PackageManifest::new("com.anatawa12.library", Version::new(2, 0, 0))
                    .add_vpm_dependency("com.anatawa12.helper", "^1.0.0"),
            )
            .add(
                PackageManifest::new("com.anatawa12.library", Version::new(1, 0, 0))
                    .add_vpm_dependency("com.anatawa12.helper", "^2.0.0"),
            )
            .add(
                PackageManifest::new("com.anatawa12.helper", Version::new(2, 0, 0))
                    .add_vpm_dependency("com.anatawa12.library", "^2.0.0"),
            )
            .add(
                PackageManifest::new("com.anatawa12.helper", Version::new(1, 0, 0))
                    .add_vpm_dependency("com.anatawa12.library", "^1.0.0"),
            )
            .add(
                PackageManifest::new("com.anatawa12.tool", Version::new(1, 0, 0))
                    .add_vpm_dependency("com.anatawa12.library", ">=1.0.0"),
            )
            .build();

        let tool = collection.get_package("com.anatawa12.tool", Version::new(1, 0, 0));

        let resolve = project
            .add_package_request(
                &collection,
                &[tool],
                AddPackageOperation::InstallToDependencies,
                false,
            )
            .await
            .unwrap();

        // No combination satisfies everyone, so we must stop with a conflict.
        assert_installing_to_both(&resolve, &tool);
        assert_len!(resolve.package_changes(), 3);
        assert!(!resolve.conflicts().is_empty());
    })
}

#[test]
fn cyclic_version_replacement_installs_other_dependencies() {
    block_on(async {
        let project = VirtualProjectBuilder::new().build().await.unwrap();

        // Replacing versions of the library and the helper never settles like above.
        // The library and the helper require different versions of the common,
        // so the common is queued again after each replacement and never processed
        // until we stop replacing versions.
        let collection = PackageCollectionBuilder::new()
            .add(
                PackageManifest::new("com.anatawa12.library", Version::new(2, 0, 0))
                    .add_vpm_dependency("com.anatawa12.helper", "^1.0.0")
                    .add_vpm_dependency("com.anatawa12.common", "^2.0.0"),
            )
            .add(
                PackageManifest::new("com.anatawa12.library", Version::new(1, 0, 0))
                    .add_vpm_dependency("com.anatawa12.helper", "^2.0.0")
                    .add_vpm_dependency("com.anatawa12.common", "^2.0.0"),
            )
            .add(
                PackageManifest::new("com.anatawa12.helper", Version::new(2, 0, 0))
                    .add_vpm_dependency("com.anatawa12.library", "^2.0.0")
                    .add_vpm_dependency("com.anatawa12.common", "^1.0.0"),
            )
            .add(
                PackageManifest::new("com.anatawa12.helper", Version::new(1, 0, 0))
                    .add_vpm_dependency("com.anatawa12.library", "^1.0.0")
                    .add_vpm_dependency("com.anatawa12.common", "^1.0.0"),
            )
            .add(PackageManifest::new(
                "com.anatawa12.common",
                Version::new(2, 0, 0),
            ))
            .add(PackageManifest::new(
                "com.anatawa12.common",
                Version::new(1, 0, 0),
            ))
            .add(
                PackageManifest::new("com.anatawa12.tool", Version::new(1, 0, 0))
                    .add_vpm_dependency("com.anatawa12.library", ">=1.0.0"),
            )
            .build();

        let tool = collection.get_package("com.anatawa12.tool", Version::new(1, 0, 0));

        let resolve = project
            .add_package_request(
                &collection,
                &[tool],
                AddPackageOperation::InstallToDependencies,
                false,
            )
            .await
            .unwrap();

        // The common is installed even though we stop replacing versions.
        assert_installing_to_both(&resolve, &tool);
        assert_len!(resolve.package_changes(), 4);
        assert!(
            resolve
                .package_changes()
                .contains_key("com.anatawa12.common")
        );
        assert!(!resolve.conflicts().is_empty());
    })
}

// endregion

// region rollback on error

#[test]
fn no_temp_folder_after_add() {
    block_on(async {
        let mut project = VirtualProjectBuilder::new()
            .add_dependency_range("com.vrchat.avatars", "~3.5.x")
            .add_locked(
                "com.vrchat.avatars",
                Version::new(3, 4, 2),
                &[("com.vrchat.base", "3.4.2")],
            )
            .add_locked("com.vrchat.base", Version::new(3, 4, 2), &[])
            .add_file(
                "Packages/com.vrchat.avatars/package.json",
                r#"{"name":"com.vrchat.avatars","version":"3.4.2"}"#,
            )
            .add_file("Packages/com.vrchat.avatars/content.txt", "text")
            .build()
            .await
            .unwrap();

        let env = VirtualInstaller::new();

        let resolve = project
            .remove_request(&["com.vrchat.avatars"])
            .await
            .unwrap();

        project.apply_pending_changes(&env, resolve).await.unwrap();

        assert_eq!(
            project
                .io()
                .metadata("Temp".as_ref())
                .await
                .unwrap_err()
                .kind(),
            io::ErrorKind::NotFound
        );
        assert_eq!(
            project
                .io()
                .metadata("Packages/com.vrchat.avatars".as_ref())
                .await
                .unwrap_err()
                .kind(),
            io::ErrorKind::NotFound
        );
    })
}

#[test]
#[ignore = "No suitable way to lock a file"]
fn locked_in_package_folder() {
    block_on(async {
        let mut project = VirtualProjectBuilder::new()
            .add_dependency_range("com.vrchat.avatars", "~3.5.x")
            .add_locked(
                "com.vrchat.avatars",
                Version::new(3, 4, 2),
                &[("com.vrchat.base", "3.4.2")],
            )
            .add_locked("com.vrchat.base", Version::new(3, 4, 2), &[])
            .add_file(
                "Packages/com.vrchat.avatars/package.json",
                r#"{"name":"com.vrchat.avatars","version":"3.4.2"}"#,
            )
            .add_file("Packages/com.vrchat.avatars/content.txt", "text")
            .build()
            .await
            .unwrap();

        //project.io().lock("Packages/com.vrchat.avatars/content.txt".as_ref()).await.unwrap();

        let env = VirtualInstaller::new();

        let resolve = project
            .remove_request(&["com.vrchat.avatars"])
            .await
            .unwrap();

        project.apply_pending_changes(&env, resolve).await.unwrap();

        assert_eq!(
            project
                .io()
                .metadata("Packages/com.vrchat.avatars".as_ref())
                .await
                .unwrap_err()
                .kind(),
            io::ErrorKind::NotFound
        );
        project.io().metadata("Temp".as_ref()).await.unwrap();
        project
            .io()
            .metadata("Temp/vrc-get".as_ref())
            .await
            .unwrap();
    })
}

#[test]
fn error_in_install_does_not_break_project() {
    block_on(async {
        let mut project = VirtualProjectBuilder::new()
            .add_dependency("com.vrchat.avatars", Version::new(3, 5, 0))
            .add_locked(
                "com.vrchat.avatars",
                Version::new(3, 4, 2),
                &[("com.vrchat.base", "3.4.2")],
            )
            .add_locked("com.vrchat.base", Version::new(3, 4, 2), &[])
            .add_file(
                "Packages/com.vrchat.avatars/package.json",
                r#"{"name":"com.vrchat.avatars","version":"3.4.2"}"#,
            )
            .add_file("Packages/com.vrchat.avatars/content.txt", "text")
            .build()
            .await
            .unwrap();

        let packages = PackageCollectionBuilder::new()
            .add(PackageManifest::new(
                "com.vrchat.avatars",
                Version::new(3, 10, 0),
            ))
            .build();
        let env = VirtualInstaller::new(); // This installer always throw error

        let resolve = project
            .add_package_request(
                &packages,
                &[packages.get_package("com.vrchat.avatars", Version::new(3, 10, 0))],
                AddPackageOperation::AutoDetected,
                true,
            )
            .await
            .unwrap();

        project
            .apply_pending_changes(&env, resolve)
            .await
            .unwrap_err();

        assert!(
            project
                .io()
                .metadata("Packages/com.vrchat.avatars".as_ref())
                .await
                .is_ok(),
        );
    })
}

// endregion

// region unlocked

#[test]
fn install_depends_on_unlocked() {
    block_on(async {
        let project = VirtualProjectBuilder::new()
            .add_file(
                "Packages/base/package.json",
                r#"{"name":"com.vrchat.base","version":"1.0.0"}"#,
            )
            .build()
            .await
            .unwrap();

        let collection = PackageCollectionBuilder::new()
            .add(
                PackageManifest::new("com.vrchat.avatars", Version::new(1, 0, 0))
                    .add_vpm_dependency("com.vrchat.base", "1.0.0"),
            )
            .build();

        let avatars_package = collection.get_package("com.vrchat.avatars", Version::new(1, 0, 0));

        let result = project
            .add_package_request(
                &collection,
                &[avatars_package],
                AddPackageOperation::InstallToDependencies,
                false,
            )
            .await
            .unwrap();

        assert_len!(result.package_changes(), 1);
        assert_len!(result.remove_legacy_folders(), 0);
        assert_len!(result.remove_legacy_files(), 0);
        assert_len!(result.conflicts(), 0);

        assert_installing_to_both(&result, &avatars_package);
    })
}

#[test]
fn install_conflict_with_unlocked() {
    block_on(async {
        let project = VirtualProjectBuilder::new()
            .add_file(
                "Packages/base/package.json",
                r#"{"name":"com.vrchat.base","version":"1.0.0"}"#,
            )
            .build()
            .await
            .unwrap();

        let collection = PackageCollectionBuilder::new()
            .add(
                PackageManifest::new("com.vrchat.avatars", Version::new(1, 1, 0))
                    .add_vpm_dependency("com.vrchat.base", "1.1.0"),
            )
            .build();

        let avatars_package = collection.get_package("com.vrchat.avatars", Version::new(1, 1, 0));

        let result = project
            .add_package_request(
                &collection,
                &[avatars_package],
                AddPackageOperation::InstallToDependencies,
                false,
            )
            .await
            .unwrap();

        assert_len!(result.package_changes(), 1);
        assert_len!(result.remove_legacy_folders(), 0);
        assert_len!(result.remove_legacy_files(), 0);
        assert_len!(result.conflicts(), 1);

        assert_installing_to_both(&result, &avatars_package);

        let base_conflict = result.conflicts().get("com.vrchat.base").unwrap();
        assert_eq!(
            base_conflict.conflicting_packages(),
            &["com.vrchat.avatars".into()]
        )
    })
}

#[test]
fn install_multiple_packages_replacing_unlocked() {
    block_on(async {
        let project = VirtualProjectBuilder::new()
            .add_file(
                "Packages/tool/package.json",
                r#"{"name":"com.anatawa12.tool","version":"1.0.0"}"#,
            )
            .build()
            .await
            .unwrap();

        let collection = PackageCollectionBuilder::new()
            .add(PackageManifest::new(
                "com.anatawa12.tool",
                Version::new(1, 1, 0),
            ))
            .add(
                PackageManifest::new("com.vrchat.avatars", Version::new(1, 0, 0))
                    .add_vpm_dependency("com.vrchat.base", "1.0.0"),
            )
            .add(PackageManifest::new(
                "com.vrchat.base",
                Version::new(1, 0, 0),
            ))
            .build();

        let tool = collection.get_package("com.anatawa12.tool", Version::new(1, 1, 0));
        let avatars = collection.get_package("com.vrchat.avatars", Version::new(1, 0, 0));
        let base = collection.get_package("com.vrchat.base", Version::new(1, 0, 0));

        // The requested package must be installed over the unlocked one regardless of
        // the order of packages even if the other package installs their dependencies.
        for packages in [[tool, avatars], [avatars, tool]] {
            let result = project
                .add_package_request(
                    &collection,
                    &packages,
                    AddPackageOperation::InstallToDependencies,
                    false,
                )
                .await
                .unwrap();

            // all requested packages and their dependencies are installed
            assert_installing_to_both(&result, &tool);
            assert_installing_to_both(&result, &avatars);
            assert_installing_to_locked_only(&result, &base);

            assert_len!(result.package_changes(), 3);
            assert_len!(result.remove_legacy_folders(), 0);
            assert_len!(result.remove_legacy_files(), 0);
        }
    })
}

// endregion

#[test]
fn reinstall_missing_requested_package_and_its_dependencies() {
    block_on(async {
        let project = VirtualProjectBuilder::new()
            .add_dependency("com.vrchat.avatars", Version::new(1, 0, 0))
            .add_locked_missing(
                "com.vrchat.avatars",
                Version::new(1, 0, 0),
                &[("com.vrchat.base", "1.0.0")],
            )
            .add_locked_missing("com.vrchat.base", Version::new(1, 0, 0), &[])
            // missing too, but not in the dependency trees of the request: left as is
            .add_dependency("com.anatawa12.other", Version::new(1, 0, 0))
            .add_locked_missing("com.anatawa12.other", Version::new(1, 0, 0), &[])
            .build()
            .await
            .unwrap();

        let collection = PackageCollectionBuilder::new()
            .add(
                PackageManifest::new("com.vrchat.avatars", Version::new(1, 0, 0))
                    .add_vpm_dependency("com.vrchat.base", "1.0.0"),
            )
            .add(PackageManifest::new(
                "com.vrchat.base",
                Version::new(1, 0, 0),
            ))
            .add(PackageManifest::new(
                "com.anatawa12.other",
                Version::new(1, 0, 0),
            ))
            .build();

        let avatars_package = collection.get_package("com.vrchat.avatars", Version::new(1, 0, 0));
        let base_package = collection.get_package("com.vrchat.base", Version::new(1, 0, 0));

        let result = project
            .add_package_request(
                &collection,
                &[avatars_package],
                AddPackageOperation::InstallToDependencies,
                false,
            )
            .await
            .unwrap();

        assert_len!(result.package_changes(), 2);
        assert_len!(result.conflicts(), 0);

        assert_install_only(&result, &avatars_package);
        assert_install_only(&result, &base_package);
    })
}

#[test]
fn reinstall_missing_locked_package_not_in_collection() {
    block_on(async {
        let project = VirtualProjectBuilder::new()
            .add_dependency("com.vrchat.avatars", Version::new(1, 0, 0))
            .add_locked(
                "com.vrchat.avatars",
                Version::new(1, 0, 0),
                &[("com.vrchat.base", "1.0.0")],
            )
            .add_locked_missing("com.vrchat.base", Version::new(1, 0, 0), &[])
            .build()
            .await
            .unwrap();

        // the locked version of the missing package is not in the collection
        let collection = PackageCollectionBuilder::new()
            .add(
                PackageManifest::new("com.vrchat.avatars", Version::new(1, 0, 0))
                    .add_vpm_dependency("com.vrchat.base", "1.0.0"),
            )
            .build();

        let avatars_package = collection.get_package("com.vrchat.avatars", Version::new(1, 0, 0));

        let err = project
            .add_package_request(
                &collection,
                &[avatars_package],
                AddPackageOperation::InstallToDependencies,
                false,
            )
            .await
            .expect_err("should fail");

        match err {
            AddPackageErr::DependenciesNotFound { dependencies } => {
                assert_eq!(dependencies.len(), 1);
                assert_eq!(dependencies[0].0.as_ref(), "com.vrchat.base");
            }
            _ => panic!("unexpected error: {err:?}"),
        }
    })
}
