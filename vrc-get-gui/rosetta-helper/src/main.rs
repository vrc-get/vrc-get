/*
 * Copyright (c) 2026 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

//! The empty helper executable to install Rosetta 2.
//!
//! This is built for x86_64 only. When ALCOM launches it on Apple Silicon without Rosetta 2,
//! macOS offers to install Rosetta 2. Once Rosetta 2 is installed, it just exits.
//!
//! It does nothing, so it is built without std to keep it small. This requires panic=abort, which xtask sets.

#![no_std]
#![no_main]

use core::ffi::{c_char, c_int};

// no_std binaries are linked with -nodefaultlibs, but macOS executables must link libSystem.
#[link(name = "System")]
unsafe extern "C" {}

/// The entrypoint called by dyld through `LC_MAIN`.
/// dyld calls libSystem's `exit` with the returned code, so returning is enough to exit.
#[unsafe(no_mangle)]
extern "C" fn main(_argc: c_int, _argv: *const *const c_char) -> c_int {
    0
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}
