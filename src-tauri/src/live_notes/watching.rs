//! Hears of changes to the open files outside every workspace, whose folders
//! nothing else watches.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use open_notes::{NoteId, ViewId};

use super::locked;

/// A program may write a file in several goes. It is read once they stop, or
/// after a while where something in the folder never does.
const QUIET: Duration = Duration::from_millis(150);
const LONGEST: Duration = Duration::from_secs(1);

/// Told of each file that changed.
type Changed = dyn Fn(&Path) + Send;

pub(super) struct Watching(Mutex<Watched>);

struct Watched {
    /// Made with the first file: most runs have none.
    watcher: Option<RecommendedWatcher>,
    changed: Option<Box<Changed>>,
    /// The folder of each view's file.
    folders: BTreeMap<(NoteId, ViewId), PathBuf>,
}

impl Watching {
    pub(super) fn new(changed: impl Fn(&Path) + Send + 'static) -> Self {
        Self(Mutex::new(Watched { watcher: None, changed: Some(Box::new(changed)), folders: BTreeMap::new() }))
    }

    /// `file` is shown by this view until it has `left`.
    pub(super) fn shows(&self, view: (NoteId, ViewId), file: &Path) {
        let Some(folder) = file.parent() else { return };
        let mut watched = locked(&self.0);
        if !watched.folders.values().any(|other| other == folder) {
            let started = watched.watcher().and_then(|watcher| watcher.watch(folder, RecursiveMode::NonRecursive));
            if let Err(error) = started {
                eprintln!("live note: changes in {} are seen only when a window comes to the front: {error}", folder.display());
                return;
            }
        }
        watched.folders.insert(view, folder.to_owned());
    }

    pub(super) fn left(&self, view: (NoteId, ViewId)) {
        let mut watched = locked(&self.0);
        let Some(folder) = watched.folders.remove(&view) else { return };
        if watched.folders.values().any(|other| *other == folder) {
            return;
        }
        if let Some(watcher) = &mut watched.watcher {
            // It fails only where nothing is watched, as when the folder is gone.
            let _ = watcher.unwatch(&folder);
        }
    }
}

impl Watched {
    fn watcher(&mut self) -> notify::Result<&mut RecommendedWatcher> {
        if let Some(changed) = self.changed.take() {
            let (sender, paths) = channel();
            self.watcher = Some(notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
                for path in event.map(|event| event.paths).unwrap_or_default() {
                    let _ = sender.send(path);
                }
            })?);
            std::thread::spawn(move || tell_once_quiet(&paths, &changed));
        }
        self.watcher.as_mut().ok_or_else(|| notify::Error::generic("there is no watcher"))
    }
}

/// Until the watcher, which has the sender, is gone.
fn tell_once_quiet(paths: &Receiver<PathBuf>, changed: &Changed) {
    while let Ok(first) = paths.recv() {
        let mut files = BTreeSet::from([first]);
        let started = Instant::now();
        while started.elapsed() < LONGEST {
            let Ok(next) = paths.recv_timeout(QUIET) else { break };
            files.insert(next);
        }
        files.iter().for_each(|file| changed(file));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_is_told_while_another_file_never_stops() {
        let (sender, paths) = channel();
        let (told, heard) = channel();
        std::thread::spawn(move || tell_once_quiet(&paths, &move |file: &Path| told.send(file.to_owned()).unwrap()));
        sender.send(PathBuf::from("letter.md")).unwrap();
        let busy = std::thread::spawn(move || {
            for _ in 0..60 {
                let _ = sender.send(PathBuf::from("busy.log"));
                std::thread::sleep(Duration::from_millis(50));
            }
        });
        let first = [heard.recv().unwrap(), heard.recv().unwrap()];
        assert!(!busy.is_finished());
        assert_eq!(first, [PathBuf::from("busy.log"), PathBuf::from("letter.md")]);
        busy.join().unwrap();
    }
}
