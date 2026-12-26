/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

use super::{ResultExt, Settings, UnityProject, UserRepoSetting, load_collection};
use crate::commands::load_unity;
use clap::{Parser, Subcommand};
use itertools::Itertools;
use serde::Serialize;
use std::collections::HashSet;
use std::num::NonZeroU32;
use std::path::Path;
use vrc_get_vpm::PackageCollection;
use vrc_get_vpm::environment::PackageCollection as CachedPackages;
use vrc_get_vpm::io::DefaultEnvironmentIo;
use vrc_get_vpm::repository::LocalCachedRepository;
use vrc_get_vpm::version::{StrictEqVersion, UnityVersion, Version, VersionRange};

/// Shows information for other program.
#[derive(Subcommand)]
#[command(author, version)]
pub enum Info {
    Project(Project),
    Package(Package),
}

multi_command!(Info is Project, Package);

/// Show project information
///
/// Without --json-format, this will emit human readable information
/// With --json-format, this will emit machine-readable information with json
#[derive(Parser)]
#[command(author, version)]
pub struct Project {
    /// Path to project dir. by default CWD or parents of CWD will be used
    #[arg(short = 'p', long = "project")]
    project: Option<Box<Path>>,

    /// Show cached repositories offering each locked package version (without fetching updates)
    #[arg(long, conflicts_with = "json_format")]
    repositories: bool,

    /// Output json format
    #[arg(long = "json-format")]
    json_format: Option<NonZeroU32>,
}

impl Project {
    pub async fn run(self) {
        let unity = load_unity(self.project).await;

        match self.json_format.map(|x| x.get()).unwrap_or_default() {
            0 => {
                let collection = if self.repositories {
                    let io = DefaultEnvironmentIo::new_default();
                    let settings = Settings::load(&io).await.exit_context("loading settings");
                    let cache = CachedPackages::load_cache(&settings, &io)
                        .await
                        .exit_context("loading repositories");
                    Some((settings, cache))
                } else {
                    None
                };
                Self::human_readable(&unity, collection.as_ref());
            }
            1 => {
                Self::version1(&unity).await;
            }
            unsupported => exit_with!("unsupported json version: {unsupported}"),
        };
    }

    fn human_readable(unity: &UnityProject, collection: Option<&(Settings, CachedPackages)>) {
        eprintln!("Project at {}", unity.project_dir().display());
        eprintln!("Using unity {}", unity.unity_version());
        eprintln!();
        eprintln!("Locked Packages:");
        for locked in unity.locked_packages() {
            if let Some(installed) = unity
                .get_installed_package(locked.name())
                .map(|x| x.version())
            {
                eprintln!(
                    "{package} version {version} with installed version {installed}",
                    package = locked.name(),
                    version = locked.version(),
                    installed = installed,
                );
            } else {
                eprintln!(
                    "{package} version {version} not installed",
                    package = locked.name(),
                    version = locked.version(),
                );
            }
            if let Some((settings, collection)) = collection {
                let candidates = candidate_repositories(
                    collection.get_remote_with_path(),
                    settings.get_user_repos(),
                    locked.name(),
                    locked.version(),
                );
                if candidates.is_empty() {
                    eprintln!("  No matching repository in the local cache");
                } else {
                    for label in candidates {
                        eprintln!("  Candidate repository: {label}");
                    }
                }
                if collection.user_packages().iter().any(|(_, pkg)| {
                    pkg.name() == locked.name()
                        && StrictEqVersion(pkg.version()) == StrictEqVersion(locked.version())
                }) {
                    eprintln!("  Matching local user package (not a repository)");
                }
            }
        }

        if collection.is_some() {
            eprintln!();
            eprintln!(
                "Repository numbers correspond to vrc-get repo list --numbered (which may show private URLs)."
            );
        }

        eprintln!();
        eprintln!("Not Locked but installed Packages:");

        for (package, installed) in unity.unlocked_packages() {
            if let Some(installed) = installed {
                eprintln!(
                    "{package} version {installed}",
                    installed = installed.version()
                );
            }
        }
    }

    pub async fn version1(unity: &UnityProject) {
        #[derive(Serialize)]
        struct Project<'a> {
            unity_version: Option<UnityVersion>,
            packages: &'a [PackageInfo<'a>],
        }

        #[derive(Serialize)]
        struct PackageInfo<'a> {
            name: &'a str,
            installed: Option<&'a Version>,
            locked: Option<&'a Version>,
            requested: Vec<&'a VersionRange>,
        }

        let mut packages = vec![];

        for locked in unity.locked_packages() {
            packages.push(PackageInfo {
                name: locked.name(),
                installed: unity
                    .get_installed_package(locked.name())
                    .map(|x| x.version()),
                locked: Some(locked.version()),
                requested: vec![], // TODO: add requests from locked packages
            });
        }

        for (package, installed) in unity.unlocked_packages() {
            if let Some(installed) = installed {
                packages.push(PackageInfo {
                    name: package,
                    installed: Some(installed.version()),
                    locked: None,
                    requested: vec![],
                });
            }
        }

        let unlocked_names: HashSet<_> = unity
            .unlocked_packages()
            .iter()
            .filter_map(|(_, pkg)| pkg.as_ref())
            .map(|x| x.name())
            .collect();

        let unlocked_dependencies = unity
            .unlocked_packages()
            .iter()
            .filter_map(|(_, pkg)| pkg.as_ref())
            .flat_map(|pkg| pkg.vpm_dependencies())
            .filter(|(k, _)| !unity.is_locked(k.as_ref()))
            .filter(|(k, _)| !unlocked_names.contains(k.as_ref()))
            .into_group_map();
        for (package, requested) in unlocked_dependencies {
            packages.push(PackageInfo {
                name: package,
                installed: None,
                locked: None,
                requested,
            });
        }

        let project = Project {
            unity_version: Some(unity.unity_version()),
            packages: packages.as_slice(),
        };

        println!("{}", serde_json::to_string(&project).unwrap());
    }
}

// A lock records a version, not which repository originally supplied it.
fn candidate_repositories<'a>(
    repos: impl Iterator<Item = (&'a Path, &'a LocalCachedRepository)>,
    configured: &[UserRepoSetting],
    package: &str,
    version: &Version,
) -> Vec<String> {
    repos
        .filter(|(_, repo)| repo.repo().contains_exact_version(package, version))
        .map(|(path, repo)| {
            // Cache paths are the identity used by RepoHolder, not the repository's
            // self-reported URL (which a local copy may share with a remote source).
            let setting = configured
                .iter()
                .enumerate()
                .rfind(|(_, r)| r.local_path() == path);
            let name = setting
                .and_then(|(_, r)| r.name())
                .or_else(|| repo.name())
                .map(safe_repository_label);
            let id = repo
                .id()
                .or_else(|| setting.and_then(|(_, r)| r.id()))
                .map(safe_repository_label)
                .or_else(|| repo.url().map(|url| url.origin().ascii_serialization()));
            let mut label = match (name, id) {
                (Some(name), Some(id)) if name != id => format!("{name} ({id})"),
                (Some(name), _) => name,
                (_, Some(id)) => id,
                _ => "(unnamed repository)".into(),
            };
            if let Some((index, _)) = setting {
                label.push_str(&format!(" [repo list #{}]", index + 1));
            }
            label
        })
        .sorted()
        .collect()
}

/// Display ordinary metadata, but omit URL-like contents that might contain
/// credentials or private paths. This is not a general-purpose secret scrubber:
/// repository names and IDs are arbitrary strings.
fn safe_repository_label(value: &str) -> String {
    if !value.chars().any(char::is_whitespace)
        && let Ok(url) = reqwest::Url::parse(value)
        && matches!(url.scheme(), "http" | "https")
    {
        return url.origin().ascii_serialization();
    }

    // Embedded URLs, schemeless addresses, or copied query parameters may
    // contain credentials. Prefer an opaque label to trying to guess where a
    // URL ends in arbitrary text; the repository number still identifies it.
    if value.contains("://")
        || value.contains("//")
        || (value.contains('?') && value.contains('='))
        || (value.contains('@') && value.contains(':'))
        || value.split_whitespace().any(|part| {
            part.contains('/')
                && (part.contains('.')
                    || part.contains('?')
                    || part.contains('#')
                    || part.contains('@')
                    || part.starts_with("localhost"))
        })
    {
        return "(URL-like metadata omitted)".into();
    }

    let mut label = String::new();
    for c in value.chars() {
        if c.is_control()
            || matches!(c, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{206f}')
        {
            label.extend(c.escape_default());
        } else {
            label.push(c);
        }
    }
    label
}

/// Show project information
#[derive(Parser)]
#[command(author, version)]
pub struct Package {
    #[arg()]
    package: String,
    #[command(flatten)]
    env_args: super::EnvArgs,

    /// Output json format
    #[arg(long = "json-format")]
    json_format: Option<NonZeroU32>,
}

impl Package {
    pub async fn run(self) {
        let client = crate::create_client(self.env_args.offline);
        let io = DefaultEnvironmentIo::new_default();
        let collection = load_collection(&io, client.as_ref(), self.env_args.no_update).await;

        let format_version = match self.json_format.map(|x| x.get()).unwrap_or_default() {
            0 => {
                eprintln!("warning: no --json-format is specified! using lastest version 1");
                1
            }
            supported @ 1..=1 => supported,
            unsupported => exit_with!("unsupported json version: {unsupported}"),
        };

        debug_assert_eq!(format_version, 1);

        let versions: Vec<_> = collection
            .find_packages(&self.package)
            .map(|x| PackageVersionInfo {
                version: x.version(),
                // since 1.5.0
                is_yanked: x.is_yanked(),
            })
            .collect();

        #[derive(Serialize)]
        struct PackageInfo<'a> {
            versions: &'a [PackageVersionInfo<'a>],
        }

        #[derive(Serialize)]
        struct PackageVersionInfo<'a> {
            version: &'a Version,
            is_yanked: bool,
        }

        let package_info = PackageInfo {
            versions: versions.as_slice(),
        };

        println!("{}", serde_json::to_string(&package_info).unwrap());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn repository(id: &str, version: &str) -> LocalCachedRepository {
        serde_json::from_value(json!({
            "repo": {
                "id": id,
                "packages": {
                    "com.example.test": {"versions": {
                        (version): {"name": "com.example.test", "version": version}
                    }}
                }
            },
            "headers": {"Authorization": "secret"},
        }))
        .unwrap()
    }

    #[test]
    fn lists_all_cached_repositories_with_the_exact_locked_version() {
        let repos = [
            repository("mirror", "1.0.0+win"),
            repository("other-build", "1.0.0+mac"),
            repository("newer", "1.1.0"),
            repository("first", "1.0.0+win"),
        ];
        let version = "1.0.0+win".parse().unwrap();
        assert_eq!(
            candidate_repositories(
                repos.iter().map(|r| (Path::new(""), r)),
                &[],
                "com.example.test",
                &version
            ),
            ["first", "mirror"]
        );
        assert!(
            candidate_repositories(
                repos.iter().map(|r| (Path::new(""), r)),
                &[],
                "unknown",
                &version
            )
            .is_empty()
        );
    }

    #[test]
    fn does_not_display_private_urls_or_authentication_headers() {
        let repo = repository(
            "https://user:secret@example.com/private?token=secret",
            "1.0.0",
        );
        assert_eq!(
            candidate_repositories(
                [(Path::new(""), &repo)].into_iter(),
                &[],
                "com.example.test",
                &"1.0.0".parse().unwrap()
            ),
            ["https://example.com"]
        );
    }

    #[test]
    fn ordinary_names_keep_punctuation_and_unicode() {
        for value in [
            "Team: SDK",
            "com.example:unity",
            "lilToon: Shaders",
            "anatawa12's VPM Repository",
            "ぱすかる　の倉庫",
        ] {
            assert_eq!(safe_repository_label(value), value);
        }
        assert_eq!(
            safe_repository_label("one\n\u{1b}\u{202e}two"),
            "one\\n\\u{1b}\\u{202e}two"
        );
    }

    #[test]
    fn embedded_and_schemeless_urls_are_omitted() {
        for value in [
            "Booth (https://u:PASSWORD@d.example/vpm?token=TOPSECRET)",
            "e.example/vpm/index.json?token=TOPSECRET",
            "packages.invalid/private/SECRET",
            "ssh://user:PASSWORD@example.invalid/path",
        ] {
            assert_eq!(safe_repository_label(value), "(URL-like metadata omitted)");
        }
    }

    #[test]
    fn local_copy_uses_configured_name_and_exact_cache_path() {
        let repo: LocalCachedRepository = serde_json::from_value(json!({
            "repo": {"url": "https://packages.invalid/team", "name": "Snapshot",
                "packages": {"com.example.test": {"versions": {
                    "1.0.0": {"name": "com.example.test", "version": "1.0.0"}
                }}}
            }
        }))
        .unwrap();
        let configured = [
            UserRepoSetting::new(
                Path::new("remote.json").into(),
                Some("Remote".into()),
                repo.url().cloned(),
                None,
            ),
            UserRepoSetting::new(
                Path::new("local.json").into(),
                Some("Local Copy".into()),
                None,
                None,
            ),
        ];
        assert_eq!(
            candidate_repositories(
                [(Path::new("local.json"), &repo)].into_iter(),
                &configured,
                "com.example.test",
                &"1.0.0".parse().unwrap()
            ),
            ["Local Copy (https://packages.invalid) [repo list #2]"]
        );
    }
}
