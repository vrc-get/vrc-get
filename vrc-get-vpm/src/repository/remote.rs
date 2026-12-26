/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

use crate::PackageManifest;
use crate::traits::HttpClient;
use crate::utils::{deserialize_json, deserialize_json_slice};
use crate::version::{StrictEqVersion, Version};
use crate::{VersionSelector, io};
use futures::prelude::*;
use indexmap::IndexMap;
use serde::de::{DeserializeSeed, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};
use std::pin::pin;
use std::str::FromStr;
use url::Url;

type JsonMap = Map<String, Value>;

#[derive(Debug, Clone)]
pub struct RemoteRepository {
    actual: JsonMap,
    parsed: ParsedRepository,
}

#[derive(Deserialize, Debug, Clone)]
struct ParsedRepository {
    #[serde(default)]
    name: Option<Box<str>>,
    #[serde(default)]
    url: Option<Url>,
    #[serde(default)]
    id: Option<Box<str>>,
    #[serde(default)]
    #[serde(deserialize_with = "deserialize_packages")]
    packages: IndexMap<Box<str>, RemotePackages>,
}

impl RemoteRepository {
    pub fn parse(cache: JsonMap) -> io::Result<Self> {
        Ok(Self {
            parsed: deserialize_json(Value::Object(cache.clone()))?,
            actual: cache,
        })
    }

    pub async fn download(
        client: &impl HttpClient,
        url: &Url,
        headers: &IndexMap<Box<str>, Box<str>>,
    ) -> io::Result<(RemoteRepository, Option<Box<str>>)> {
        match Self::download_with_etag(client, url, headers, None).await {
            Ok(None) => unreachable!("downloading without etag should must return Ok(Some)"),
            Ok(Some(repo_and_etag)) => Ok(repo_and_etag),
            Err(err) => Err(err),
        }
    }

    pub async fn download_with_etag(
        client: &impl HttpClient,
        url: &Url,
        headers: &IndexMap<Box<str>, Box<str>>,
        current_etag: Option<&str>,
    ) -> io::Result<Option<(RemoteRepository, Option<Box<str>>)>> {
        let Some((stream, etag)) = client.get_with_etag(url, headers, current_etag).await? else {
            return Ok(None);
        };

        let mut bytes = Vec::new();
        pin!(stream).read_to_end(&mut bytes).await?;

        let no_bom = bytes
            .strip_prefix(b"\xEF\xBB\xBF")
            .unwrap_or(bytes.as_ref());
        let json = deserialize_json_slice(no_bom)?;

        let mut repo = RemoteRepository::parse(json)?;
        repo.set_url_if_none(|| url.clone());
        Ok(Some((repo, etag)))
    }

    pub(crate) fn set_id_if_none(&mut self, f: impl FnOnce() -> Box<str>) {
        if self.parsed.id.is_none() {
            let id = f();
            self.parsed.id = Some(id.clone());
            self.actual
                .insert("id".to_owned(), Value::String(id.into()));
        }
    }

    pub(crate) fn set_url_if_none(&mut self, f: impl FnOnce() -> Url) {
        if self.parsed.url.is_none() {
            let url = f();
            self.parsed.url = Some(url.clone());
            self.actual
                .insert("url".to_owned(), Value::String(url.to_string()));
        }
        if self.parsed.id.is_none() {
            let url = self.parsed.url.as_ref().unwrap().as_str().into();
            self.set_id_if_none(move || url);
        }
    }

    pub fn url(&self) -> Option<&Url> {
        self.parsed.url.as_ref()
    }

    pub(crate) fn set_url(&mut self, url: Url) {
        self.parsed.url = Some(url);
    }

    pub fn id(&self) -> Option<&str> {
        self.parsed.id.as_deref()
    }

    pub fn name(&self) -> Option<&str> {
        self.parsed.name.as_deref()
    }

    pub fn get_versions_of(
        &self,
        package: &str,
    ) -> impl Iterator<Item = &'_ PackageManifest> + use<'_> {
        self.parsed
            .packages
            .get(package)
            .map(RemotePackages::all_versions)
            .into_iter()
            .flatten()
    }

    pub fn get_package(&self, package: &str) -> Option<&RemotePackages> {
        self.parsed.packages.get(package)
    }

    pub fn get_packages(&self) -> impl Iterator<Item = &'_ RemotePackages> {
        self.parsed.packages.values()
    }

    /// Check whether the index contains a valid manifest for this exact version,
    /// including build metadata. Unlike dependencies, this membership query
    /// distinguishes versions differing only in build metadata.
    pub fn contains_exact_version(&self, name: &str, version: &Version) -> bool {
        self.parsed
            .packages
            .get(name)
            .is_some_and(|packages| packages.exact_versions.contains(&version.to_string()))
    }

    pub fn get_package_version(&self, name: &str, version: &Version) -> Option<&PackageManifest> {
        self.parsed.packages.get(name)?.versions.get(version)
    }
}

impl Serialize for RemoteRepository {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        self.actual.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for RemoteRepository {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        use serde::de::Error;
        let map = JsonMap::deserialize(deserializer)?;
        Self::parse(map).map_err(Error::custom)
    }
}

fn deserialize_packages<'de, D>(
    deserializer: D,
) -> Result<IndexMap<Box<str>, RemotePackages>, D::Error>
where
    D: Deserializer<'de>,
{
    struct VisitorImpl;

    impl<'de> Visitor<'de> for VisitorImpl {
        type Value = IndexMap<Box<str>, RemotePackages>;

        fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
            formatter.write_str("a map of package names to package versions")
        }

        fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
        where
            A: serde::de::MapAccess<'de>,
        {
            let mut packages = IndexMap::new();
            while let Some(name) = map.next_key::<Box<str>>()? {
                let versions = map.next_value_seed(PackageNameToRemotePackages(&name))?;
                packages.insert(name, versions);
            }
            Ok(packages)
        }
    }

    deserializer.deserialize_map(VisitorImpl)
}

#[derive(Debug, Clone, Default)]
pub struct RemotePackages {
    versions: HashMap<Version, PackageManifest>,
    // Preserve exact membership without changing Version's precedence-based
    // Eq/Hash or the existing package selection semantics.
    exact_versions: HashSet<String>,
}

impl RemotePackages {
    pub fn all_versions(&self) -> impl Iterator<Item = &PackageManifest> {
        self.versions.values()
    }

    pub fn get_latest_may_yanked(&self, selector: VersionSelector) -> Option<&PackageManifest> {
        self.get_latest(selector).or_else(|| {
            self.versions
                .values()
                .filter(|json| selector.satisfies(json))
                .max_by_key(|json| json.version())
        })
    }

    pub fn get_latest(&self, selector: VersionSelector) -> Option<&PackageManifest> {
        if let Some(version) = selector.as_specific() {
            return self.versions.get(version);
        }

        self.versions
            .values()
            .filter(|json| selector.satisfies(json))
            .clone()
            .filter(|json| !json.is_yanked())
            .max_by_key(|json| json.version())
    }

    pub fn get_version(&self, version: &Version) -> Option<&PackageManifest> {
        self.versions.get(version)
    }
}

struct PackageNameToRemotePackages<'a>(&'a str);

impl<'de> DeserializeSeed<'de> for PackageNameToRemotePackages<'_> {
    type Value = RemotePackages;

    fn deserialize<D>(self, deserializer: D) -> Result<Self::Value, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct VisitorImpl<'a>(&'a str);

        impl<'de> Visitor<'de> for VisitorImpl<'_> {
            type Value = RemotePackages;

            fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
                formatter.write_str("a map of package versions")
            }

            fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
            where
                A: serde::de::MapAccess<'de>,
            {
                let mut packages = RemotePackages::default();
                while let Some(key) = map.next_key::<&'de str>()? {
                    if key == "versions" {
                        packages = map.next_value_seed(PackageNameToVersions(self.0))?;
                    }
                }
                Ok(packages)
            }
        }

        deserializer.deserialize_struct("RemotePackages", &["versions"], VisitorImpl(self.0))
    }
}

struct PackageNameToVersions<'a>(&'a str);

impl<'de> DeserializeSeed<'de> for PackageNameToVersions<'_> {
    type Value = RemotePackages;

    fn deserialize<D>(self, deserializer: D) -> Result<Self::Value, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct VisitorImpl<'a>(&'a str);

        impl<'de> Visitor<'de> for VisitorImpl<'_> {
            type Value = RemotePackages;

            fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
                formatter.write_str("a map of versions to package manifests")
            }

            fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
            where
                A: serde::de::MapAccess<'de>,
            {
                let mut packages = RemotePackages::default();
                while let Some(version) = map.next_key::<String>()? {
                    match Version::from_str(&version) {
                        Ok(version) => {
                            let manifest =
                                map.next_value_seed(ErrorProofManifest(self.0, &version))?;
                            if let Some(manifest) = manifest {
                                if StrictEqVersion(&version) == StrictEqVersion(manifest.version())
                                    && manifest.name() == self.0
                                {
                                    packages.exact_versions.insert(version.to_string());
                                }
                                packages.versions.insert(version, manifest);
                            }
                        }
                        Err(e) => {
                            log::warn!("Error parsing package version for {}: {e}", self.0);
                            map.next_value::<serde::de::IgnoredAny>()?;
                        }
                    }
                }
                Ok(packages)
            }
        }

        deserializer.deserialize_map(VisitorImpl(self.0))
    }
}

struct ErrorProofManifest<'a>(&'a str, &'a Version);

impl<'de> DeserializeSeed<'de> for ErrorProofManifest<'_> {
    type Value = Option<PackageManifest>;

    fn deserialize<D>(self, deserializer: D) -> Result<Self::Value, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = serde_value::Value::deserialize(deserializer)?;
        match PackageManifest::deserialize(value) {
            Ok(manifest) => Ok(Some(manifest)),
            Err(err) => {
                log::warn!(
                    "Error deserializing package manifest for {}@{}: {err}",
                    self.0,
                    self.1,
                );
                Ok(None)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn exact_version_membership_preserves_all_builds_without_affecting_selection() {
        for versions in [
            ["1.0.0+win", "1.0.0", "1.0.0+mac"],
            ["1.0.0+mac", "1.0.0", "1.0.0+win"],
        ] {
            let entries: JsonMap = versions
                .iter()
                .map(|v| (v.to_string(), json!({"name": "com.test.pkg", "version": v})))
                .collect();
            let repo: RemoteRepository = serde_json::from_value(json!({
                "packages": {"com.test.pkg": {"versions": entries}}
            }))
            .unwrap();
            for version in versions {
                assert!(repo.contains_exact_version("com.test.pkg", &version.parse().unwrap()));
            }
            assert!(!repo.contains_exact_version("com.test.pkg", &"1.0.0+other".parse().unwrap()));
            let selected = repo
                .get_package_version("com.test.pkg", &"1.0.0".parse().unwrap())
                .unwrap();
            assert_eq!(selected.version().to_string(), versions[2]);
            assert_eq!(repo.get_versions_of("com.test.pkg").count(), 1);
        }
    }

    #[test]
    fn exact_membership_excludes_invalid_or_inconsistent_manifests() {
        let repo: RemoteRepository = serde_json::from_value(json!({
            "packages": {"com.test.pkg": {"versions": {
                "1.0.0+win": {"name": "com.test.pkg", "version": "1.0.0+mac"},
                "2.0.0": {"name": "com.test.other", "version": "2.0.0"},
                "3.0.0": {"name": "com.test.pkg", "version": "invalid"}
            }}}
        }))
        .unwrap();
        for v in ["1.0.0+win", "1.0.0+mac", "2.0.0", "3.0.0"] {
            assert!(!repo.contains_exact_version("com.test.pkg", &v.parse().unwrap()));
        }
    }
}
