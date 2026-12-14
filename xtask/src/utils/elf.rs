/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

use std::fs;
use std::io::{self, Read};
use std::path::Path;

/// The ELF class, data encoding and machine, which tell the architecture a file is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ElfArch([u8; 4]);

impl ElfArch {
    /// Returns `None` if the file is not ELF.
    pub fn read(path: &Path) -> io::Result<Option<Self>> {
        let mut header = [0u8; 20];
        match fs::File::open(path)?.read_exact(&mut header) {
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
            result => result?,
        }
        if !header.starts_with(b"\x7fELF") {
            return Ok(None);
        }
        Ok(Some(Self([header[4], header[5], header[18], header[19]])))
    }
}
