/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

// The state of Unity for a project:
//
// Closed
//   │ launch
//   ▼
// Launching (Starting) ──start_command failed, or timeout──▶ Closed
//   │ start_command succeeded
//   ▼
// Launching (Started) ──the launched process exited──▶ Closed
//   │ Unity locked the project
//   ▼
// Loading ──Unity released the lock──▶ Closed
//   │ the editor window is ready (skipped on platforms where we cannot detect it)
//   ▼
// Ready ──Unity released the lock──▶ Closed
//
// Unity locking the project moves to Loading from any state, like when Unity is launched outside ALCOM.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

// In case launching does not finish. We leave some time for the signature verification on macOS.
const UNITY_LAUNCH_TIMEOUT: Duration = Duration::from_secs(30);

enum Launching {
    Starting { id: LaunchId, started_at: Instant },
    Started(crate::os::LaunchedProcess),
}

// Identifies a launch so that a launch finishing late does not change the mark of a later launch
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LaunchId(u64);

#[derive(Clone)]
pub struct UnityProjectState {
    launching: Arc<Mutex<HashMap<PathBuf, Launching>>>,
    next_launch_id: Arc<AtomicU64>,
    runtime_cache: Arc<Mutex<crate::os::UnityRuntimeCache>>,
}

impl UnityProjectState {
    pub fn new() -> Self {
        Self {
            launching: Arc::new(Mutex::new(HashMap::new())),
            next_launch_id: Arc::new(AtomicU64::new(0)),
            runtime_cache: Arc::new(Mutex::new(crate::os::UnityRuntimeCache::new())),
        }
    }

    pub fn try_mark_starting(&self, project_path: impl Into<PathBuf>) -> Option<LaunchId> {
        self.try_mark_starting_at(project_path.into(), Instant::now())
    }

    pub fn is_launching(&self, project_path: &Path) -> bool {
        self.is_launching_at(project_path, Instant::now())
    }

    pub fn clear_launching(&self, project_path: &Path) {
        self.launching.lock().unwrap().remove(project_path);
    }

    pub fn clear_starting(&self, project_path: &Path, id: LaunchId) {
        let mut launching = self.launching.lock().unwrap();
        if is_starting(launching.get(project_path), id) {
            launching.remove(project_path);
        }
    }

    pub fn set_started(
        &self,
        project_path: &Path,
        id: LaunchId,
        process: crate::os::LaunchedProcess,
    ) {
        let mut launching = self.launching.lock().unwrap();
        if is_starting(launching.get(project_path), id) {
            launching.insert(project_path.to_owned(), Launching::Started(process));
        }
    }

    pub fn is_editor_ready(&self, project_path: &Path) -> bool {
        self.runtime_cache
            .lock()
            .unwrap()
            .is_editor_ready(project_path)
    }

    pub(crate) fn bring_unity_to_front(
        &self,
        project_path: &Path,
    ) -> std::io::Result<crate::os::BringUnityToFrontResult> {
        self.runtime_cache
            .lock()
            .unwrap()
            .bring_unity_to_front(project_path)
    }

    fn try_mark_starting_at(&self, project_path: PathBuf, now: Instant) -> Option<LaunchId> {
        let mut launching = self.launching.lock().unwrap();
        remove_stale(&mut launching, now);

        if launching.contains_key(&project_path) {
            return None;
        }

        let id = LaunchId(self.next_launch_id.fetch_add(1, Ordering::Relaxed));
        launching.insert(
            project_path,
            Launching::Starting {
                id,
                started_at: now,
            },
        );
        drop(launching);
        self.invalidate_runtime_cache();
        Some(id)
    }

    fn is_launching_at(&self, project_path: &Path, now: Instant) -> bool {
        let mut launching = self.launching.lock().unwrap();
        remove_stale(&mut launching, now);
        launching.contains_key(project_path)
    }

    fn invalidate_runtime_cache(&self) {
        self.runtime_cache.lock().unwrap().invalidate();
    }
}

fn is_starting(launching: Option<&Launching>, id: LaunchId) -> bool {
    matches!(launching, Some(Launching::Starting { id: current, .. }) if *current == id)
}

fn remove_stale(launching: &mut HashMap<PathBuf, Launching>, now: Instant) {
    launching.retain(|_, launching| match launching {
        Launching::Starting { started_at, .. } => {
            now.duration_since(*started_at) < UNITY_LAUNCH_TIMEOUT
        }
        Launching::Started(process) => process.is_running(),
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_marks_a_project_launching_once() {
        let state = UnityProjectState::new();
        let project = PathBuf::from("project");

        assert!(state.try_mark_starting(project.clone()).is_some());
        assert!(state.try_mark_starting(project).is_none());
    }

    #[test]
    fn clearing_allows_a_project_to_be_marked_again() {
        let state = UnityProjectState::new();
        let project = PathBuf::from("project");

        assert!(state.try_mark_starting(project.clone()).is_some());
        state.clear_launching(&project);

        assert!(state.try_mark_starting(project).is_some());
    }

    #[test]
    fn launching_state_expires() {
        let state = UnityProjectState::new();
        let project = PathBuf::from("project");
        let started_at = Instant::now();

        assert!(
            state
                .try_mark_starting_at(project.clone(), started_at)
                .is_some()
        );
        assert!(state.is_launching_at(
            &project,
            started_at + UNITY_LAUNCH_TIMEOUT - Duration::from_millis(1)
        ));
        assert!(!state.is_launching_at(&project, started_at + UNITY_LAUNCH_TIMEOUT));
    }

    #[test]
    fn late_launch_does_not_clear_later_launch() {
        let state = UnityProjectState::new();
        let project = PathBuf::from("project");
        let started_at = Instant::now();

        let first = state
            .try_mark_starting_at(project.clone(), started_at)
            .unwrap();
        let later_at = started_at + UNITY_LAUNCH_TIMEOUT;
        let second = state
            .try_mark_starting_at(project.clone(), later_at)
            .unwrap();
        state.clear_starting(&project, first);

        assert!(state.is_launching_at(&project, later_at));
        state.clear_starting(&project, second);
        assert!(!state.is_launching_at(&project, later_at));
    }
}
