/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

use crate::unity_project::package_resolution::{MissingDependencies, Request};
use crate::unity_project::pending_project_changes::RemoveReason;
use crate::unity_project::vpm_manifest::VpmManifest;
use crate::unity_project::{PendingProjectChanges, package_resolution};
use crate::version::{DependencyRange, VersionRange};
use crate::{PackageCollection, PackageInfo, UnityProject, VersionSelector};
use log::debug;
use std::collections::{HashSet, VecDeque};
use std::fmt;

#[derive(Debug)]
#[non_exhaustive]
pub enum AddPackageErr {
    DependenciesNotFound {
        dependencies: Vec<(Box<str>, VersionRange)>,
    },
    UpgradingNonLockedPackage {
        package_name: Box<str>,
    },
    DowngradingNonLockedPackage {
        package_name: Box<str>,
    },
    UpgradingWithDowngrade {
        package_name: Box<str>,
    },
}

impl fmt::Display for AddPackageErr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AddPackageErr::DependenciesNotFound { dependencies } => {
                write!(f, "Following dependencies are not found: ")?;
                let mut first = true;
                for (dep, range) in dependencies {
                    if !first {
                        write!(f, ", ")?;
                    }
                    write!(f, "{dep}@{range}")?;
                    first = false;
                }
                Ok(())
            }
            AddPackageErr::UpgradingNonLockedPackage { package_name } => write!(
                f,
                "Package {package_name} is not locked, so it cannot be upgraded"
            ),
            AddPackageErr::DowngradingNonLockedPackage { package_name } => write!(
                f,
                "Package {package_name} is not locked, so it cannot be downgraded"
            ),
            AddPackageErr::UpgradingWithDowngrade { package_name } => write!(
                f,
                "Package {package_name} is locked, so it cannot be downgraded"
            ),
        }
    }
}

impl std::error::Error for AddPackageErr {}

#[non_exhaustive]
#[derive(Debug)]
pub enum AddPackageOperation {
    InstallToDependencies,
    UpgradeLocked,
    Downgrade,
    AutoDetected,
    /// Same as `InstallToDependencies`, except that the packages in `exact_packages` are
    /// downgraded to the requested version if a newer version is locked.
    InstallToDependenciesWithExact {
        exact_packages: HashSet<Box<str>>,
    },
}

// adding package
impl UnityProject {
    /// Creates a new `AddPackageRequest` to add the specified packages.
    ///
    /// You should call `apply_pending_changes` to apply the changes after confirming to the user.
    pub async fn add_package_request<'env>(
        &self,
        env: &'env impl PackageCollection,
        packages: &[PackageInfo<'env>],
        operation: AddPackageOperation,
        allow_prerelease: bool,
    ) -> Result<PendingProjectChanges<'env>, AddPackageErr> {
        // if same or newer requested package is in locked dependencies,
        // just add requested version into dependencies
        let mut adding_packages = Vec::with_capacity(packages.len());

        let mut changes = super::pending_project_changes::Builder::new();

        for &request in packages {
            debug!("Validating Package: {}", request.name());

            {
                fn install_to_dependencies<'env>(
                    request: PackageInfo<'env>,
                    this: &UnityProject,
                    adding_packages: &mut Vec<PackageInfo<'env>>,
                    changes: &mut super::pending_project_changes::Builder,
                ) -> Result<(), AddPackageErr> {
                    let add_to_dependencies = this
                        .manifest
                        .get_dependency(request.name())
                        .and_then(|range| range.as_single_version())
                        .map(|full| &full < request.version())
                        .unwrap_or(true);

                    if add_to_dependencies {
                        debug!("Adding package {} to dependencies", request.name());
                        changes.add_to_dependencies(
                            request.name().into(),
                            DependencyRange::version(request.version().clone()),
                        );
                    }

                    check_and_add_adding_package(request, adding_packages, &this.manifest);

                    Ok(())
                }

                fn upgrade_locked<'env>(
                    request: PackageInfo<'env>,
                    this: &UnityProject,
                    adding_packages: &mut Vec<PackageInfo<'env>>,
                    _changes: &mut super::pending_project_changes::Builder,
                ) -> Result<(), AddPackageErr> {
                    check_and_add_adding_package(request, adding_packages, &this.manifest);
                    Ok(())
                }

                fn downgrade<'env>(
                    request: PackageInfo<'env>,
                    this: &UnityProject,
                    adding_packages: &mut Vec<PackageInfo<'env>>,
                    changes: &mut super::pending_project_changes::Builder,
                ) -> Result<(), AddPackageErr> {
                    let downgrade_dependencies = this
                        .manifest
                        .get_dependency(request.name())
                        .map(|range| !range.matches(request.version()))
                        .unwrap_or(false);

                    if downgrade_dependencies {
                        debug!(
                            "Downgrading package {} to version {} in dependencies",
                            request.name(),
                            request.version()
                        );
                        // downgrade to >= requested version
                        changes.add_to_dependencies(
                            request.name().into(),
                            DependencyRange::version(request.version().clone()),
                        );
                    }

                    // always add to adding_packages since downloading
                    debug!(
                        "Adding package {} to locked packages at version {}",
                        request.name(),
                        request.version()
                    );
                    adding_packages.push(request);

                    Ok(())
                }

                match &operation {
                    AddPackageOperation::InstallToDependencies => {
                        install_to_dependencies(request, self, &mut adding_packages, &mut changes)?;
                    }
                    AddPackageOperation::UpgradeLocked => {
                        if self.manifest.get_locked(request.name()).is_none() {
                            // if package is not locked, it cannot be updated
                            return Err(AddPackageErr::UpgradingNonLockedPackage {
                                package_name: request.name().into(),
                            });
                        }

                        upgrade_locked(request, self, &mut adding_packages, &mut changes)?;
                    }
                    AddPackageOperation::Downgrade => {
                        let Some(locked_version) = self.manifest.get_locked(request.name()) else {
                            // if package is not locked, it cannot be updated
                            return Err(AddPackageErr::DowngradingNonLockedPackage {
                                package_name: request.name().into(),
                            });
                        };

                        if locked_version.version() < request.version() {
                            // if the locked version is older than the requested version,
                            // it cannot be downgraded
                            return Err(AddPackageErr::UpgradingWithDowngrade {
                                package_name: request.name().into(),
                            });
                        }

                        downgrade(request, self, &mut adding_packages, &mut changes)?;
                    }
                    AddPackageOperation::InstallToDependenciesWithExact { exact_packages } => {
                        match self.manifest.get_locked(request.name()) {
                            Some(locked)
                                if exact_packages.contains(request.name())
                                    && locked.version() > request.version() =>
                            {
                                debug!(
                                    "Downgrading package {} to exact version {}",
                                    request.name(),
                                    request.version()
                                );
                                let set_dependencies = self
                                    .manifest
                                    .get_dependency(request.name())
                                    .map(|range| !range.matches(request.version()))
                                    .unwrap_or(true);
                                if set_dependencies {
                                    changes.add_to_dependencies(
                                        request.name().into(),
                                        DependencyRange::version(request.version().clone()),
                                    );
                                }
                                adding_packages.push(request);
                            }
                            _ => {
                                install_to_dependencies(
                                    request,
                                    self,
                                    &mut adding_packages,
                                    &mut changes,
                                )?;
                            }
                        }
                    }
                    AddPackageOperation::AutoDetected => {
                        match self.manifest.get_locked(request.name()) {
                            None => {
                                // not installed: install to dependencies

                                debug!("Adding package {} to dependencies", request.name());

                                install_to_dependencies(
                                    request,
                                    self,
                                    &mut adding_packages,
                                    &mut changes,
                                )?;
                            }
                            // already installed: upgrade, downgrade, or reinstall
                            Some(locked) => match locked.version().cmp(request.version()) {
                                std::cmp::Ordering::Less => {
                                    // upgrade
                                    debug!(
                                        "Upgrading package {} to version {}",
                                        request.name(),
                                        request.version()
                                    );
                                    upgrade_locked(
                                        request,
                                        self,
                                        &mut adding_packages,
                                        &mut changes,
                                    )?;
                                }
                                std::cmp::Ordering::Equal => {
                                    // reinstall
                                    debug!(
                                        "Reinstalling package {} at version {}",
                                        request.name(),
                                        request.version()
                                    );
                                    adding_packages.push(request);
                                }
                                std::cmp::Ordering::Greater => {
                                    // downgrade
                                    debug!(
                                        "Downgrading package {} to version {}",
                                        request.name(),
                                        request.version()
                                    );
                                    downgrade(request, self, &mut adding_packages, &mut changes)?;
                                }
                            },
                        }
                    }
                }
            }

            fn check_and_add_adding_package<'env>(
                request: PackageInfo<'env>,
                adding_packages: &mut Vec<PackageInfo<'env>>,
                manifest: &VpmManifest,
            ) {
                if manifest
                    .get_locked(request.name())
                    .map(|version| version.version() < request.version())
                    .unwrap_or(true)
                {
                    debug!(
                        "Adding package {} to locked packages at version {}",
                        request.name(),
                        request.version()
                    );
                    adding_packages.push(request);
                } else {
                    debug!(
                        "Package {} is already locked at newer version than {}: version {}",
                        request.name(),
                        request.version(),
                        manifest.get_locked(request.name()).unwrap().version()
                    );
                }
            }
        }

        debug!("Validation finished");

        // recover a broken project: requested packages and their dependencies that are locked
        // but missing from Packages are installed again
        let reinstalling = self.missing_locked_packages(env, packages)?;

        if adding_packages.is_empty() {
            if reinstalling.is_empty() {
                debug!("No new packages to add, returning early");
                // early return: nothing new to install
                return Ok(changes.build_no_resolve());
            }

            for pkg in reinstalling {
                debug!(
                    "Reinstalling missing package {}@{}",
                    pkg.name(),
                    pkg.version()
                );
                changes.reinstall_locked(pkg);
            }
            return Ok(changes.build_resolve(self).await);
        }

        debug!("Resolving dependencies");

        // The user selected the locked version of these packages, so we keep the version
        // as we do for the packages we install.
        let keep_locked = (packages.iter())
            .filter(|request| (adding_packages.iter()).all(|x| x.name() != request.name()))
            .filter(|request| {
                (self.manifest.get_locked(request.name()))
                    .is_some_and(|locked| locked.version() == request.version())
            })
            .map(|request| Request::KeepLocked(request.name()))
            .collect::<Vec<_>>();

        let mut missing_dependencies = MissingDependencies::new();
        let result = package_resolution::collect_adding_packages(
            (self.manifest.dependencies())
                .map(|(name, original_range)| {
                    if let Some(new_range) = changes.get_dependencies(name) {
                        (name, new_range)
                    } else {
                        (name, original_range)
                    }
                })
                .chain(
                    (changes.adding_dependencies())
                        .filter(|(name, _)| self.manifest.get_dependency(name).is_none()),
                ),
            self.manifest.all_locked(),
            self.unlocked_packages.iter(),
            |pkg| self.manifest.get_locked(pkg),
            Some(self.unity_version()),
            env,
            (adding_packages.into_iter())
                .map(Request::Package)
                .chain(keep_locked)
                .collect(),
            allow_prerelease,
            true,
            &mut missing_dependencies,
        );
        if !missing_dependencies.is_empty() {
            return Err(AddPackageErr::DependenciesNotFound {
                dependencies: missing_dependencies.into_vec(),
            });
        }

        debug!("Resolving finished");

        for pkg in result.new_packages {
            debug!("Installing package {}@{}", pkg.name(), pkg.version());
            changes.install_to_locked(pkg);

            for (dir, _) in self.unlocked_packages.iter().filter(|(dir, unlocked)| {
                dir.as_ref() == pkg.name()
                    || unlocked
                        .as_ref()
                        .map(|x| x.name() == pkg.name())
                        .unwrap_or(false)
            }) {
                changes.unlocked_installation_conflict(pkg.name().into(), dir.clone());
            }
        }

        for (package, conflicts_with) in result.conflicts {
            debug!("package {package} conflicts with {conflicts_with:?}");
            changes.conflict_multiple(package, conflicts_with);
        }

        for name in result
            .found_legacy_packages
            .into_iter()
            .filter(|name| self.is_locked(name))
        {
            debug!("removing legacy package {name}");
            changes.remove(name, RemoveReason::Legacy);
        }

        for name in result.unused_packages {
            debug!("removing unused package {name}");
            changes.remove(name, RemoveReason::Unused);
        }

        for pkg in reinstalling {
            debug!(
                "Reinstalling missing package {}@{}",
                pkg.name(),
                pkg.version()
            );
            changes.reinstall_locked(pkg);
        }

        debug!("Building changes (finding legacy assets, checking conflicts)");

        let changes = changes.build_resolve(self).await;

        debug!("Resolving finished");

        Ok(changes)
    }
}

impl UnityProject {
    /// Locked packages that are missing from Packages, in the dependency trees of `packages`,
    /// at their locked versions.
    fn missing_locked_packages<'env>(
        &self,
        env: &'env impl PackageCollection,
        packages: &[PackageInfo<'env>],
    ) -> Result<Vec<PackageInfo<'env>>, AddPackageErr> {
        let mut missing = Vec::new();
        let mut not_found = MissingDependencies::new();
        let mut visited = HashSet::<&str>::new();
        let mut queue = VecDeque::<&str>::new();
        for package in packages {
            queue.push_back(package.name());
            queue.extend(package.vpm_dependencies().keys().map(|x| x.as_ref()));
        }

        while let Some(name) = queue.pop_front() {
            if !visited.insert(name) {
                continue;
            }
            let Some(locked) = self.manifest.get_locked(name) else {
                continue;
            };
            queue.extend(locked.dependencies().keys().map(|x| x.as_ref()));
            if self.installed_packages.contains_key(name) {
                continue;
            }
            match env
                .find_package_by_name(name, VersionSelector::specific_version(locked.version()))
            {
                Some(pkg) => missing.push(pkg),
                None => not_found.add(name, &VersionRange::specific(locked.version().clone())),
            }
        }

        if not_found.is_empty() {
            Ok(missing)
        } else {
            Err(AddPackageErr::DependenciesNotFound {
                dependencies: not_found.into_vec(),
            })
        }
    }
}
