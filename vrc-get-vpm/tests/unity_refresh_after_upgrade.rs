/*
 * Copyright (c) 2026 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

//! Tests with a real Unity Editor on Windows.
//!
//! Run with `VRC_GET_TEST_UNITY` set to the path of `Unity.exe`:
//! `cargo test -p vrc-get-vpm --test unity_refresh_after_upgrade -- --ignored`

#![cfg(windows)]

use common::*;
use std::io;
use std::io::Write;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use vrc_get_vpm::io::{DefaultProjectIo, IoTrait};
use vrc_get_vpm::unity_project::AddPackageOperation;
use vrc_get_vpm::version::Version;
use vrc_get_vpm::{AbortCheck, PackageInfo, PackageInstaller, PackageManifest, UnityProject};

mod common;

const PACKAGE: &str = "com.anatawa12.vrc-get-test.native-dll";
const MARKERS: &str = "vrc-get-test";

/// Upgrading a package whose native DLL is loaded by Unity must not make the next
/// AssetDatabase.Refresh wait forever on Windows.
#[test]
#[ignore = "requires Unity Editor; set VRC_GET_TEST_UNITY to the path of Unity.exe"]
fn refresh_after_upgrading_package_with_loaded_native_dll() {
    let unity = std::env::var_os("VRC_GET_TEST_UNITY")
        .expect("set VRC_GET_TEST_UNITY to the path of Unity.exe");
    let project_path = get_temp_path("unity_projects");
    prepare_project(&project_path).unwrap();

    let mut unity = KillOnDrop(
        Command::new(unity)
            .arg("-batchmode")
            .arg("-projectPath")
            .arg(&project_path)
            .arg("-logFile")
            .arg(project_path.join("unity.log"))
            .spawn()
            .unwrap(),
    );

    let markers = project_path.join(MARKERS);
    wait_for(
        &mut unity,
        &markers.join("loaded-1.0.0"),
        Duration::from_secs(600),
    );

    block_on(async {
        let mut project = UnityProject::load(DefaultProjectIo::new(project_path.clone().into()))
            .await
            .unwrap();
        let new_package = PackageManifest::new(PACKAGE, Version::new(1, 1, 0));
        let collection = PackageCollectionBuilder::new().add(new_package).build();
        let package = collection.get_package(PACKAGE, Version::new(1, 1, 0));
        let changes = project
            .add_package_request(
                &collection,
                &[package],
                AddPackageOperation::UpgradeLocked,
                false,
            )
            .await
            .unwrap();
        project
            .apply_pending_changes(&TestPackageInstaller, changes)
            .await
            .unwrap();
    });

    // without a locked file, the old folder is removed and Refresh never hangs,
    // so the test would pass without testing anything.
    let locked_dll = format!("remove/{PACKAGE}/Plugins/x86_64/vrcgettestnative.dll");
    let dll_left = (project_path.join("Temp/vrc-get").read_dir())
        .is_ok_and(|mut x| x.any(|e| e.unwrap().path().join(&locked_dll).exists()));
    assert!(dll_left, "the native DLL was not locked by Unity");

    std::fs::write(markers.join("refresh"), "").unwrap();
    wait_for(
        &mut unity,
        &markers.join("refreshed"),
        Duration::from_secs(120),
    );
}

fn prepare_project(project_path: &Path) -> io::Result<()> {
    match std::fs::remove_dir_all(project_path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        r => r?,
    }

    // ProjectVersion.txt is not written so that Unity of any version opens the project without asking
    std::fs::create_dir_all(project_path.join("Assets"))?;
    std::fs::create_dir_all(project_path.join("Packages"))?;
    std::fs::create_dir_all(project_path.join(MARKERS))?;
    std::fs::write(
        project_path.join("Packages/manifest.json"),
        r#"{"dependencies":{}}"#,
    )?;
    std::fs::write(
        project_path.join("Packages/vpm-manifest.json"),
        format!(
            r#"{{"dependencies":{{"{PACKAGE}":{{"version":"1.0.0"}}}},"locked":{{"{PACKAGE}":{{"version":"1.0.0","dependencies":{{}}}}}}}}"#
        ),
    )?;

    for (path, content) in package_files("1.0.0")? {
        let path = project_path.join("Packages").join(PACKAGE).join(path);
        std::fs::create_dir_all(path.parent().unwrap())?;
        std::fs::write(path, content)?;
    }

    Ok(())
}

fn package_files(version: &str) -> io::Result<Vec<(&'static str, Vec<u8>)>> {
    let package_json = format!(
        r#"{{"name":"{PACKAGE}","version":"{version}","displayName":"vrc-get test native DLL"}}"#
    );
    let asmdef = r#"{"name":"VrcGetTest.NativeDll.Editor","includePlatforms":["Editor"]}"#;
    let script = format!(
        r#"using System.IO;
using System.Runtime.InteropServices;
using UnityEditor;

[InitializeOnLoad]
static class VrcGetTestNativeDll
{{
    [DllImport("vrcgettestnative")]
    static extern uint vrc_get_test_native();

    static VrcGetTestNativeDll()
    {{
        vrc_get_test_native();
        File.WriteAllText("{MARKERS}/loaded-{version}", "");
        EditorApplication.update += Update;
    }}

    static void Update()
    {{
        if (!File.Exists("{MARKERS}/refresh")) return;
        File.Delete("{MARKERS}/refresh");
        AssetDatabase.Refresh();
        File.WriteAllText("{MARKERS}/refreshed", "");
    }}
}}
"#
    );
    let dll = native_dll()?;

    Ok(vec![
        ("package.json", package_json.into_bytes()),
        ("Editor/VrcGetTest.NativeDll.Editor.asmdef", asmdef.into()),
        ("Editor/VrcGetTestNativeDll.cs", script.into_bytes()),
        ("Plugins/x86_64/vrcgettestnative.dll", dll),
    ])
}

fn native_dll() -> io::Result<Vec<u8>> {
    static DLL: OnceLock<Vec<u8>> = OnceLock::new();
    if let Some(dll) = DLL.get() {
        return Ok(dll.clone());
    }

    // rustc also writes .lib and .pdb next to the DLL, so we build it in its own directory
    let out_dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("vrc-get-test-native-dll");
    std::fs::create_dir_all(&out_dir)?;
    let out = out_dir.join("vrcgettestnative.dll");
    let mut rustc = Command::new("rustc")
        .args(["--crate-type", "cdylib", "--edition", "2024", "-o"])
        .arg(&out)
        .arg("-")
        .stdin(Stdio::piped())
        .spawn()?;
    rustc.stdin.take().unwrap().write_all(
        br#"#[unsafe(no_mangle)]
pub extern "C" fn vrc_get_test_native() -> u32 {
    42
}
"#,
    )?;
    let status = rustc.wait()?;
    if !status.success() {
        return Err(io::Error::other(format!("rustc exited with {status}")));
    }

    Ok(DLL.get_or_init(|| std::fs::read(out).unwrap()).clone())
}

struct TestPackageInstaller;

impl PackageInstaller for TestPackageInstaller {
    async fn install_package(
        &self,
        io: &DefaultProjectIo,
        package: PackageInfo<'_>,
        dest_dir: &Path,
        _: &AbortCheck,
    ) -> io::Result<()> {
        for (path, content) in package_files(&package.version().to_string())? {
            let path = dest_dir.join(path);
            io.create_dir_all(path.parent().unwrap()).await?;
            io.write(&path, &content).await?;
        }
        Ok(())
    }
}

#[track_caller]
fn wait_for(unity: &mut KillOnDrop, path: &Path, timeout: Duration) {
    let start = Instant::now();
    while !path.exists() {
        if let Some(status) = unity.0.try_wait().unwrap() {
            panic!(
                "Unity exited with {status} before creating {}",
                path.display()
            );
        }
        if start.elapsed() > timeout {
            panic!("timed out waiting for {}", path.display());
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

struct KillOnDrop(Child);

impl Drop for KillOnDrop {
    fn drop(&mut self) {
        self.0.kill().ok();
        self.0.wait().ok();
    }
}
