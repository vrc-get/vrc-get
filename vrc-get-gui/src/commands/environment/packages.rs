/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

use crate::commands::async_command::{AsyncCallResult, With, async_command};
use crate::commands::prelude::*;
use futures::future::try_join_all;
use indexmap::IndexMap;
use itertools::Itertools;
use log::info;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use tauri::{AppHandle, Manager, State, Window};
use tauri_plugin_dialog::DialogExt;
use tokio::fs::write;
use url::Url;
use vrc_get_vpm::environment::{
    AddUserPackageResult, Settings, UserPackageCollection, add_remote_repo, clear_package_cache,
};
use vrc_get_vpm::io::{DefaultEnvironmentIo, IoTrait};
use vrc_get_vpm::repositories_file::{RepositoriesFile, RepositoriesFileParseResult};
use vrc_get_vpm::repository::RemoteRepository;
use vrc_get_vpm::{HttpClient, UserRepoSetting, VersionSelector};

#[tauri::command]
#[specta::specta]
pub async fn environment_refetch_packages(
    packages: State<'_, PackagesState>,
    config: State<'_, GuiConfigState>,
    settings: State<'_, SettingsState>,
    io: State<'_, DefaultEnvironmentIo>,
    http: State<'_, reqwest::Client>,
) -> Result<(), RustError> {
    packages
        .load_force(settings.inner(), io.inner(), http.inner(), &config)
        .await?;

    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn environment_packages(
    app_handle: AppHandle,
    packages: State<'_, PackagesState>,
    config: State<'_, GuiConfigState>,
    settings: State<'_, SettingsState>,
    io: State<'_, DefaultEnvironmentIo>,
    http: State<'_, reqwest::Client>,
) -> Result<Vec<TauriPackage>, RustError> {
    let packages = packages
        .load(
            settings.inner(),
            io.inner(),
            http.inner(),
            &config,
            app_handle,
        )
        .await?;

    Ok(packages
        .packages()
        .map(|value| TauriPackage::new(value))
        .collect::<Vec<_>>())
}

#[derive(Serialize, specta::Type)]
struct TauriUserRepository {
    index: usize,
    id: String,
    url: Option<String>,
    display_name: String,
}

#[derive(Serialize, specta::Type)]
pub struct TauriRepositoriesInfo {
    user_repositories: Vec<TauriUserRepository>,
    hidden_user_repositories: Vec<String>,
    hide_local_user_packages: bool,
    show_prerelease_packages: bool,
    use_official_repository: bool,
    use_curated_repository: bool,
}

#[tauri::command]
#[specta::specta]
pub async fn environment_repositories_info(
    settings: State<'_, SettingsState>,
    config: State<'_, GuiConfigState>,
    io: State<'_, DefaultEnvironmentIo>,
) -> Result<TauriRepositoriesInfo, RustError> {
    let config = config.get();
    let hidden_user_repositories = config.gui_hidden_repositories.iter().cloned().collect();
    let hide_local_user_packages = config.hide_local_user_packages;
    drop(config);

    let settings = settings.load(io.inner()).await?;
    let use_official_repository = !settings.ignore_official_repository();
    let use_curated_repository = !settings.ignore_curated_repository();
    let user_repositories = settings
        .get_user_repos()
        .iter()
        .enumerate()
        .filter(|(_, repo)| repo.id().is_some() || repo.url().is_some())
        .map(|(index, x)| {
            let id = x.id().or(x.url().map(Url::as_str)).unwrap();
            TauriUserRepository {
                index,
                id: id.to_string(),
                url: x.url().map(|x| x.to_string()),
                display_name: x.name().unwrap_or(id).to_string(),
            }
        })
        .collect();
    let show_prerelease_packages = settings.show_prerelease_packages();

    Ok(TauriRepositoriesInfo {
        user_repositories,
        hidden_user_repositories,
        hide_local_user_packages,
        show_prerelease_packages,
        use_official_repository,
        use_curated_repository,
    })
}

#[tauri::command]
#[specta::specta]
pub async fn environment_hide_repository(
    config: State<'_, GuiConfigState>,
    repository: String,
) -> Result<(), RustError> {
    let mut config = config.load_mut().await?;
    config.gui_hidden_repositories.insert(repository);
    config.save().await?;
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn environment_show_repository(
    config: State<'_, GuiConfigState>,
    packages: State<'_, PackagesState>,
    repository: String,
) -> Result<(), RustError> {
    let mut config = config.load_mut().await?;
    config.gui_hidden_repositories.shift_remove(&repository);
    config.save().await?;
    // hidden repositories may not be fetched, so we need to fetch them again
    packages.clear_cache();
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn environment_set_hide_local_user_packages(
    config: State<'_, GuiConfigState>,
    value: bool,
) -> Result<(), RustError> {
    let mut config = config.load_mut().await?;
    config.hide_local_user_packages = value;
    config.save().await?;
    Ok(())
}

#[derive(Serialize, specta::Type, Clone)]
pub struct TauriRemoteRepositoryInfo {
    display_name: String,
    id: String,
    url: String,
    packages: Vec<TauriBasePackageInfo>,
}

#[derive(Serialize, specta::Type, Clone)]
#[serde(tag = "type")]
pub enum TauriDownloadRepository {
    BadUrl,
    Duplicated {
        reason: TauriDuplicatedReason,
        // "com.vrchat.repos.official" or "com.vrchat.repos.curated" means such repository
        duplicated_name: String,
    },
    DownloadError {
        message: String,
    },
    Success {
        value: TauriRemoteRepositoryInfo,
    },
}

#[derive(Serialize, specta::Type, Clone)]
pub enum TauriDuplicatedReason {
    URLDuplicated,
    IDDuplicated,
}

#[tauri::command]
#[specta::specta]
pub async fn environment_download_repository(
    settings: State<'_, SettingsState>,
    io: State<'_, DefaultEnvironmentIo>,
    http: State<'_, reqwest::Client>,
    url: String,
    headers: IndexMap<Box<str>, Box<str>>,
) -> Result<TauriDownloadRepository, RustError> {
    let url: Url = match url.parse() {
        Err(_) => {
            return Ok(TauriDownloadRepository::BadUrl);
        }
        Ok(url) => url,
    };

    {
        let settings = settings.load(io.inner()).await?;
        let user_repo_urls = user_repo_urls(&settings);
        let user_repo_ids = user_repo_ids(&settings);

        download_one_repository(
            http.inner(),
            &url,
            &headers,
            &user_repo_urls,
            &user_repo_ids,
        )
        .await
    }
}

fn user_repo_urls(settings: &Settings) -> HashMap<String, String> {
    let mut user_repo_urls = settings
        .get_user_repos()
        .iter()
        .flat_map(|x| {
            x.url().map(|u| {
                (
                    u.to_string(),
                    x.name().or(x.id()).unwrap_or(u.as_str()).to_string(),
                )
            })
        })
        .collect::<HashMap<String, String>>();

    if !settings.ignore_curated_repository() {
        // should we check more urls?
        user_repo_urls.insert(
            "https://packages.vrchat.com/curated?download".to_owned(),
            "com.vrchat.repos.official".to_string(),
        );
    }

    if !settings.ignore_official_repository() {
        user_repo_urls.insert(
            "https://packages.vrchat.com/official?download".to_owned(),
            "com.vrchat.repos.curated".to_string(),
        );
    }

    user_repo_urls
}

fn user_repo_ids(settings: &Settings) -> HashMap<String, String> {
    let mut user_repo_ids = settings
        .get_user_repos()
        .iter()
        .flat_map(|x| {
            x.id()
                .map(|i| (i.to_string(), x.name().unwrap_or(i).to_string()))
        })
        .collect::<HashMap<String, String>>();

    if !settings.ignore_curated_repository() {
        user_repo_ids.insert(
            "com.vrchat.repos.curated".to_owned(),
            "com.vrchat.repos.curated".to_string(),
        );
    }

    if !settings.ignore_official_repository() {
        user_repo_ids.insert(
            "com.vrchat.repos.official".to_owned(),
            "com.vrchat.repos.official".to_string(),
        );
    }

    user_repo_ids
}

async fn download_one_repository(
    client: &impl HttpClient,
    repository_url: &Url,
    headers: &IndexMap<Box<str>, Box<str>>,
    user_repo_urls: &HashMap<String, String>,
    user_repo_ids: &HashMap<String, String>,
) -> Result<TauriDownloadRepository, RustError> {
    if let Some(name) = user_repo_urls.get(repository_url.as_str()) {
        return Ok(TauriDownloadRepository::Duplicated {
            reason: TauriDuplicatedReason::URLDuplicated,
            duplicated_name: name.to_string(),
        });
    }

    let repo = match RemoteRepository::download(client, repository_url, headers).await {
        Ok((repo, _)) => repo,
        Err(e) => {
            return Ok(TauriDownloadRepository::DownloadError {
                message: e.to_string(),
            });
        }
    };

    let url = repo.url().unwrap_or(repository_url).as_str();
    let id = repo.id().unwrap_or(url);

    if let Some(name) = user_repo_ids.get(id) {
        return Ok(TauriDownloadRepository::Duplicated {
            reason: TauriDuplicatedReason::IDDuplicated,
            duplicated_name: name.to_string(),
        });
    }

    Ok(TauriDownloadRepository::Success {
        value: TauriRemoteRepositoryInfo {
            id: id.to_string(),
            url: url.to_string(),
            display_name: repo.name().unwrap_or(id).to_string(),
            packages: repo
                .get_packages()
                .filter_map(|x| x.get_latest(VersionSelector::latest_for(None, true)))
                .filter(|x| !x.is_yanked())
                .map(TauriBasePackageInfo::new)
                .collect(),
        },
    })
}

#[derive(Serialize, specta::Type)]
pub enum TauriAddRepositoryResult {
    BadUrl,
    Success,
}

#[tauri::command]
#[specta::specta]
pub async fn environment_add_repository(
    settings: State<'_, SettingsState>,
    packages: State<'_, PackagesState>,
    io: State<'_, DefaultEnvironmentIo>,
    http: State<'_, reqwest::Client>,
    url: String,
    headers: IndexMap<Box<str>, Box<str>>,
) -> Result<TauriAddRepositoryResult, RustError> {
    let url: Url = match url.parse() {
        Err(_) => {
            return Ok(TauriAddRepositoryResult::BadUrl);
        }
        Ok(url) => url,
    };

    let mut settings = settings.load_mut(io.inner()).await?;
    add_remote_repo(&mut settings, url, None, headers, io.inner(), http.inner()).await?;
    settings.save().await?;

    // force update repository
    packages.clear_cache();

    Ok(TauriAddRepositoryResult::Success)
}

// Verifies that the repo at `index` in the freshly-loaded settings still has
// the `expected_id` the frontend last saw. Guards against silent corruption
// from external writes to settings.json between fetch and mutation.
fn verify_repo_at_index(
    repos: &[UserRepoSetting],
    index: usize,
    expected_id: &str,
) -> Result<(), RustError> {
    let Some(repo) = repos.get(index) else {
        return Err(RustError::unrecoverable_str(format!(
            "Repository index {index} out of range (expected id {expected_id}). \
             settings.json was likely modified externally; please refresh."
        )));
    };
    let actual = repo.id().or(repo.url().map(Url::as_str));
    if actual != Some(expected_id) {
        return Err(RustError::unrecoverable_str(format!(
            "Repository at index {index} changed (expected id {expected_id}, found {actual:?}). \
             settings.json was likely modified externally; please refresh."
        )));
    }
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn environment_remove_repository(
    settings: State<'_, SettingsState>,
    packages: State<'_, PackagesState>,
    io: State<'_, DefaultEnvironmentIo>,
    index: usize,
    expected_id: String,
) -> Result<(), RustError> {
    let mut settings = settings.load_mut(io.inner()).await?;

    verify_repo_at_index(settings.get_user_repos(), index, &expected_id)?;

    let removed = settings.remove_repo_at_index(index);

    if let Some(repo) = &removed {
        io.remove_file(repo.local_path()).await.ok();
    }

    settings.save().await?;

    packages.clear_cache();

    Ok(())
}

#[derive(Serialize, specta::Type)]
#[serde(tag = "type")]
pub enum TauriImportRepositoryPickResult {
    NoFilePicked,
    ParsedRepositories(TauriParsedRepositories),
}

#[derive(Serialize, specta::Type, Clone)]
pub struct TauriParsedRepositories {
    repositories: Vec<TauriRepositoryDescriptor>,
    unparsable_lines: Vec<String>,
}

impl From<RepositoriesFileParseResult> for TauriParsedRepositories {
    fn from(result: RepositoriesFileParseResult) -> Self {
        Self {
            repositories: result
                .parsed()
                .repositories()
                .iter()
                .map(|x| TauriRepositoryDescriptor {
                    url: x.url().clone(),
                    headers: x.headers().clone(),
                })
                .collect(),
            unparsable_lines: result.unparseable_lines().to_vec(),
        }
    }
}

// workaround bug in specta::Type derive macro
type Headers = IndexMap<Box<str>, Box<str>>;

#[derive(Serialize, Deserialize, specta::Type, Clone)]
pub struct TauriRepositoryDescriptor {
    pub url: Url,
    pub headers: Headers,
}

#[derive(Deserialize, specta::Type)]
pub struct TauriUserRepositoryRef {
    pub index: usize,
    pub id: String,
}

#[tauri::command]
#[specta::specta]
pub async fn environment_reorder_repositories(
    settings: State<'_, SettingsState>,
    packages: State<'_, PackagesState>,
    io: State<'_, DefaultEnvironmentIo>,
    repos: Vec<TauriUserRepositoryRef>,
) -> Result<(), RustError> {
    let mut settings = settings.load_mut(io.inner()).await?;
    log::debug!("reorder user repositories: {} entries", repos.len());

    let user_repos = settings.get_user_repos();
    for r in &repos {
        verify_repo_at_index(user_repos, r.index, &r.id)?;
    }

    let indices: Vec<usize> = repos.into_iter().map(|r| r.index).collect();
    settings.reorder_user_repos_by_indices(&indices);
    settings.save().await?;
    packages.clear_cache();
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn environment_import_repository_pick(
    window: Window,
) -> Result<TauriImportRepositoryPickResult, RustError> {
    let builder = window.dialog().file().set_parent(&window);

    let Some(repositories_path) = builder
        .blocking_pick_file()
        .map(|x| x.into_path_buf())
        .transpose()?
    else {
        return Ok(TauriImportRepositoryPickResult::NoFilePicked);
    };

    let repositories_file = tokio::fs::read_to_string(repositories_path).await?;

    let result = RepositoriesFile::parse(&repositories_file);

    Ok(TauriImportRepositoryPickResult::ParsedRepositories(
        result.into(),
    ))
}

#[tauri::command]
#[specta::specta]
pub async fn environment_import_download_repositories(
    window: Window,
    channel: String,
    repositories: Vec<TauriRepositoryDescriptor>,
) -> Result<
    AsyncCallResult<usize, Vec<(TauriRepositoryDescriptor, TauriDownloadRepository)>>,
    RustError,
> {
    async_command(channel, window.clone(), async move {
        With::<usize>::continue_async(|ctx| async move {
            let settings = window.state::<SettingsState>();
            let io = window.state::<DefaultEnvironmentIo>();
            let settings = settings.load(io.inner()).await?;
            {
                let user_repo_urls = user_repo_urls(&settings);
                let mut user_repo_ids = user_repo_ids(&settings);
                drop(settings);

                info!("downloading {} repositories", repositories.len());

                let counter = AtomicUsize::new(0);

                let counter_ref = &counter;
                let user_repo_urls_ref = &user_repo_urls;
                let user_repo_ids_ref = &user_repo_ids;

                let http = window.state::<reqwest::Client>();
                let mut results = try_join_all(repositories.into_iter().map(|adding_repo| {
                    let ctx = ctx.clone();
                    let http = http.clone();
                    async move {
                        let downloaded = download_one_repository(
                            http.inner(),
                            &adding_repo.url,
                            &adding_repo.headers,
                            user_repo_urls_ref,
                            user_repo_ids_ref,
                        )
                        .await?;

                        info!("downloaded repository: {:?}", adding_repo.url);

                        let count = counter_ref.fetch_add(1, Ordering::Relaxed);
                        ctx.emit(count).unwrap();

                        Ok::<_, RustError>((adding_repo, downloaded))
                    }
                }))
                .await?;

                for (_, downloaded) in results.as_mut_slice() {
                    if let TauriDownloadRepository::Success { value } = &downloaded {
                        if let Some(name) = user_repo_ids.get(&value.id) {
                            info!("duplicated repository in list: {}", value.url);
                            *downloaded = TauriDownloadRepository::Duplicated {
                                reason: TauriDuplicatedReason::IDDuplicated,
                                duplicated_name: name.to_string(),
                            };
                        } else {
                            user_repo_ids.insert(value.id.to_string(), value.display_name.clone());
                        }
                    }
                }

                Ok(results)
            }
        })
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn environment_import_add_repositories(
    settings: State<'_, SettingsState>,
    packages: State<'_, PackagesState>,
    http: State<'_, reqwest::Client>,
    io: State<'_, DefaultEnvironmentIo>,
    repositories: Vec<TauriRepositoryDescriptor>,
) -> Result<(), RustError> {
    let mut settings = settings.load_mut(io.inner()).await?;
    for adding_repo in repositories {
        add_remote_repo(
            &mut settings,
            adding_repo.url,
            None,
            adding_repo.headers,
            io.inner(),
            http.inner(),
        )
        .await?;
    }
    settings.save().await?;

    // force update repository
    packages.clear_cache();

    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn environment_export_repositories(
    settings: State<'_, SettingsState>,
    io: State<'_, DefaultEnvironmentIo>,
    window: Window,
) -> Result<(), RustError> {
    let Some(path) = window
        .dialog()
        .file()
        .set_parent(&window)
        .add_filter("ALCOM Repositories", &["alcomrepositories"])
        .add_filter("Text", &["txt"])
        .set_file_name("repositories.alcomrepositories")
        .blocking_save_file()
        .map(|x| x.into_path_buf())
        .transpose()?
    else {
        return Ok(());
    };

    let repositories = settings.load(io.inner()).await?.export_repositories();

    write(path, repositories).await?;

    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn environment_clear_package_cache(
    packages: State<'_, PackagesState>,
    io: State<'_, DefaultEnvironmentIo>,
) -> Result<(), RustError> {
    clear_package_cache(io.inner()).await?;
    packages.clear_cache();

    Ok(())
}

#[derive(Serialize, specta::Type)]
pub struct TauriUserPackage {
    path: String,
    package: TauriBasePackageInfo,
}

#[tauri::command]
#[specta::specta]
pub async fn environment_get_user_packages(
    settings: State<'_, SettingsState>,
    io: State<'_, DefaultEnvironmentIo>,
) -> Result<Vec<TauriUserPackage>, RustError> {
    let settings = settings.load(io.inner()).await?;
    let packages = UserPackageCollection::load(&settings, io.inner()).await;

    Ok(packages
        .packages()
        .filter_map(|(path, json)| {
            let path = path.as_os_str().to_str()?;
            Some(TauriUserPackage {
                path: path.into(),
                package: TauriBasePackageInfo::new(json),
            })
        })
        .collect())
}

#[derive(Serialize, specta::Type)]
pub enum TauriAddUserPackageWithPickerResult {
    NoFolderSelected,
    InvalidSelection,
    AlreadyAdded,
    Successful,
}

#[tauri::command]
#[specta::specta]
pub async fn environment_add_user_package_with_picker(
    settings: State<'_, SettingsState>,
    packages: State<'_, PackagesState>,
    io: State<'_, DefaultEnvironmentIo>,
    window: Window,
) -> Result<TauriAddUserPackageWithPickerResult, RustError> {
    let Some(package_paths) = window
        .dialog()
        .file()
        .set_parent(&window)
        .blocking_pick_folders()
    else {
        return Ok(TauriAddUserPackageWithPickerResult::NoFolderSelected);
    };

    let Ok(package_paths) = package_paths
        .into_iter()
        .map(|x| x.into_path_buf().map_err(|_| ()))
        .map_ok(|x| x.into_os_string().into_string().map_err(|_| ()))
        .flatten_ok()
        .collect::<Result<Vec<_>, ()>>()
    else {
        return Ok(TauriAddUserPackageWithPickerResult::InvalidSelection);
    };

    {
        let mut settings = settings.load_mut(io.inner()).await?;
        for package_path in package_paths {
            match settings
                .add_user_package(package_path.as_ref(), io.inner())
                .await
            {
                AddUserPackageResult::Success => {}
                AddUserPackageResult::NonAbsolute => unreachable!("absolute path"),
                AddUserPackageResult::BadPackage => {
                    return Ok(TauriAddUserPackageWithPickerResult::InvalidSelection);
                }
                AddUserPackageResult::AlreadyAdded => {
                    return Ok(TauriAddUserPackageWithPickerResult::AlreadyAdded);
                }
            }
        }

        settings.save().await?;
    }

    packages.clear_cache();

    Ok(TauriAddUserPackageWithPickerResult::Successful)
}

#[tauri::command]
#[specta::specta]
pub async fn environment_remove_user_packages(
    settings: State<'_, SettingsState>,
    packages: State<'_, PackagesState>,
    io: State<'_, DefaultEnvironmentIo>,
    path: String,
) -> Result<(), RustError> {
    {
        let mut settings = settings.load_mut(io.inner()).await?;
        settings.remove_user_package(Path::new(&path));
        settings.save().await?;
    }

    packages.clear_cache();

    Ok(())
}
