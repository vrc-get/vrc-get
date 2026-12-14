/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */
use super::{BundleContext, create_tar_gz};
use crate::bundle_alcom::linux::*;
use crate::utils;
use crate::utils::command::CommandExt;
use crate::utils::elf::ElfArch;
use crate::utils::rustc::rustc_host_triple;
use crate::utils::{download_file_cached, make_executable, target_arch};
use anyhow::{Context, Result, bail};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command as ProcessCommand;
use std::{fs, io};

// appimage versions we currently used
const APPIMAGETOOL_VERSION: &str = "1.9.1";
const APPIMAGETOOL_URL: &str = "https://github.com/AppImage/appimagetool/releases/download/{{version}}/appimagetool-{{arch}}.AppImage";

fn appimage_name(ctx: &BundleContext<'_>) -> Result<String> {
    Ok(format!(
        "ALCOM_{}_{arch}.AppImage",
        ctx.version(),
        arch = target_arch(ctx.target_tuple)
    ))
}

/// Builds the AppImage and returns the path to the created file.
pub fn create_appimage(ctx: &BundleContext<'_>) -> Result<PathBuf> {
    if !ctx.is_debian_like() {
        panic!("building on non dpkg / apt based distribution not supported")
    }

    let appdir = ctx.bundle_dir.join("appimage").join("ALCOM.AppDir");
    prepare_appdir(ctx, &appdir)?;

    let tool = ensure_appimagetool(ctx)?;
    make_executable(&tool)?;

    let name = format!(
        "ALCOM_{}_{}.AppImage",
        ctx.version(),
        target_arch(ctx.target_tuple)
    );
    let out_dir = ctx.bundle_dir.join("appimage");
    fs::create_dir_all(&out_dir)?;
    let out_path = out_dir.join(&name);

    // appimagetool requires ARCH to be set for non-native builds.

    ProcessCommand::new(&tool)
        .arg(&appdir)
        .arg(&out_path)
        .env("ARCH", target_arch(ctx.target_tuple))
        // Avoid FUSE requirement when running appimagetool (which is itself an AppImage)
        // in environments where FUSE is not available (e.g. GitHub Actions).
        .env("APPIMAGE_EXTRACT_AND_RUN", "1")
        .run_checked("creating AppImage")?;

    println!("created: {}", out_path.display());
    Ok(out_path)
}

pub fn create_appimage_tar_gz(ctx: &BundleContext<'_>) -> Result<()> {
    let appimage = ctx.bundle_dir.join("appimage").join(appimage_name(ctx)?);

    let archive_name = format!(
        "{}.tar.gz",
        appimage.file_name().and_then(|n| n.to_str()).unwrap()
    );
    let out = appimage.parent().unwrap().join(&archive_name);
    let inner_name = appimage.file_name().and_then(|n| n.to_str()).unwrap();

    create_tar_gz(&appimage, inner_name, &out)
}

/// Populate the AppDir structure.
fn prepare_appdir(ctx: &BundleContext<'_>, appdir: &Path) -> Result<()> {
    if appdir.exists() {
        fs::remove_dir_all(appdir)?;
    }

    fs::create_dir_all(appdir).context("clearing appimage root")?;

    prepare_system_libraries(ctx, appdir).context("copying system libraries")?;

    let bin_dir = appdir.join("usr/bin");
    let share_apps = appdir.join("usr/share/applications");
    let icons_dir = appdir.join("usr/share/icons/hicolor");

    fs::create_dir_all(&bin_dir)?;
    fs::create_dir_all(&share_apps)?;

    // Binary
    let bin_name = ctx.binary_name();
    let bin_dst = bin_dir.join(bin_name);
    fs::copy(ctx.binary_path(), &bin_dst).context("copying binary to AppDir")?;
    make_executable(&bin_dst)?;

    // AppRun (wrapper that executes the binary)
    let apprun_path = appdir.join("AppRun");
    fs::write(
        &apprun_path,
        fs::read_to_string(ctx.gui_dir.join("bundle/appimage/AppRun"))
            .context("reading apprun")?
            .replace("@debian_tuple@", &ctx.debian_triple()),
    )?;
    make_executable(&apprun_path)?;

    // Desktop file
    let exec = format!("usr/bin/{bin_name}");
    let desktop_content = crate::bundle_alcom::linux::render_desktop_file(ctx, &exec)?;
    let desktop_name = "alcom.desktop";
    fs::write(appdir.join(desktop_name), &desktop_content)?;
    fs::create_dir_all(&share_apps)?;
    fs::write(share_apps.join(desktop_name), &desktop_content)?;

    // Icons
    install_icons(ctx, &icons_dir)?;

    // Also copy the 128x128 icon as the top-level .DirIcon and alcom.png for appimagetool.
    let icon_128 = ctx.icon_path("128x128");
    fs::copy(&icon_128, appdir.join(".DirIcon"))?;
    fs::copy(&icon_128, appdir.join("alcom.png"))?;

    Ok(())
}

pub fn prepare_system_libraries(ctx: &BundleContext<'_>, appimage_root: &Path) -> Result<()> {
    let sysroot = Path::new("/");

    let system_packages = list_deps::collect_system_packages()?;
    let lib_names = list_deps::collect_dependency_libraries(&ctx.binary_path())?;
    let arch = ElfArch::read(&ctx.binary_path())?.context("the binary is not ELF")?;
    let file_names = (lib_names.iter())
        .map(|lib_name| ctx.find_library(lib_name, arch))
        .collect::<Vec<_>>();

    let packages = utils::dpkg::dpkg_query_search(file_names.iter().flatten().flatten())
        .context("Querying packages of dependant packages")?;
    let missing = (lib_names.iter().zip(file_names))
        .filter(|(_, paths)| {
            !paths
                .as_ref()
                .is_some_and(|x| x.iter().any(|path| packages.contains_key(path)))
        })
        .map(|(lib, _)| lib)
        .collect::<Vec<_>>();
    if !missing.is_empty() {
        bail!("{missing:?}, needed by ALCOM, are not found in installed packages");
    }

    let required_packages = list_deps::collect_dependency_packages(
        packages.values().flatten().map(|x| match &x.architecture {
            Some(arch) => format!("{}:{arch}", x.package_name),
            None => x.package_name.clone(),
        }),
        &system_packages,
        ctx.dpkg_architecture(),
    )?;
    list_deps::check_bundled_packages(&required_packages)?;

    println!("Using the following libraries as a system library:");
    for package in &system_packages {
        println!("  {}", package);
    }
    println!("Bundling the following libraries");
    for package in &required_packages {
        println!("  {}", package);
    }

    let mut files = list_deps::collect_files_to_bundle(&required_packages)?;
    if let Some(i) = files.iter().position(|x| x == "usr") {
        files[0..=i].rotate_right(1);
    }
    if let Some(i) = files.iter().position(|x| x == "usr/lib") {
        files[1..=i].rotate_right(1);
    }

    println!("Bundling the following files");
    for file in &files {
        println!("  {}", file);
    }

    for path in &files {
        let absolute = sysroot.join(path);

        let metadata = absolute
            .symlink_metadata()
            .context("reading symlink metadata")?;

        if metadata.is_symlink() {
            let link = fs::read_link(absolute).context("reading symlink")?;
            if link.is_absolute() {
                panic!("absolute symlink")
            }
            symlink(link, appimage_root.join(path)).with_context(|| format!("copying {path}"))?;
        } else if metadata.is_dir() {
            match fs::create_dir(appimage_root.join(path)) {
                Err(ref e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
                e => e,
            }
            .with_context(|| format!("copying {path}"))?;
        } else {
            fs::copy(absolute, appimage_root.join(path))
                .with_context(|| format!("copying {path}"))?;
        }
    }

    let debian_triple = ctx.debian_triple();

    // remove all enchant providers
    fs::remove_dir_all(appimage_root.join(format!("usr/lib/{debian_triple}/enchant-2")))
        .context("removing enchant providers")?;
    // remove all gstreamer plugins
    fs::remove_dir_all(appimage_root.join(format!("usr/lib/{debian_triple}/gstreamer-1.0")))
        .context("removing enchant gstreamer plugins")?;
    // remove gstreamer helpers
    fs::remove_dir_all(appimage_root.join(format!("usr/lib/{debian_triple}/gstreamer1.0")))
        .context("removing enchant gstreamer helper")?;
    fs::remove_dir_all(appimage_root.join("usr/share/lintian"))
        .context("removing enchant gstreamer helper")?;

    prepare_fallback_libraries(
        ctx,
        appimage_root,
        sysroot,
        &required_packages,
        &system_packages,
    )
    .context("copying fallback libraries")?;

    // replace '/usr/lib' with '././/lib' for webkit and enchant.
    // Those libraries do not support relocation through env variable so we replace with
    // relative path and running under appimage /usr to prevent problems
    list_deps::patch_usr_lib(
        files
            .iter()
            .map(|file| appimage_root.join(file))
            .filter(|path| path.is_file())
            .filter(|path| {
                let name = path.file_name().unwrap().as_encoded_bytes();
                name.starts_with(b"libenchant") || name.starts_with(b"libwebkit")
            }),
    )?;

    Ok(())
}

pub fn install_icons(ctx: &BundleContext<'_>, icons_base: &Path) -> Result<()> {
    for size in LINUX_ICON_RESOLUTIONS {
        let icon_dir = icons_base.join(size).join("apps");
        fs::create_dir_all(&icon_dir)?;
        fs::copy(
            ctx.icon_path(size),
            icon_dir.join(format!("{LINUX_ICON_NAME}.png")),
        )
        .with_context(|| format!("copying icon {size}.png"))?;
    }
    Ok(())
}

/// Libraries that are normally provided by the system and should not be provided by the AppImage
/// for other system libraries compatibility, but are missing entirely on some distributions.
/// Each one is copied into its own `usr/lib/<triple>fallback/<package>` directory,
/// which AppRun adds to `LD_LIBRARY_PATH` only when the host does not provide it (tested with `LD_TRACE_LOADED_OBJECTS`).
///
/// These must NOT be bundled the usual way: `LD_LIBRARY_PATH` is searched before the
/// system's `ld.so` cache, so a normally bundled copy would shadow the host's library on
/// every distribution that does have it. That is the same failure mode as #2596, where the
/// bundled wayland-client conflicted with the host's EGL/NVIDIA stack.
///
/// The second element lists the dependencies bundled into the same directory.
static FALLBACK_LIBRARIES: &[(&str, &[&str])] = &[
    // systemd-less distributions (Void Linux, Artix, Devuan, ...) have no libsystemd.so.0,
    // which our bundled libdbus-1, libwebkit2gtk-4.1 and libjavascriptcoregtk-4.1 link.
    // libsystemd.so.0 APIs used by them are not harmful without systemd running.
    ("libsystemd0", &[]),
    // Some minimal X11 environments (Xfce) may not have libwayland-server.so.0,
    // which our bundled libwebkit2gtk-4.1 links.
    ("libwayland-server0", &[]),
    // Xfce Desktop Environment may not depend on libwebp.so.7,
    // which our bundled libwebkit2gtk-4.1, libwebpdemux and libwebpmux link.
    // libwebp 1.3 and later links libsharpyuv.so.0, which used to be part of libwebp.
    ("libwebp7", &["libsharpyuv0"]),
    // Xfce Desktop Environment may not depend on libatomic.so.1 depending on build configuration,
    // which our bundled libjavascriptcoregtk-4.1 links.
    ("libatomic1", &[]),
];

fn prepare_fallback_libraries(
    ctx: &BundleContext<'_>,
    appimage_root: &Path,
    sysroot: &Path,
    bundled_packages: &[String],
    system_packages: &HashSet<String>,
) -> Result<()> {
    for (library, bundled_together) in FALLBACK_LIBRARIES {
        prepare_fallback_library(
            ctx,
            appimage_root,
            sysroot,
            library,
            bundled_together,
            bundled_packages,
            system_packages,
        )
        .with_context(|| format!("copying fallback library {library}"))?;
    }
    Ok(())
}

fn prepare_fallback_library(
    ctx: &BundleContext<'_>,
    appimage_root: &Path,
    sysroot: &Path,
    library: &str,
    bundled_together: &[&str],
    bundled_packages: &[String],
    system_packages: &HashSet<String>,
) -> Result<()> {
    // the fallback library is a system library, so it has to be excluded from the system
    // package set for the dependency walk to consider it at all.
    let mut lookup_packages = system_packages.clone();
    lookup_packages.remove(library);

    let package = format!("{library}:{}", ctx.dpkg_architecture());
    let packages = list_deps::collect_dependency_packages(
        [&package],
        &lookup_packages,
        ctx.dpkg_architecture(),
    )
    .context("resolving dependencies of fallback library")?;

    let packages = (packages.into_iter())
        .filter(|package| !bundled_packages.contains(package))
        .collect::<Vec<_>>();

    if !packages.contains(&package) {
        bail!("fallback library {library} is also bundled as a normal library");
    }

    let (with_library, other_packages): (Vec<_>, Vec<_>) = (packages.iter())
        .filter(|x| **x != package)
        .cloned()
        .partition(|x| bundled_together.contains(&x.split_once(':').unwrap().0));

    // Dependencies that only contain documents (e.g. gcc-*-base, which holds the copyright of gcc runtime libraries)
    // are bundled together since they don't affect library loading, and dropping them may leave
    // the license of the fallback library out of the AppImage. Others are not allowed.
    let mut files = if other_packages.is_empty() {
        vec![]
    } else {
        list_deps::collect_files_to_bundle(&other_packages)?
    };
    if let Some(file) = files.iter().find(|file| {
        let file = Path::new(file);
        !(file.starts_with("usr/share/doc") || Path::new("usr/share/doc").starts_with(file))
    }) {
        bail!(
            "fallback library {library} depends on {other_packages:?}, which have {file} other than documents"
        );
    }

    println!("Bundling {library} as a fallback, which includes");

    files.extend(list_deps::collect_files_to_bundle(&[package])?);
    if !with_library.is_empty() {
        files.extend(list_deps::collect_files_to_bundle(&with_library)?);
    }
    files.sort();
    files.dedup();

    let debian_triple = ctx.debian_triple();

    let fallback_image_dir = format!("usr/lib/{debian_triple}/fallback/{library}");
    let original_library_dir = format!("usr/lib/{debian_triple}");
    let allowed_prefixes = [
        // binaries
        &original_library_dir,
        // bundle documents
        "usr/share/doc",
    ];

    fs::create_dir_all(appimage_root.join(&fallback_image_dir))
        .context("creating fallback directory")?;

    for original_path in &files {
        let absolute = sysroot.join(original_path);
        let metadata = absolute
            .symlink_metadata()
            .context("reading symlink metadata")?;

        struct PathMapInfo<'a> {
            suffix: &'a Path,
            mapped_path: String,
        }

        let original_as_path = Path::new(original_path);

        let map_info = if let Ok(suffix) = original_as_path.strip_prefix(&original_library_dir) {
            Some(PathMapInfo {
                suffix,
                mapped_path: format!(
                    "{fallback_image_dir}/{suffix}",
                    suffix = suffix.to_str().unwrap()
                ),
            })
        } else if allowed_prefixes.iter().any(|prefix| {
            original_as_path.starts_with(prefix) || Path::new(prefix).starts_with(original_as_path)
        }) {
            None
        } else {
            bail!("Disallowed path: {}", original_path)
        };
        let appimage_path = map_info.as_ref().map_or(original_path, |x| &x.mapped_path);

        if appimage_path != original_path {
            println!("  {original_path} -> {appimage_path}");
        } else {
            println!("  {original_path}");
        }

        if metadata.is_symlink() {
            // flatten the link target too, everything lives in one directory now
            let mut link = fs::read_link(&absolute).context("reading symlink")?;
            if link.is_absolute() {
                panic!("absolute symlink")
            }
            if let Some(map_info) = &map_info {
                let suffix_components = map_info.suffix.components().count();
                let link_parent_count = link
                    .components()
                    .filter(|x| matches!(x, std::path::Component::ParentDir))
                    .count();
                if link_parent_count >= suffix_components {
                    // add '../' component
                    link = PathBuf::from("../..").join(link);
                }
            }
            symlink(link, appimage_root.join(appimage_path))
                .with_context(|| format!("copying {original_path}"))?;
        } else if metadata.is_dir() {
            match fs::create_dir(appimage_root.join(appimage_path)) {
                Err(ref e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(()),
                e => e,
            }
            .with_context(|| format!("copying {original_path}"))?;
        } else {
            fs::copy(&absolute, appimage_root.join(appimage_path))
                .with_context(|| format!("copying {original_path}"))?;
        }
    }

    Ok(())
}

#[inline]
fn symlink<P: AsRef<Path>, Q: AsRef<Path>>(original: P, link: Q) -> io::Result<()> {
    cfg_select! {
        unix => {
            std::os::unix::fs::symlink(original, link)
        }
        _ => {
            let _ = (original, link);
            panic!("symlink is not available");
        }
    }
}

/// Ensures `appimagetool` is available in the target cache directory.
fn ensure_appimagetool(ctx: &BundleContext<'_>) -> Result<PathBuf> {
    let arch = target_arch(rustc_host_triple());
    let cache_dir = ctx
        .host_build_dir
        .join("bundle/appimagetool")
        .join(APPIMAGETOOL_VERSION);
    let tool = cache_dir.join(format!("appimagetool-{arch}.AppImage"));

    download_file_cached(
        &APPIMAGETOOL_URL
            .replace("{{version}}", APPIMAGETOOL_VERSION)
            .replace("{{arch}}", arch),
        &tool,
        "downloading appimagetool",
    )?;
    Ok(tool)
}

mod list_deps {
    use crate::utils;
    use anyhow::Context;
    use itertools::Itertools;
    use object::Endianness;
    use object::elf::DT_NEEDED;
    use object::read::elf::ElfFile64;
    use std::borrow::Borrow;
    use std::collections::{HashMap, HashSet};
    use std::hash::Hash;
    use std::io::{Read, Seek, Write};
    use std::path::Path;
    use std::{fs, io};

    static SYSTEM_LIBRARIES: &[&str] = &[
        // include libjavascriptcoregtk-4.1-0
        "libatomic1",
        // skip gstreamer1.0-plugins-base
        // skip gstreamer1.0-plugins-good
        "libgles2",
        // skip bubblewrap
        // skip xdg-dbus-proxy
        "libatk1.0-0",
        "libc6",
        "libcairo2",
        "libdrm2",
        // incude libenchant-2-2
        // exclude libaspell15
        // exclude libhunspell-1.7-0
        "libepoxy0",      // gl load
        "libexpat1",      // XML loading
        "libfontconfig1", // non-X11 dependant font library
        "libfreetype6",   // free type 2
        "libgbm1",        // mesa GBM buffer
        "libgcc-s1",      // unwind library
        "libgcrypt20",    // GnuTLS crypto
        "libglib2.0-0",   // glib
        "libffi8",        // dependency of glib, so always installed
        // include libgstreamer-gl1.0-0
        "libegl1", // egl
        "libgl1",  // gl
        // include "libgudev-1.0-0", safe but samall
        "libudev1",
        "libwayland-client0",
        "libwayland-cursor0",
        "libwayland-egl1",
        "libx11-6",
        // cursor
        "libxcb1",
        // include libgstreamer-plugins-base1.0-0
        "zlib1g",
        // include iso-codes
        // include libgstreamer1.0-0
        // include libdw1
        // include libelf1
        // include libbz2-1.0 since fedora provides libbz2.so.1 or libbz2.so.1.0.* but not libbz2.so.1.0
        // include libunwind8
        // excluded libcap2-bin
        "libgtk-3-0",
        // include libharfbuzz-icu0
        // include libicu70
        "libharfbuzz0b",
        //
        "libstdc++6",
        // include "libjpeg8",
        "liblcms2-2", // color library
        // include libmanette-0.2-0
        // include libevdev2
        "libpango-1.0-0",
        "libpng16-16",
        // include libseccomp2
        // include libsecret-1-0
        // exclude libsecret-common
        // include libsoup-3.0-0
        // exclude glib-networking
        // exclude libsoup-3.0-common
        "libbrotli1",
        "libgssapi-krb5-2", // network auth
        "libnghttp2-14",
        "libpsl5",
        "libsqlite3-0",
        // For systemd-less distributions compatibility, we additionally ship a copy of libsystemd.so.0 as fallback. see FALLBACK_LIBRARIES above
        "libsystemd0",
        "libtasn1-6",
        "libwayland-client0",
        "libwayland-server0",
        "libwebp7",
        // include libwebpdemux2
        // include libwebpmux3
        // include libwoff1
        // include libxslt1.1
        "libgdk-pixbuf-2.0-0",
        "liblz4-1",
        "libzstd1",
    ];

    /// Packages bundled the usual way.
    /// Bundling any other package is an error, so that a change in dependencies doesn't bundle unreviewed packages.
    /// A trailing `*` matches a version made of digits and dots.
    /// Each package follows the first package that needs it, commented with all packages that need it.
    static BUNDLED_LIBRARIES: &[&str] = &[
        "libwebkit2gtk-4.1-0",            // ALCOM
        "libcairo-gobject2",              // libwebkit2gtk-4.1-0
        "libenchant-2-2",                 // libwebkit2gtk-4.1-0
        "libgpg-error0",                  // libwebkit2gtk-4.1-0
        "libgstreamer1.0-0",              // libwebkit2gtk-4.1-0
        "libcap2",                        // libgstreamer1.0-0
        "libdw1",                         // libgstreamer1.0-0
        "libbz2-1.0",                     // libdw1
        "libelf1",                        // libdw1
        "liblzma5",                       // libdw1, libunwind8, libxml2
        "libunwind8",                     // libgstreamer1.0-0
        "libgstreamer-plugins-base1.0-0", // libwebkit2gtk-4.1-0
        "liborc-0.4-0",                   // libgstreamer-plugins-base1.0-0
        "libgstreamer-gl1.0-0",           // libwebkit2gtk-4.1-0
        "libgudev-1.0-0",                 // libgstreamer-gl1.0-0, libmanette-0.2-0
        "libx11-xcb1",                    // libgstreamer-gl1.0-0
        "libavif*",                       // libwebkit2gtk-4.1-0
        "libaom*",                        // libavif
        "libdav1d*",                      // libavif
        "libgav1-*",                      // libavif
        "libabsl*",                       // libgav1
        "librav1e*",                      // libavif
        "libsvtav1enc*",                  // libavif
        "libyuv*",                        // libavif
        "libharfbuzz-icu0",               // libwebkit2gtk-4.1-0
        "libhyphen0",                     // libwebkit2gtk-4.1-0
        "libicu*",                        // libwebkit2gtk-4.1-0, libjavascriptcoregtk-4.1-0
        "libjavascriptcoregtk-4.1-0",     // libwebkit2gtk-4.1-0
        "libjpeg8",                       // libwebkit2gtk-4.1-0
        "libjpeg-turbo8",                 // libjpeg8
        "libjpeg62-turbo",                // libwebkit2gtk-4.1-0
        "libjxl*",                        // libwebkit2gtk-4.1-0
        "libhwy*",                        // libjxl
        "libmanette-0.2-0",               // libwebkit2gtk-4.1-0
        "libevdev2",                      // libmanette-0.2-0
        "libhidapi-hidraw0",              // libmanette-0.2-0
        "libpangocairo-1.0-0",            // libwebkit2gtk-4.1-0
        "libpangoft2-1.0-0",              // libpangocairo-1.0-0
        "libseccomp2",                    // libwebkit2gtk-4.1-0
        "libsecret-1-0",                  // libwebkit2gtk-4.1-0
        "libsoup-3.0-0",                  // libwebkit2gtk-4.1-0
        "libwebpdemux2",                  // libwebkit2gtk-4.1-0
        "libwebpmux3",                    // libwebkit2gtk-4.1-0
        "libwoff1",                       // libwebkit2gtk-4.1-0
        "libxml2",                        // libwebkit2gtk-4.1-0
        "libxml2-*",                      // libwebkit2gtk-4.1-0
        "libxslt1.1",                     // libwebkit2gtk-4.1-0
        "libdbus-1-3",                    // ALCOM
    ];

    fn is_ignored_dep(dependant: &str, dependency: &str) -> bool {
        let dependant = dependant.split_once(':').unwrap_or((dependant, "")).0;
        let dependency = dependency.split_once(':').unwrap_or((dependency, "")).0;
        //println!("checking for {dependant}: {dependency}");
        match (dependant, dependency) {
            // works without them
            ("libgstreamer-plugins-base1.0-0" | _, "iso-codes") => true,
            // cap2 is not runtime dependency; installation time one
            ("libgstreamer1.0-0", "libcap2-bin") => true,

            // gstreamer plugins are not necessary
            ("libwebkit2gtk-4.1-0", "gstreamer1.0-plugins-base") => true,
            ("libwebkit2gtk-4.1-0", "gstreamer1.0-plugins-good") => true,
            // bubblewrap container is not mandala and in-appimage bubblewrap is not good enough.
            // our app does not execute external code so removing is reasonable
            ("libwebkit2gtk-4.1-0", "bubblewrap") => true,
            // similar for xdg-dbus-proxy.
            ("libwebkit2gtk-4.1-0", "xdg-dbus-proxy") => true,

            // libsecret-common only contains messages
            ("libsecret-1-0", "libsecret-common") => true,

            // libsoup-3.0-0 requires glib-networking for HTTPS but we don't need them.
            ("libsoup-3.0-0", "glib-networking") => true,
            ("libsoup-3.0-0", "libsoup-3.0-common") => true,

            // actual implementation for enchant are removed
            ("libenchant-2-2", "ispell-dictionary") => true,
            ("libenchant-2-2", "libaspell15") => true,
            ("libenchant-2-2", "libhunspell-1.7-0") => true,
            _ => false,
        }
    }

    pub fn collect_system_packages() -> anyhow::Result<HashSet<String>> {
        Ok(SYSTEM_LIBRARIES.iter().map(|&x| x.to_owned()).collect())
    }

    pub fn collect_dependency_libraries(path: &Path) -> anyhow::Result<Vec<String>> {
        let binary = fs::read(path).context("failed to read binary")?;
        let parsed =
            ElfFile64::<Endianness>::parse(binary.as_slice()).context("failed to parse binary")?;

        let dynamic_table = parsed.elf_dynamic_table()?;
        let mut lib_names = vec![];
        for import in dynamic_table.iter() {
            if import.tag == DT_NEEDED {
                let name_bytes = import.string(dynamic_table.strings())?;
                let Ok(lib_name) = std::str::from_utf8(name_bytes) else {
                    eprintln!(
                        "Warning: library name is not utf8: {}",
                        String::from_utf8_lossy(name_bytes)
                    );
                    continue;
                };

                lib_names.push(lib_name.to_owned());
            }
        }

        Ok(lib_names)
    }

    /// The package name without architecture and the `t64` suffix of the 64-bit time_t transition
    fn base_package_name(pkg: &str) -> &str {
        let pkg = pkg.split_once(':').unwrap_or((pkg, "")).0;
        pkg.strip_suffix("t64").unwrap_or(pkg)
    }

    fn is_system_lib(pkg: &str, system_packages: &HashSet<impl Borrow<str> + Eq + Hash>) -> bool {
        system_packages.contains(base_package_name(pkg))
    }

    fn is_bundled_library(package: &str) -> bool {
        BUNDLED_LIBRARIES
            .iter()
            .any(|entry| match entry.strip_suffix('*') {
                Some(prefix) => package.strip_prefix(prefix).is_some_and(|version| {
                    !version.is_empty() && version.chars().all(|c| c.is_ascii_digit() || c == '.')
                }),
                None => package == *entry,
            })
    }

    pub fn check_bundled_packages(packages: &[String]) -> anyhow::Result<()> {
        let unknown = (packages.iter())
            .filter(|x| !is_bundled_library(base_package_name(x)))
            .collect_vec();
        if !unknown.is_empty() {
            anyhow::bail!("{unknown:?} would be bundled but are not in BUNDLED_LIBRARIES");
        }
        Ok(())
    }

    /// Collects packages to bundle as `package:arch`, following the dependencies of installed packages.
    ///
    /// `entry_point` is `package:arch`, or `package` if only one architecture is installed.
    pub fn collect_dependency_packages(
        entry_point: impl IntoIterator<Item = impl AsRef<str>>,
        system_packages: &HashSet<impl Borrow<str> + Eq + Hash>,
        target_arch: &str,
    ) -> anyhow::Result<Vec<String>> {
        let entry_point = (entry_point.into_iter())
            .filter(|pkg| !is_system_lib(pkg.as_ref(), system_packages))
            .map(|pkg| pkg.as_ref().to_owned())
            .unique()
            .collect_vec();

        let installed = utils::dpkg::dpkg_query_show(&entry_point)
            .context("retrieving entry point packages")?;
        let mut new_required_packages = Vec::new();
        for name in &entry_point {
            let mut found = installed.iter().filter(|x| match name.split_once(':') {
                Some((package, arch)) => x.package == package && x.architecture == arch,
                None => x.package == *name,
            });
            match (found.next(), found.next()) {
                (Some(package), None) => {
                    if package.multi_arch == "foreign" {
                        anyhow::bail!(
                            "{}, an entry point, is Multi-Arch: foreign, which we do not want to bundle",
                            package.name()
                        );
                    }
                    new_required_packages.push(package.clone())
                }
                (None, _) => anyhow::bail!("{name} is not installed"),
                // dpkg-query --search gives architecture-qualified names for Multi-Arch: same packages, which are
                // the only ones that can be installed for multiple architectures, so this needs a caller passing
                // such a package by its unqualified name.
                (Some(_), Some(_)) => {
                    anyhow::bail!("{name} is installed for multiple architectures")
                }
            }
        }

        let mut required_packages = HashMap::<String, utils::dpkg::InstalledPackage>::new();

        while !new_required_packages.is_empty() {
            let mut seen = HashSet::new();
            new_required_packages.retain(|package| {
                let name = package.name();
                !required_packages.contains_key(&name) && seen.insert(name)
            });

            let dependencies = (new_required_packages.iter())
                .flat_map(|dependant| (dependant.depends.iter()).map(move |x| (dependant, x)))
                .filter(|(dependant, or_dependency)| {
                    !or_dependency.iter().any(|dependency| {
                        is_ignored_dep(&dependant.package, &dependency.package)
                            || is_system_lib(&dependency.package, system_packages)
                    })
                })
                .map(|(dependant, or_dependency)| match or_dependency.as_slice() {
                    [single] => Ok((dependant, single)),
                    _ => Err(anyhow::anyhow!(
                        "{}, a dependency of {}, has alternatives, which we do not want to follow",
                        or_dependency.iter().map(|x| &x.package).join(" | "),
                        dependant.name()
                    )),
                })
                .collect::<anyhow::Result<Vec<_>>>()?;

            let installed = utils::dpkg::dpkg_query_show(
                (dependencies.iter())
                    .map(|(_, dependency)| dependency.package.as_str())
                    .unique(),
            )
            .context("retrieving dependencies of required packages")?;
            let installed = installed.iter().into_group_map_by(|x| x.package.as_str());

            let mut next_required_packages = vec![];
            for (dependant, dependency) in dependencies {
                // dpkg resolves dependencies of Architecture: all packages against the native architecture,
                // but the native architecture of the AppImage is the target one.
                let dependant_arch = match dependant.architecture.as_str() {
                    "all" => target_arch,
                    arch => arch,
                };
                let instances = installed
                    .get(dependency.package.as_str())
                    .map_or(&[][..], Vec::as_slice);
                let resolved = match dependency.arch_qualifier.as_deref() {
                    None => (instances.iter().find(|x| x.architecture == dependant_arch))
                        .or_else(|| instances.iter().find(|x| x.architecture == "all"))
                        .or_else(|| instances.iter().find(|x| x.multi_arch == "foreign")),
                    // Like Multi-Arch: foreign, this is used through an interface working across
                    // architectures, typically as a program, which may not be for the target architecture.
                    Some("any") => anyhow::bail!(
                        "{}:any, a dependency of {}, accepts any architecture, which we do not want to bundle",
                        dependency.package,
                        dependant.name()
                    ),
                    Some(arch) => instances.iter().find(|x| x.architecture == arch),
                };
                // Dependencies of installed packages are satisfied, so this is a virtual package.
                // Whether its provider should be bundled is not known.
                let Some(resolved) = resolved else {
                    anyhow::bail!(
                        "{}, a dependency of {}, is not an installed package but a virtual one, which we do not want to follow",
                        dependency.package,
                        dependant.name()
                    );
                };
                // A foreign package can be installed only for one architecture, which may not be the target,
                // and its binaries are for that architecture.
                if resolved.multi_arch == "foreign" {
                    anyhow::bail!(
                        "{}, a dependency of {}, is Multi-Arch: foreign, which we do not want to bundle",
                        resolved.name(),
                        dependant.name()
                    );
                }
                // possible with an explicit architecture qualifier
                if resolved.architecture != target_arch && resolved.architecture != "all" {
                    anyhow::bail!(
                        "{}, a dependency of {}, is for {}, which we do not want to bundle",
                        resolved.name(),
                        dependant.name(),
                        resolved.architecture
                    );
                }
                next_required_packages.push((*resolved).clone());
            }

            for package in new_required_packages {
                required_packages.insert(package.name(), package);
            }
            new_required_packages = next_required_packages;
        }

        Ok(required_packages.into_keys().sorted().collect_vec())
    }

    pub fn collect_files_to_bundle(packages: &[String]) -> anyhow::Result<Vec<String>> {
        let mut files = utils::dpkg::dpkg_query_list_files(packages)
            .context("collecting files from packages")?;
        files.sort();
        files.dedup();

        files.retain(|cur| !cur.is_empty() && cur != "/.");

        for absolute in &mut files {
            assert!(absolute.as_bytes()[0] == b'/');
            absolute.remove(0);
        }

        Ok(files)
    }

    pub fn patch_usr_lib(paths: impl IntoIterator<Item = impl AsRef<Path>>) -> anyhow::Result<()> {
        let mut buffer = vec![];
        static USR_LIB: &[u8] = b"/usr/lib";
        static DOT_LIB: &[u8] = b"././/lib";
        const { assert!(USR_LIB.len() == DOT_LIB.len()) }
        for file in paths {
            let file = file.as_ref();
            buffer.clear();

            let mut fd = fs::File::options()
                .read(true)
                .write(true)
                .open(file)
                .with_context(|| format!("Opening file for patching: {}", file.display()))?;
            fd.read_to_end(&mut buffer)
                .with_context(|| format!("Reading file for patching: {}", file.display()))?;

            let mut changed = false;
            for i in 0..(buffer.len() - USR_LIB.len()) {
                let range = &mut buffer[i..][..USR_LIB.len()];
                if range == USR_LIB {
                    changed = true;
                    fd.seek(io::SeekFrom::Start(i as u64))
                        .and_then(|_| fd.write_all(DOT_LIB))
                        .with_context(|| {
                            format!("Writing file for patching: {}", file.display())
                        })?;
                }
            }

            if changed {
                println!("patched {}", file.display());
            }
        }
        Ok(())
    }
}
