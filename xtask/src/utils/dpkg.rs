/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

use std::collections::HashMap;
use std::ffi::OsStr;
use std::io;
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

pub fn dpkg_available() -> bool {
    Command::new("dpkg-query")
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|x| x.success())
}

pub fn dpkg_architecture() -> io::Result<&'static str> {
    static STORAGE: OnceLock<String> = OnceLock::new();
    if let Some(got) = STORAGE.get() {
        return Ok(got);
    }
    let output = Command::new("dpkg")
        .arg("--print-architecture")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()?;
    if !output.status.success() {
        return Err(io::Error::other(format!(
            "dpkg architecture exited with {}:\n{}",
            output.status,
            String::from_utf8_lossy(&output.stdout)
        )));
    }
    let mut data = String::from_utf8(output.stdout)
        .map_err(|x| io::Error::new(io::ErrorKind::InvalidData, x))?;
    data.truncate(data.trim_end().len());
    STORAGE.set(data).ok();
    Ok(STORAGE.get().unwrap())
}

#[derive(Debug, Clone)]
pub struct InstalledPackage {
    pub package: String,
    pub architecture: String,
    pub multi_arch: String,
    /// `Pre-Depends` and `Depends` as `depends[and][or]`
    pub depends: Vec<Vec<Dependency>>,
}

impl InstalledPackage {
    pub fn name(&self) -> String {
        format!("{}:{}", self.package, self.architecture)
    }
}

#[derive(Debug, Clone)]
pub struct Dependency {
    pub package: String,
    /// `any` or an architecture name
    pub arch_qualifier: Option<String>,
}

/// Returns the installed packages matching `packages`.
/// A name without architecture matches the package of every installed architecture,
/// and a name that matches no installed package is skipped.
pub fn dpkg_query_show(
    packages: impl IntoIterator<Item = impl AsRef<OsStr>>,
) -> io::Result<Vec<InstalledPackage>> {
    let mut packages = packages.into_iter().peekable();
    // dpkg-query shows every package without any name
    if packages.peek().is_none() {
        return Ok(vec![]);
    }
    let mut child = Command::new("dpkg-query")
        .arg("--show")
        .arg("--showformat=${db:Status-Status}\\t${Package}\\t${Architecture}\\t${Multi-Arch}\\t${Pre-Depends}\\t${Depends}\\n")
        .arg("--")
        .args(packages)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env("LC_ALL", "C")
        .spawn()?;

    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let mut line_buf = String::new();

    let mut result = Vec::new();

    while reader.read_line(&mut line_buf)? != 0 {
        let line = line_buf.trim_end_matches(['\r', '\n']);
        let mut fields = line.split('\t');
        let (
            Some(status),
            Some(package),
            Some(architecture),
            Some(multi_arch),
            Some(pre_depends),
            Some(depends),
            None,
        ) = (
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
        )
        else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("unexpected dpkg-query --show line '{line}'"),
            ));
        };
        if status == "installed" {
            result.push(InstalledPackage {
                package: package.to_owned(),
                architecture: architecture.to_owned(),
                multi_arch: multi_arch.to_owned(),
                depends: (pre_depends.split(',').chain(depends.split(',')))
                    .filter(|x| !x.trim().is_empty())
                    .map(parse_or_dependency)
                    .collect(),
            });
        }

        line_buf.clear();
    }

    let output = child.wait_with_output()?;

    // 1 means some of the packages are not found
    if !matches!(output.status.code(), Some(0 | 1)) {
        return Err(io::Error::other(format!(
            "dpkg-query --show returned non-zero status code: {}\n{}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        )));
    }

    Ok(result)
}

/// parses `a (>= 1) | b:any`
fn parse_or_dependency(or_dependency: &str) -> Vec<Dependency> {
    (or_dependency.split('|'))
        .map(|dependency| {
            let name = dependency.trim();
            let name = name.split_once([' ', '(']).map_or(name, |(name, _)| name);
            let (package, arch_qualifier) = match name.split_once(':') {
                Some((package, qualifier)) => (package, Some(qualifier.to_owned())),
                None => (name, None),
            };
            Dependency {
                package: package.to_owned(),
                arch_qualifier,
            }
        })
        .collect()
}

#[derive(Debug)]
pub struct PackageInfo {
    pub package_name: String,
    pub architecture: Option<String>,
}

pub fn dpkg_query_search(
    files: impl IntoIterator<Item = impl AsRef<OsStr>>,
) -> io::Result<HashMap<String, Vec<PackageInfo>>> {
    let mut child = Command::new("dpkg-query")
        .arg("--search")
        .arg("--")
        .args(files)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .stdin(Stdio::null())
        .env("LC_ALL", "C")
        .spawn()?;

    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let mut line_buf = String::new();

    let mut result = HashMap::new();

    while reader.read_line(&mut line_buf)? != 0 {
        let line = line_buf.trim_end_matches(['\r', '\n']);
        let Some((packages, path)) = line.split_once(": ") else {
            return Err(io::Error::other("dpkg-query output does not include ': '"));
        };

        result.insert(
            path.to_string(),
            packages
                .split(", ")
                .map(|package| {
                    if let Some((pkg, arch)) = package.rsplit_once(':') {
                        PackageInfo {
                            package_name: pkg.to_owned(),
                            architecture: Some(arch.to_owned()),
                        }
                    } else {
                        PackageInfo {
                            package_name: package.to_string(),
                            architecture: None,
                        }
                    }
                })
                .collect::<Vec<_>>(),
        );

        line_buf.clear();
    }

    let output = child.wait_with_output()?;

    if !matches!(output.status.code(), Some(0 | 1)) {
        return Err(io::Error::other(format!(
            "dpkg-query --search returned non-zero status code: {}\n{}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        )));
    }

    Ok(result)
}

pub fn dpkg_query_list_files(
    packages: impl IntoIterator<Item = impl AsRef<OsStr>>,
) -> io::Result<Vec<String>> {
    // dpkg-query --listfiles --

    let mut child = Command::new("dpkg-query")
        .arg("--listfiles")
        .arg("--")
        .args(packages)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .stdin(Stdio::null())
        .env("LC_ALL", "C")
        .spawn()?;

    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let mut line_buf = String::new();

    let mut result = Vec::new();

    while reader.read_line(&mut line_buf)? != 0 {
        let line = line_buf.trim_end_matches(['\r', '\n']);
        result.push(line.to_string());

        line_buf.clear();
    }

    let output = child.wait_with_output()?;

    if !output.status.success() {
        return Err(io::Error::other(format!(
            "dpkg-query --listfiles returned non-zero status code: {}\n{}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        )));
    }

    Ok(result)
}
