// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 zahidzta

//! One desktop media worker at a time. The control lock orders user actions,
//! phase changes and terminal settlement; SQLite commits precede every event.

use super::{analysis, process::Supervisor, single, updater, zip_output::ZipOutput, EnginePaths};
use crate::{
    contract::{AppError, DownloadRequest, ErrorCode, ItemStatus, Progress, QueueItem},
    persistence::{notifications::TerminalOutcome, paths::DownloadPaths, Database},
    playlist::PlaylistEntry,
};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, OnceLock,
    },
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, Debug)]
pub enum QueueEvent {
    Updated(QueueItem),
    Removed(String),
    HistoryChanged,
    NotificationsChanged,
}

type Emit = Arc<dyn Fn(QueueEvent) + Send + Sync>;

const PROGRESS_THROTTLE: Duration = Duration::from_millis(200);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Intent {
    Run,
    Pause,
    Remove,
}

struct Active {
    id: String,
    cancel: Arc<AtomicBool>,
    phase: ItemStatus,
    intent: Intent,
}

#[derive(Default)]
struct Control {
    active: Option<Active>,
    closing: bool,
}

pub struct QueueCoordinator {
    database: Arc<Mutex<Database>>,
    engine: Option<EnginePaths>,
    supervisor: Arc<Supervisor>,
    app_data: PathBuf,
    resources: Option<PathBuf>,
    downloads: PathBuf,
    emit: Emit,
    control: Mutex<Control>,
    analysis_cache: OnceLock<Arc<crate::AnalysisCache>>,
}

fn failure(detail: impl Into<String>) -> AppError {
    AppError::new(ErrorCode::Unknown, Some(detail.into()))
}

fn zip_failure(context: &str, cause: std::io::Error) -> AppError {
    let mut error = single::io_error(cause);
    error.detail = Some(format!(
        "{context}: {}",
        error.detail.as_deref().unwrap_or("I/O error")
    ));
    error
}

impl QueueCoordinator {
    pub fn new(
        database: Arc<Mutex<Database>>,
        engine: Option<EnginePaths>,
        supervisor: Arc<Supervisor>,
        app_data: PathBuf,
        resources: Option<PathBuf>,
        downloads: PathBuf,
        emit: Emit,
    ) -> Arc<Self> {
        Arc::new(Self {
            database,
            engine,
            supervisor,
            app_data,
            resources,
            downloads,
            emit,
            control: Mutex::new(Control::default()),
            analysis_cache: OnceLock::new(),
        })
    }

    pub fn attach_analysis_cache(&self, cache: Arc<crate::AnalysisCache>) {
        let _ = self.analysis_cache.set(cache);
    }

    fn db(&self) -> Result<std::sync::MutexGuard<'_, Database>, AppError> {
        self.database
            .lock()
            .map_err(|_| failure("database lock poisoned"))
    }

    fn item(&self, id: &str) -> Result<QueueItem, AppError> {
        self.db()?
            .get_queue()
            .map_err(|error| failure(error.to_string()))?
            .into_iter()
            .find(|item| item.id == id)
            .ok_or_else(|| failure("queue item not found"))
    }

    fn playlist_paths(&self, id: &str) -> Result<DownloadPaths, AppError> {
        let mut paths = self
            .db()?
            .get_download_paths(id)
            .map_err(|error| failure(error.to_string()))?
            .ok_or_else(|| failure("download paths missing"))?;
        let root = self.app_data.join("downloads").join(id);
        if paths.work_dir != root {
            // Older playlist workers persisted their active entry directory.
            // Accept only that exact child of this queue's private root.
            let old_entry = paths.work_dir.parent() == Some(root.as_path())
                && paths
                    .work_dir
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| {
                        name.strip_prefix("entry-").is_some_and(|index| {
                            !index.is_empty() && index.bytes().all(|byte| byte.is_ascii_digit())
                        })
                    });
            if !old_entry {
                return Err(AppError::new(
                    ErrorCode::PermissionDenied,
                    Some("playlist work path is outside its queue root".into()),
                ));
            }
            paths.work_dir = root;
            self.db()?
                .put_download_paths(&paths)
                .map_err(|error| failure(error.to_string()))?;
        }
        Ok(paths)
    }

    fn save(&self, item: &QueueItem) -> Result<(), AppError> {
        let changed = self
            .db()?
            .update_queue_item(item)
            .map_err(|error| failure(error.to_string()))?;
        if !changed {
            return Err(failure("queue item was removed"));
        }
        (self.emit)(QueueEvent::Updated(item.clone()));
        Ok(())
    }

    pub fn enqueue(self: &Arc<Self>, request: DownloadRequest) -> Result<String, AppError> {
        self.enqueue_with_metadata(request, None, None)
    }

    pub fn enqueue_with_metadata(
        self: &Arc<Self>,
        request: DownloadRequest,
        title: Option<String>,
        thumbnail: Option<String>,
    ) -> Result<String, AppError> {
        self.enqueue_with_metadata_and_snapshot(request, title, thumbnail, None)
    }

    pub fn enqueue_with_metadata_and_snapshot(
        self: &Arc<Self>,
        request: DownloadRequest,
        title: Option<String>,
        thumbnail: Option<String>,
        playlist_snapshot: Option<(String, crate::playlist::PlaylistSnapshot)>,
    ) -> Result<String, AppError> {
        let control = self
            .control
            .lock()
            .map_err(|_| failure("queue control lock poisoned"))?;
        if control.closing {
            return Err(failure("application is closing"));
        }
        if self.engine.is_none() {
            return Err(AppError::new(
                ErrorCode::EngineMissing,
                Some("desktop engine unavailable".into()),
            ));
        }
        let id = uuid::Uuid::new_v4().to_string();
        let progress = if request.is_playlist {
            Progress::Playlist {
                done: 0,
                failed: 0,
                total: 0,
                current_title: None,
                current_percent: 0.0,
            }
        } else {
            Progress::Single { percent: 0.0 }
        };
        let mut item = QueueItem {
            id: id.clone(),
            request,
            title: title
                .map(|value| value.trim().to_owned())
                .filter(|value| !value.is_empty()),
            thumbnail,
            status: ItemStatus::Queued,
            progress,
            error: None,
        };
        let mut db = self.db()?;
        let settings = db
            .get_settings()
            .map_err(|error| failure(error.to_string()))?;
        let paths = DownloadPaths::new(
            &id,
            &self.app_data,
            settings.download_dir.as_deref().map(std::path::Path::new),
            &self.downloads,
        )
        .map_err(|error| failure(error.to_string()))?;
        db.insert_queue_item_with_options(
            &item,
            Some(&paths),
            item.request.is_playlist.then_some(settings.zip_playlists),
        )
        .map_err(|error| failure(error.to_string()))?;
        if item.request.is_playlist {
            if let Some((raw_title, snapshot)) = playlist_snapshot {
                if matches!(
                    db.save_playlist_snapshot(&id, &raw_title, &snapshot),
                    Ok(true)
                ) {
                    item.title = Some(raw_title);
                    item.progress = Progress::Playlist {
                        done: 0,
                        failed: 0,
                        total: snapshot.entries.len() as u32,
                        current_title: snapshot.entries.first().map(|entry| entry.title.clone()),
                        current_percent: 0.0,
                    };
                }
            }
        }
        drop(db);
        (self.emit)(QueueEvent::Updated(item));
        drop(control);
        if let Err(error) = self.kick() {
            crate::diagnostics::log_warn(
                "queue",
                format!("could not start accepted queue item: {error:?}"),
            );
        }
        Ok(id)
    }

    pub fn kick(self: &Arc<Self>) -> Result<(), AppError> {
        let mut control = self
            .control
            .lock()
            .map_err(|_| failure("queue control lock poisoned"))?;
        if control.closing || control.active.is_some() || self.engine.is_none() {
            return Ok(());
        }
        if self.app_data.join("engine/engine.json").exists() {
            if let Err(error) = updater::activate_pending(&self.app_data) {
                crate::diagnostics::log_warn(
                    "queue",
                    format!("pending yt-dlp activation deferred: {error}"),
                );
            }
        }
        let db = self.db()?;
        let queue = db.get_queue().map_err(|error| failure(error.to_string()))?;
        let mut next = None;
        for item in queue {
            if item.status != ItemStatus::Queued {
                continue;
            }
            let mut expanded = false;
            if item.request.is_playlist {
                let state = db
                    .get_playlist_state(&item.id)
                    .map_err(|error| failure(error.to_string()))?
                    .ok_or_else(|| failure("playlist state missing"))?;
                expanded = state.snapshot.is_some();
            }
            next = Some((item, expanded));
            break;
        }
        drop(db);
        let Some((mut item, expanded)) = next else {
            return Ok(());
        };
        item.status = if expanded {
            ItemStatus::Downloading
        } else {
            ItemStatus::Analyzing
        };
        self.save(&item)?;
        let cancel = Arc::new(AtomicBool::new(false));
        control.active = Some(Active {
            id: item.id.clone(),
            cancel: Arc::clone(&cancel),
            phase: item.status,
            intent: Intent::Run,
        });
        let coordinator = Arc::clone(self);
        if item.request.is_playlist && expanded {
            thread::spawn(move || coordinator.run_playlist(item, cancel));
        } else if item.request.is_playlist {
            thread::spawn(move || coordinator.run_expansion(item, cancel));
        } else {
            thread::spawn(move || coordinator.run(item, cancel));
        }
        Ok(())
    }

    fn run_expansion(self: Arc<Self>, mut item: QueueItem, cancel: Arc<AtomicBool>) {
        let id = item.id.clone();
        let result = if let Some(engine) = self.engine.as_ref() {
            match updater::begin_invocation(&self.app_data) {
                Ok((read_lease, _guard, probation)) => {
                    let (first, broken) = analysis::expand_playlist_classified(
                        engine,
                        &self.supervisor,
                        &item.request.url,
                        &cancel,
                    );
                    if broken && !cancel.load(Ordering::SeqCst) && probation.is_some() {
                        drop(read_lease);
                        let fallback = match updater::slot().write() {
                            Ok(write_lease) => self.resources.as_ref().map(|resources| {
                                updater::restore_baseline_locked(
                                    &self.app_data,
                                    resources,
                                    probation.as_deref().unwrap(),
                                    &write_lease,
                                )
                            }),
                            Err(_) => Some(Err("engine slot poisoned".into())),
                        };
                        match fallback {
                            Some(Ok(_)) => match updater::slot().read() {
                                Ok(_retry_lease) => analysis::expand_playlist(
                                    engine,
                                    &self.supervisor,
                                    &item.request.url,
                                    &cancel,
                                ),
                                Err(_) => Err(failure("engine slot poisoned")),
                            },
                            Some(Err(reason)) => {
                                Err(AppError::new(ErrorCode::EngineMissing, Some(reason)))
                            }
                            None => first,
                        }
                    } else {
                        if !broken && !cancel.load(Ordering::SeqCst) {
                            if let Some(version) = probation.as_deref() {
                                let _ = updater::mark_good(&self.app_data, version);
                            }
                        }
                        first
                    }
                }
                Err(reason) => Err(failure(reason)),
            }
        } else {
            Err(failure("desktop engine unavailable"))
        };
        let Ok(mut control) = self.control.lock() else {
            return;
        };
        let intent = control
            .active
            .as_ref()
            .filter(|active| active.id == id)
            .map(|active| active.intent);
        if intent.is_none() {
            return;
        }
        if intent == Some(Intent::Remove) {
            if let Ok(true) = self.db().and_then(|mut db| {
                db.remove_queue_item(&id)
                    .map_err(|error| failure(error.to_string()))
            }) {
                (self.emit)(QueueEvent::Removed(id));
            }
        } else if !control.closing {
            match result {
                Ok((title, snapshot)) => {
                    let saved = self.db().and_then(|mut db| {
                        db.save_playlist_snapshot(&id, &title, &snapshot)
                            .map_err(|error| failure(error.to_string()))
                    });
                    if matches!(saved, Ok(true)) {
                        if let Ok(current) = self.item(&id) {
                            item = current;
                        }
                        item.status = ItemStatus::Queued;
                        let _ = self.save(&item);
                    } else {
                        item.status = ItemStatus::Paused;
                        item.error = Some(failure(format!(
                            "could not save playlist snapshot: {saved:?}"
                        )));
                        let _ = self.save(&item);
                    }
                }
                Err(error) => {
                    item.status = ItemStatus::Failed;
                    item.error = Some(error.clone());
                    if self.save(&item).is_ok() {
                        let settled = self.db().is_ok_and(|mut db| {
                            db.settle_queue_item(&id, TerminalOutcome::Failed(error))
                                .is_ok()
                        });
                        if settled {
                            (self.emit)(QueueEvent::NotificationsChanged);
                            (self.emit)(QueueEvent::Removed(id));
                        }
                    }
                }
            }
        }
        control.active = None;
        drop(control);
        let _ = self.kick();
    }

    fn observe_playlist(&self, id: &str, observation: single::Observation, clock: &Mutex<Instant>) {
        let Ok(mut control) = self.control.lock() else {
            return;
        };
        if control.closing {
            return;
        }
        let Some(active) = control.active.as_mut().filter(|active| active.id == id) else {
            return;
        };
        if active.intent != Intent::Run {
            return;
        }
        let Ok(mut item) = self.item(id) else { return };
        match observation {
            // The source title belongs to the entry. The queue and History keep the playlist title.
            single::Observation::Title(_) => {}
            single::Observation::Downloaded { percent, .. } => {
                if active.phase == ItemStatus::PostProcessing {
                    return;
                }
                let changed_phase = active.phase != ItemStatus::Downloading;
                let now = Instant::now();
                let Ok(mut last) = clock.lock() else { return };
                if !changed_phase && now.duration_since(*last) < PROGRESS_THROTTLE {
                    return;
                }
                active.phase = ItemStatus::Downloading;
                item.status = ItemStatus::Downloading;
                if let Progress::Playlist {
                    current_percent, ..
                } = &mut item.progress
                {
                    *current_percent = percent as f32;
                }
                // Every public playlist event follows its durable progress checkpoint.
                let _ = self.save(&item);
                *last = Instant::now();
            }
            single::Observation::PostProcessing => {
                if active.phase != ItemStatus::PostProcessing {
                    active.phase = ItemStatus::PostProcessing;
                    item.status = ItemStatus::PostProcessing;
                    if let Progress::Playlist {
                        current_percent, ..
                    } = &mut item.progress
                    {
                        *current_percent = 100.0;
                    }
                    let _ = self.save(&item);
                }
            }
        }
    }

    fn playlist_entry(
        self: &Arc<Self>,
        engine: &EnginePaths,
        disk: &mut DownloadPaths,
        item: &QueueItem,
        entry: &PlaylistEntry,
        index: usize,
        zip_mode: bool,
        cancel: &AtomicBool,
    ) -> Result<single::Completed, AppError> {
        let observed = Arc::clone(self);
        let id = item.id.clone();
        let clock = Arc::new(Mutex::new(Instant::now() - Duration::from_secs(1)));
        let observe: Arc<dyn Fn(single::Observation) + Send + Sync> =
            Arc::new(move |signal| observed.observe_playlist(&id, signal, &clock));
        let mut persist = |paths: &DownloadPaths| {
            self.db()?
                .put_download_paths(paths)
                .map_err(|error| failure(error.to_string()))
        };
        let (read_lease, _guard, probation) =
            updater::begin_invocation(&self.app_data).map_err(failure)?;
        let mut broken = false;
        let first = single::run_playlist_entry_classified(
            engine,
            &self.supervisor,
            disk,
            &self.app_data,
            &item.id,
            &item.request,
            entry,
            index,
            item.title.as_deref().unwrap_or(""),
            cancel,
            Arc::clone(&observe),
            &mut persist,
            &mut broken,
            zip_mode,
        );
        if broken && !cancel.load(Ordering::SeqCst) && probation.is_some() {
            drop(read_lease);
            let fallback = match updater::slot().write() {
                Ok(write_lease) => self.resources.as_ref().map(|resources| {
                    updater::restore_baseline_locked(
                        &self.app_data,
                        resources,
                        probation.as_deref().unwrap(),
                        &write_lease,
                    )
                }),
                Err(_) => Some(Err("engine slot poisoned".into())),
            };
            match fallback {
                Some(Ok(_)) => match updater::slot().read() {
                    Ok(_retry_lease) => single::run_playlist_entry(
                        engine,
                        &self.supervisor,
                        disk,
                        &self.app_data,
                        &item.id,
                        &item.request,
                        entry,
                        index,
                        item.title.as_deref().unwrap_or(""),
                        cancel,
                        observe,
                        &mut persist,
                        zip_mode,
                    ),
                    Err(_) => Err(failure("engine slot poisoned")),
                },
                Some(Err(reason)) => Err(AppError::new(ErrorCode::EngineMissing, Some(reason))),
                None => first,
            }
        } else {
            if !broken && !cancel.load(Ordering::SeqCst) {
                if let Some(version) = probation.as_deref() {
                    let _ = updater::mark_good(&self.app_data, version);
                }
            }
            first
        }
    }

    fn run_playlist(self: Arc<Self>, item: QueueItem, cancel: Arc<AtomicBool>) {
        let id = item.id.clone();
        if let Err(error) = self.process_playlist(&id, &cancel) {
            if let Ok(mut control) = self.control.lock() {
                if !control.closing {
                    if let Ok(mut current) = self.item(&id) {
                        if matches!(current.status, ItemStatus::Done | ItemStatus::Failed) {
                            // A failed settlement can be retried by terminal recovery on reopen.
                            crate::diagnostics::log_warn(
                                "queue",
                                format!("playlist settlement deferred: {error:?}"),
                            );
                        } else {
                            let zip_enabled = self
                                .db()
                                .ok()
                                .and_then(|db| db.get_playlist_state(&id).ok().flatten())
                                .is_some_and(|state| state.zip_enabled);
                            if zip_enabled
                                || matches!(
                                    error.code,
                                    ErrorCode::DiskFull | ErrorCode::PermissionDenied
                                )
                            {
                                cancel.store(true, Ordering::SeqCst);
                                if let Ok(disk) = self.playlist_paths(&id) {
                                    if let Ok(zip) = ZipOutput::open(
                                        &disk.output_dir,
                                        &disk.work_dir,
                                        current.title.as_deref().unwrap_or("playlist"),
                                    ) {
                                        let _ = zip.remove_owned();
                                    } else {
                                        let _ = ZipOutput::remove_unrecoverable_pending(
                                            &disk.output_dir,
                                            &disk.work_dir,
                                        );
                                    }
                                    let _ = disk.clean_owned(&self.app_data);
                                }
                                current.status = ItemStatus::Failed;
                                current.error = Some(error.clone());
                                if self.save(&current).is_ok()
                                    && self.db().is_ok_and(|mut db| {
                                        db.settle_queue_item(&id, TerminalOutcome::Failed(error))
                                            .is_ok()
                                    })
                                {
                                    (self.emit)(QueueEvent::NotificationsChanged);
                                    (self.emit)(QueueEvent::Removed(id.clone()));
                                }
                                control.active = None;
                                drop(control);
                                let _ = self.kick();
                                return;
                            }
                            let successful_files = match current.progress {
                                Progress::Playlist { done, .. } => done,
                                _ => 0,
                            };
                            current.status = if successful_files > 0 {
                                ItemStatus::Done
                            } else {
                                ItemStatus::Failed
                            };
                            current.error = Some(error.clone());
                            let outcome = if successful_files > 0 {
                                TerminalOutcome::Completed { successful_files }
                            } else {
                                TerminalOutcome::Failed(error)
                            };
                            if self.save(&current).is_ok()
                                && self
                                    .db()
                                    .is_ok_and(|mut db| db.settle_queue_item(&id, outcome).is_ok())
                            {
                                if successful_files > 0 {
                                    (self.emit)(QueueEvent::HistoryChanged);
                                }
                                (self.emit)(QueueEvent::NotificationsChanged);
                                (self.emit)(QueueEvent::Removed(id.clone()));
                            }
                        }
                    }
                }
            }
        }
        if let Ok(mut control) = self.control.lock() {
            control.active = None;
        }
        let _ = self.kick();
    }

    fn process_playlist(self: &Arc<Self>, id: &str, cancel: &AtomicBool) -> Result<(), AppError> {
        let state = self
            .db()?
            .get_playlist_state(id)
            .map_err(|error| failure(error.to_string()))?
            .ok_or_else(|| failure("playlist state missing"))?;
        let snapshot = state
            .snapshot
            .ok_or_else(|| failure("playlist snapshot missing"))?;
        let mut disk = self.playlist_paths(id)?;
        let engine = self
            .engine
            .as_ref()
            .ok_or_else(|| failure("desktop engine unavailable"))?;
        let mut archive = state
            .zip_enabled
            .then(|| {
                ZipOutput::open(
                    &disk.output_dir,
                    &disk.work_dir,
                    self.item(id)?.title.as_deref().unwrap_or("playlist"),
                )
                .map_err(single::io_error)
            })
            .transpose()?;
        let mut next_index = snapshot.next_index;
        if let Some(zip) = &archive {
            // The archive journal can be one commit ahead of SQLite if the app
            // exited between the verified ZIP append and the progress write.
            while zip
                .committed_entries()
                .iter()
                .any(|entry| entry.index == next_index)
            {
                let mut current = self.item(id)?;
                if let Progress::Playlist {
                    done,
                    current_title,
                    current_percent,
                    ..
                } = &mut current.progress
                {
                    *done += 1;
                    *current_title = snapshot
                        .entries
                        .get(next_index + 1)
                        .map(|entry| entry.title.clone());
                    *current_percent = 0.0;
                }
                current.status = ItemStatus::Downloading;
                if !self
                    .db()?
                    .advance_playlist(&current, next_index)
                    .map_err(|error| failure(error.to_string()))?
                {
                    return Err(failure("playlist row was removed"));
                }
                let committed_dir = disk.work_dir.join(format!("entry-{next_index}"));
                if committed_dir.exists() {
                    std::fs::remove_dir_all(committed_dir)
                        .map_err(|cause| zip_failure("committed entry cleanup", cause))?;
                }
                (self.emit)(QueueEvent::Updated(current));
                next_index += 1;
            }
        }
        for index in next_index..snapshot.entries.len() {
            {
                let mut control = self
                    .control
                    .lock()
                    .map_err(|_| failure("queue control lock poisoned"))?;
                if let Some(active) = control.active.as_mut().filter(|active| active.id == id) {
                    active.phase = ItemStatus::Downloading;
                }
            }
            let mut current = self.item(id)?;
            current.status = ItemStatus::Downloading;
            if let Progress::Playlist {
                current_title,
                current_percent,
                ..
            } = &mut current.progress
            {
                *current_title = Some(snapshot.entries[index].title.clone());
                *current_percent = 0.0;
            }
            self.save(&current)?;
            let result = self.playlist_entry(
                engine,
                &mut disk,
                &current,
                &snapshot.entries[index],
                index,
                state.zip_enabled,
                cancel,
            );
            let result = match (archive.as_mut(), result) {
                (Some(zip), Ok(completed)) => {
                    {
                        let mut control = self
                            .control
                            .lock()
                            .map_err(|_| failure("queue control lock poisoned"))?;
                        let active = control
                            .active
                            .as_mut()
                            .filter(|active| active.id == id)
                            .ok_or_else(|| failure("active playlist missing"))?;
                        active.phase = ItemStatus::Packaging;
                        let mut current = self.item(id)?;
                        current.status = ItemStatus::Packaging;
                        self.save(&current)?;
                    }
                    zip.append_entry(index, &completed.title, &completed.path)
                        .map_err(|cause| zip_failure("ZIP append", cause))?;
                    std::fs::remove_dir_all(disk.work_dir.join(format!("entry-{index}")))
                        .map_err(|cause| zip_failure("entry cleanup", cause))?;
                    Ok(completed)
                }
                (Some(_), Err(error))
                    if !matches!(
                        error.code,
                        ErrorCode::DiskFull | ErrorCode::PermissionDenied
                    ) =>
                {
                    let entry_dir = disk.work_dir.join(format!("entry-{index}"));
                    if entry_dir.exists() {
                        std::fs::remove_dir_all(entry_dir).map_err(single::io_error)?;
                    }
                    Err(error)
                }
                (_, result) => result,
            };
            let mut control = self
                .control
                .lock()
                .map_err(|_| failure("queue control lock poisoned"))?;
            let closing = control.closing;
            let active = control
                .active
                .as_mut()
                .filter(|active| active.id == id)
                .ok_or_else(|| failure("active playlist missing"))?;
            if active.intent == Intent::Remove {
                if let Ok(completed) = &result {
                    let _ = std::fs::remove_file(&completed.path);
                }
                if let Some(zip) = &archive {
                    zip.remove_owned().map_err(single::io_error)?;
                }
                disk.clean_owned(&self.app_data)
                    .map_err(|error| failure(error.to_string()))?;
                if self
                    .db()?
                    .remove_queue_item(id)
                    .map_err(|error| failure(error.to_string()))?
                {
                    (self.emit)(QueueEvent::Removed(id.into()));
                }
                return Ok(());
            }
            let fatal = matches!(
                &result,
                Err(AppError {
                    code: ErrorCode::DiskFull | ErrorCode::PermissionDenied,
                    ..
                })
            );
            if (closing || active.intent == Intent::Pause) && result.is_err() && !fatal {
                if !closing {
                    let mut current = self.item(id)?;
                    current.status = ItemStatus::Paused;
                    self.save(&current)?;
                }
                return Ok(());
            }
            let pause_after_entry = closing || active.intent == Intent::Pause;
            let next_status = if pause_after_entry {
                ItemStatus::Paused
            } else {
                ItemStatus::Downloading
            };
            active.phase = next_status;
            let mut current = self.item(id)?;
            if fatal {
                return Err(result.err().expect("fatal result is an error"));
            }
            if let Progress::Playlist {
                done,
                failed,
                current_title,
                current_percent,
                ..
            } = &mut current.progress
            {
                if result.is_ok() {
                    *done += 1
                } else {
                    *failed += 1
                }
                *current_title = snapshot
                    .entries
                    .get(index + 1)
                    .map(|entry| entry.title.clone());
                *current_percent = 0.0;
            }
            current.status = next_status;
            if !self
                .db()?
                .advance_playlist(&current, index)
                .map_err(|error| failure(error.to_string()))?
            {
                return Err(failure("playlist row was removed"));
            }
            (self.emit)(QueueEvent::Updated(current));
            if pause_after_entry {
                return Ok(());
            }
        }
        let control = self
            .control
            .lock()
            .map_err(|_| failure("queue control lock poisoned"))?;
        if control
            .active
            .as_ref()
            .is_some_and(|active| active.id == id && active.intent == Intent::Remove)
        {
            if let Some(zip) = &archive {
                zip.remove_owned().map_err(single::io_error)?;
            }
            disk.clean_owned(&self.app_data)
                .map_err(|error| failure(error.to_string()))?;
            if self
                .db()?
                .remove_queue_item(id)
                .map_err(|error| failure(error.to_string()))?
            {
                (self.emit)(QueueEvent::Removed(id.into()));
            }
            return Ok(());
        }
        if let Some(zip) = archive.as_mut() {
            // ZIP publication happens after every entry has reached a durable
            // SQLite boundary. A restart after rename can repeat this safely.
            zip.finalize().map_err(single::io_error)?;
        }
        let mut current = self.item(id)?;
        let Progress::Playlist {
            done,
            failed,
            current_title,
            current_percent,
            ..
        } = &mut current.progress
        else {
            return Err(failure("playlist progress missing"));
        };
        *current_title = None;
        *current_percent = 100.0;
        let (done, failed) = (*done, *failed);
        current.error = (failed > 0).then(|| {
            let mut error = failure(format!("playlist_summary:{done}:{failed}"));
            error.detail = Some(format!("playlist_summary:{done}:{failed}"));
            error
        });
        current.status = if done > 0 {
            ItemStatus::Done
        } else {
            ItemStatus::Failed
        };
        self.save(&current)?;
        let outcome = if done > 0 {
            TerminalOutcome::Completed {
                successful_files: done,
            }
        } else {
            TerminalOutcome::Failed(
                current
                    .error
                    .clone()
                    .unwrap_or_else(|| failure("empty playlist")),
            )
        };
        self.db()?
            .settle_queue_item(id, outcome)
            .map_err(|error| failure(error.to_string()))?;
        if done > 0 {
            (self.emit)(QueueEvent::HistoryChanged);
        }
        if failed > 0 {
            (self.emit)(QueueEvent::NotificationsChanged);
        }
        (self.emit)(QueueEvent::Removed(id.into()));
        drop(control);
        let _ = disk.clean_owned(&self.app_data);
        Ok(())
    }

    fn observe(
        &self,
        id: &str,
        observation: single::Observation,
        clock: &Mutex<(Instant, Instant)>,
    ) {
        let Ok(mut control) = self.control.lock() else {
            return;
        };
        if control.closing {
            return;
        }
        let Some(active) = control.active.as_mut().filter(|active| active.id == id) else {
            return;
        };
        if active.intent != Intent::Run {
            return;
        }
        let Ok(mut item) = self.item(id) else { return };
        match observation {
            single::Observation::Title(title) => {
                item.title = Some(title);
                let _ = self.save(&item);
            }
            single::Observation::Downloaded { percent, .. } => {
                if active.phase == ItemStatus::PostProcessing {
                    return;
                }
                let now = Instant::now();
                let Ok(mut times) = clock.lock() else { return };
                let phase_changed = active.phase != ItemStatus::Downloading;
                active.phase = ItemStatus::Downloading;
                item.status = ItemStatus::Downloading;
                item.progress = Progress::Single {
                    percent: percent as f32,
                };
                // UI events are capped at five per second; SQLite checkpoints are slower.
                if phase_changed || now.duration_since(times.1) >= Duration::from_secs(1) {
                    let _ = self.save(&item);
                    let finished = Instant::now();
                    times.1 = finished;
                    times.0 = finished;
                } else if now.duration_since(times.0) >= PROGRESS_THROTTLE {
                    (self.emit)(QueueEvent::Updated(item));
                    times.0 = Instant::now();
                }
            }
            single::Observation::PostProcessing => {
                if active.phase != ItemStatus::PostProcessing {
                    active.phase = ItemStatus::PostProcessing;
                    item.status = ItemStatus::PostProcessing;
                    if let Progress::Single { percent } = &mut item.progress {
                        *percent = 100.0;
                    }
                    let _ = self.save(&item);
                }
            }
        }
    }

    fn run(self: Arc<Self>, mut item: QueueItem, cancel: Arc<AtomicBool>) {
        let id = item.id.clone();
        let paths = self
            .db()
            .ok()
            .and_then(|db| db.get_download_paths(&id).ok().flatten());
        let result = if let (Some(engine), Some(mut disk)) = (self.engine.as_ref(), paths) {
            let clock = Arc::new(Mutex::new((
                Instant::now() - Duration::from_secs(1),
                Instant::now() - Duration::from_secs(1),
            )));
            let observe_self = Arc::clone(&self);
            let observed_id = id.clone();
            let observe: Arc<dyn Fn(single::Observation) + Send + Sync> =
                Arc::new(move |signal| observe_self.observe(&observed_id, signal, &clock));
            let mut persist = |record: &DownloadPaths| {
                self.db()?
                    .put_download_paths(record)
                    .map_err(|error| failure(error.to_string()))
            };
            let cached_info = self
                .analysis_cache
                .get()
                .and_then(|cache| cache.lookup_single_info(&item.request.url));
            let result = match updater::begin_invocation(&self.app_data) {
                Ok((read_lease, _probation_guard, probation)) => {
                    let mut broken = false;
                    let mut cache_invalidated = false;
                    let first = single::run_single_with_cache_classified(
                        engine,
                        &self.supervisor,
                        &mut disk,
                        &self.app_data,
                        &id,
                        &item.request,
                        cached_info.as_deref(),
                        &cancel,
                        Arc::clone(&observe),
                        &mut persist,
                        &mut cache_invalidated,
                        &mut broken,
                    );
                    if cache_invalidated {
                        if let Some(cache) = self.analysis_cache.get() {
                            cache.invalidate_single_info(&item.request.url);
                        }
                    }
                    if broken && !cancel.load(Ordering::SeqCst) && probation.is_some() {
                        drop(read_lease);
                        let fallback = match updater::slot().write() {
                            Ok(write_lease) => self.resources.as_ref().map(|resources| {
                                updater::restore_baseline_locked(
                                    &self.app_data,
                                    resources,
                                    probation.as_deref().unwrap(),
                                    &write_lease,
                                )
                            }),
                            Err(_) => Some(Err("engine slot poisoned".into())),
                        };
                        match fallback {
                            Some(Ok(_)) => {
                                let mut second_broken = false;
                                match updater::slot().read() {
                                    Ok(_retry_lease) => single::run_single_classified(
                                        engine,
                                        &self.supervisor,
                                        &mut disk,
                                        &self.app_data,
                                        &id,
                                        &item.request,
                                        &cancel,
                                        observe,
                                        &mut persist,
                                        &mut second_broken,
                                    ),
                                    Err(_) => Err(failure("engine slot poisoned")),
                                }
                            }
                            Some(Err(reason)) => {
                                Err(AppError::new(ErrorCode::EngineMissing, Some(reason)))
                            }
                            None => first,
                        }
                    } else {
                        if !broken && !cancel.load(Ordering::SeqCst) {
                            if let Some(version) = probation.as_deref() {
                                let _ = updater::mark_good(&self.app_data, version);
                            }
                        }
                        first
                    }
                }
                Err(reason) => Err(failure(reason)),
            };
            (result, Some(disk))
        } else {
            (
                Err(failure("download paths or desktop engine unavailable")),
                None,
            )
        };
        let Ok(mut control) = self.control.lock() else {
            return;
        };
        let intent = control
            .active
            .as_ref()
            .filter(|active| active.id == id)
            .map(|active| active.intent);
        if intent.is_none() {
            return;
        }
        let (outcome, disk) = result;
        if let Ok(current) = self.item(&id) {
            item = current;
        }
        if intent == Some(Intent::Remove) {
            let cleanup = (|| {
                if let Ok(completed) = &outcome {
                    match std::fs::remove_file(&completed.path) {
                        Ok(()) => (),
                        Err(error) if error.kind() == std::io::ErrorKind::NotFound => (),
                        Err(error) => return Err(error),
                    }
                }
                if let Some(disk) = &disk {
                    disk.clean_owned(&self.app_data)?;
                }
                Ok(())
            })();
            match cleanup {
                Ok(()) => match self.db().and_then(|mut db| {
                    db.remove_queue_item(&id)
                        .map_err(|error| failure(error.to_string()))
                }) {
                    Ok(true) => (self.emit)(QueueEvent::Removed(id.clone())),
                    other => {
                        item.status = ItemStatus::Paused;
                        item.error =
                            Some(failure(format!("could not remove queue row: {other:?}")));
                        let _ = self.save(&item);
                    }
                },
                Err(error) => {
                    item.status = ItemStatus::Paused;
                    item.error = Some(AppError::new(
                        ErrorCode::PermissionDenied,
                        Some(error.to_string()),
                    ));
                    let _ = self.save(&item);
                }
            }
        } else if (control.closing || intent == Some(Intent::Pause)) && outcome.is_err() {
            item.status = ItemStatus::Paused;
            if !control.closing {
                let _ = self.save(&item);
            }
        } else {
            match outcome {
                Ok(completed) => {
                    item.title = Some(completed.display_title);
                    item.status = ItemStatus::Done;
                    item.progress = Progress::Single { percent: 100.0 };
                    if self.save(&item).is_ok() {
                        let settled = self.db().is_ok_and(|mut db| {
                            db.settle_queue_item(
                                &id,
                                TerminalOutcome::Completed {
                                    successful_files: 1,
                                },
                            )
                            .is_ok()
                        });
                        if settled {
                            (self.emit)(QueueEvent::HistoryChanged);
                            (self.emit)(QueueEvent::Removed(id.clone()));
                        }
                    }
                    if let Some(disk) = &disk {
                        let _ = disk.clean_owned(&self.app_data);
                    }
                }
                Err(error) => {
                    item.status = ItemStatus::Failed;
                    item.error = Some(error.clone());
                    if self.save(&item).is_ok() {
                        let settled = self.db().is_ok_and(|mut db| {
                            db.settle_queue_item(&id, TerminalOutcome::Failed(error))
                                .is_ok()
                        });
                        if settled {
                            (self.emit)(QueueEvent::NotificationsChanged);
                            (self.emit)(QueueEvent::Removed(id.clone()));
                        }
                    }
                    if let Some(disk) = &disk {
                        let _ = disk.clean_owned(&self.app_data);
                    }
                }
            }
        }
        control.active = None;
        drop(control);
        let _ = self.kick();
    }

    pub fn pause(&self, id: &str) -> Result<(), AppError> {
        let mut control = self
            .control
            .lock()
            .map_err(|_| failure("queue control lock poisoned"))?;
        let Some(active) = control.active.as_mut().filter(|active| active.id == id) else {
            return Err(failure("item is not running"));
        };
        if active.phase != ItemStatus::Downloading || active.intent != Intent::Run {
            return Err(failure("pause is available only while downloading"));
        }
        active.intent = Intent::Pause;
        active.cancel.store(true, Ordering::SeqCst);
        Ok(())
    }

    pub fn resume(self: &Arc<Self>, id: &str) -> Result<(), AppError> {
        let _control = self
            .control
            .lock()
            .map_err(|_| failure("queue control lock poisoned"))?;
        let mut item = self.item(id)?;
        if item.status != ItemStatus::Paused {
            return Err(failure("only a paused item can continue"));
        }
        if self.engine.is_none() {
            return Err(AppError::new(
                ErrorCode::EngineMissing,
                Some("desktop engine unavailable".into()),
            ));
        }
        item.status = ItemStatus::Queued;
        item.error = None;
        self.save(&item)?;
        drop(_control);
        if let Err(error) = self.kick() {
            crate::diagnostics::log_warn(
                "queue",
                format!("could not start resumed queue item: {error:?}"),
            );
        }
        Ok(())
    }

    pub fn remove(self: &Arc<Self>, id: &str) -> Result<(), AppError> {
        let mut control = self
            .control
            .lock()
            .map_err(|_| failure("queue control lock poisoned"))?;
        if let Some(active) = control.active.as_mut().filter(|active| active.id == id) {
            active.intent = Intent::Remove;
            active.cancel.store(true, Ordering::SeqCst);
            return Ok(());
        }
        let item = self.item(id)?;
        let disk = if item.request.is_playlist {
            Some(self.playlist_paths(id)?)
        } else {
            self.db()?
                .get_download_paths(id)
                .map_err(|error| failure(error.to_string()))?
        };
        if let Some(disk) = disk {
            if item.request.is_playlist
                && self
                    .db()?
                    .get_playlist_state(id)
                    .map_err(|error| failure(error.to_string()))?
                    .is_some_and(|state| state.zip_enabled && state.snapshot.is_some())
            {
                ZipOutput::open(
                    &disk.output_dir,
                    &disk.work_dir,
                    item.title.as_deref().unwrap_or("playlist"),
                )
                .map_err(single::io_error)?
                .remove_owned()
                .map_err(single::io_error)?;
            }
            disk.clean_owned(&self.app_data)
                .map_err(|error| failure(error.to_string()))?;
        }
        self.db()?
            .remove_queue_item(id)
            .map_err(|error| failure(error.to_string()))?;
        (self.emit)(QueueEvent::Removed(id.into()));
        drop(control);
        if let Err(error) = self.kick() {
            crate::diagnostics::log_warn(
                "queue",
                format!("could not start next queue item: {error:?}"),
            );
        }
        Ok(())
    }

    pub fn close(&self) {
        let Ok(mut control) = self.control.lock() else {
            return;
        };
        control.closing = true;
        if let Some(active) = &control.active {
            if let Ok(mut item) = self.item(&active.id) {
                item.status = ItemStatus::Paused;
                let _ = self.save(&item);
            }
            active.cancel.store(true, Ordering::SeqCst);
        }
        self.supervisor.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::{Format, Quality};
    use crate::persistence::test_path;

    fn test_coordinator(
        db: Arc<Mutex<Database>>,
        root: &PathBuf,
    ) -> (Arc<QueueCoordinator>, Arc<Mutex<Vec<QueueEvent>>>) {
        let events = Arc::new(Mutex::new(Vec::new()));
        let recorded = Arc::clone(&events);
        let emit: Emit = Arc::new(move |event| {
            recorded.lock().unwrap().push(event);
        });
        let supervisor = Supervisor::install().unwrap();
        let coordinator = QueueCoordinator::new(
            db,
            None,
            supervisor,
            root.join("app_data"),
            None,
            root.join("downloads"),
            emit,
        );
        (coordinator, events)
    }

    #[test]
    fn single_progress_bursts_are_throttled_to_200ms_and_phase_changes_bypass_throttle() {
        let db_path = test_path();
        let root =
            std::env::temp_dir().join(format!("zownload-q-throttle-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let db = Arc::new(Mutex::new(Database::open_at(&db_path).unwrap()));
        let (coordinator, events) = test_coordinator(Arc::clone(&db), &root);

        let id = uuid::Uuid::new_v4().to_string();
        db.lock()
            .unwrap()
            .insert_queue_item(&QueueItem {
                id: id.clone(),
                request: DownloadRequest {
                    url: "https://example.com/single".into(),
                    format: Format::Mp3,
                    quality: Quality::Audio { bitrate: 128 },
                    is_playlist: false,
                },
                title: Some("Single".into()),
                thumbnail: None,
                status: ItemStatus::Queued,
                progress: Progress::Single { percent: 0.0 },
                error: None,
            })
            .unwrap();

        coordinator.control.lock().unwrap().active = Some(Active {
            id: id.clone(),
            cancel: Arc::new(AtomicBool::new(false)),
            phase: ItemStatus::Queued,
            intent: Intent::Run,
        });

        let clock = Mutex::new((
            Instant::now() - Duration::from_secs(2),
            Instant::now() - Duration::from_secs(2),
        ));
        for i in 1..=40 {
            coordinator.observe(
                &id,
                single::Observation::Downloaded {
                    bytes: i * 100,
                    total: 4000,
                    percent: (i as f64) * 2.0,
                },
                &clock,
            );
        }
        assert_eq!(
            events.lock().unwrap().len(),
            1,
            "rapid burst within 200ms should only emit the initial phase-change event"
        );

        thread::sleep(Duration::from_millis(215));
        for i in 41..=60 {
            coordinator.observe(
                &id,
                single::Observation::Downloaded {
                    bytes: i * 100,
                    total: 6000,
                    percent: 80.0 + (i - 40) as f64 * 0.5,
                },
                &clock,
            );
        }
        assert_eq!(
            events.lock().unwrap().len(),
            2,
            "second burst after 200ms should emit exactly one throttled update"
        );

        coordinator.observe(&id, single::Observation::PostProcessing, &clock);
        let recorded = events.lock().unwrap();
        assert_eq!(
            recorded.len(),
            3,
            "PostProcessing transition must bypass 200ms throttle"
        );
        assert!(matches!(
            &recorded[2],
            QueueEvent::Updated(item) if item.status == ItemStatus::PostProcessing
        ));

        drop(recorded);
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_file(&db_path);
    }

    #[test]
    fn playlist_progress_bursts_are_throttled_to_200ms() {
        let db_path = test_path();
        let root =
            std::env::temp_dir().join(format!("zownload-pl-throttle-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let db = Arc::new(Mutex::new(Database::open_at(&db_path).unwrap()));
        let (coordinator, events) = test_coordinator(Arc::clone(&db), &root);

        let id = uuid::Uuid::new_v4().to_string();
        db.lock()
            .unwrap()
            .insert_queue_item(&QueueItem {
                id: id.clone(),
                request: DownloadRequest {
                    url: "https://example.com/playlist".into(),
                    format: Format::Mp4,
                    quality: Quality::Max,
                    is_playlist: true,
                },
                title: Some("Playlist".into()),
                thumbnail: None,
                status: ItemStatus::Queued,
                progress: Progress::Playlist {
                    done: 0,
                    failed: 0,
                    total: 5,
                    current_title: Some("Entry 1".into()),
                    current_percent: 0.0,
                },
                error: None,
            })
            .unwrap();

        coordinator.control.lock().unwrap().active = Some(Active {
            id: id.clone(),
            cancel: Arc::new(AtomicBool::new(false)),
            phase: ItemStatus::Queued,
            intent: Intent::Run,
        });

        let clock = Mutex::new(Instant::now() - Duration::from_secs(2));
        for i in 1..=35 {
            coordinator.observe_playlist(
                &id,
                single::Observation::Downloaded {
                    bytes: i * 100,
                    total: 4000,
                    percent: (i as f64) * 2.0,
                },
                &clock,
            );
        }
        assert_eq!(events.lock().unwrap().len(), 1);

        thread::sleep(Duration::from_millis(215));
        for i in 36..=50 {
            coordinator.observe_playlist(
                &id,
                single::Observation::Downloaded {
                    bytes: i * 100,
                    total: 5000,
                    percent: 70.0 + (i - 35) as f64,
                },
                &clock,
            );
        }
        assert_eq!(events.lock().unwrap().len(), 2);

        coordinator.observe_playlist(&id, single::Observation::PostProcessing, &clock);
        assert_eq!(events.lock().unwrap().len(), 3);

        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_file(&db_path);
    }

    #[test]
    fn kick_sets_expanded_playlist_to_downloading() {
        let db_path = test_path();
        let root = std::env::temp_dir().join(format!("zownload-pl-kick-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let db = Arc::new(Mutex::new(Database::open_at(&db_path).unwrap()));
        let events = Arc::new(Mutex::new(Vec::new()));
        let recorded = Arc::clone(&events);
        let emit: Emit = Arc::new(move |event| {
            recorded.lock().unwrap().push(event);
        });
        let supervisor = Supervisor::install().unwrap();
        let coordinator = QueueCoordinator::new(
            Arc::clone(&db),
            Some(EnginePaths {
                yt_dlp: root.join("missing-ytdlp"),
                ffmpeg: root.join("missing-ffmpeg"),
                quickjs: root.join("missing-qjs"),
                #[cfg(target_os = "macos")]
                ffprobe: root.join("missing-ffprobe"),
                cache_dir: None,
            }),
            supervisor,
            root.join("app_data"),
            None,
            root.join("downloads"),
            emit,
        );

        let id = uuid::Uuid::new_v4().to_string();
        {
            let mut guard = db.lock().unwrap();
            guard
                .insert_queue_item_with_options(
                    &QueueItem {
                        id: id.clone(),
                        request: DownloadRequest {
                            url: "https://example.com/playlist".into(),
                            format: Format::Mp3,
                            quality: Quality::Max,
                            is_playlist: true,
                        },
                        title: Some("Playlist".into()),
                        thumbnail: None,
                        status: ItemStatus::Queued,
                        progress: Progress::Playlist {
                            done: 0,
                            failed: 0,
                            total: 1,
                            current_title: Some("Track 1".into()),
                            current_percent: 0.0,
                        },
                        error: None,
                    },
                    None,
                    Some(false),
                )
                .unwrap();
            guard
                .save_playlist_snapshot(
                    &id,
                    "Playlist",
                    &crate::playlist::PlaylistSnapshot {
                        entries: vec![PlaylistEntry {
                            title: "Track 1".into(),
                            url: "https://example.com/1".into(),
                        }],
                        next_index: 0,
                    },
                )
                .unwrap();
        }

        coordinator.kick().unwrap();
        assert!(matches!(
            events.lock().unwrap().first(),
            Some(QueueEvent::Updated(item)) if item.id == id && item.status == ItemStatus::Downloading
        ));

        thread::sleep(Duration::from_millis(50));
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_file(&db_path);
    }
}
