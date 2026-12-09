//! `ExFAT` sources: a disk image the user picked (DECISION-021), or a partition
//! opened read-only after a password prompt (DECISION-022).
//!
//! The webview supplies only a disk id. Image paths and device handles are held
//! in [`VolumeState`].

use std::fs::File;
use std::io::{Read, Seek};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use fileresque_core::{
    error::AppError,
    types::{DiskInfo, DriveType, FileSystem},
};
use fileresque_disk::exfat::{is_free, ExFat};
use fileresque_disk::sector::SectorReader;
use fileresque_recovery::{engine::ExtentReader, probability::BlockProbe};
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;
use tokio::sync::oneshot;

/// `DiskInfo.id` of the opened disk image.
pub const IMAGE_ID: &str = "image";

/// The read-only handle of one scanned partition.
struct Device {
    id: String,
    handle: Arc<File>,
    size: u64,
}

/// Open sources. Managed by Tauri.
#[derive(Default)]
pub struct VolumeState {
    image: Mutex<Option<PathBuf>>,
    device: Mutex<Option<Device>>,
    /// Id of the disk being scanned, recorded by the backend.
    scanned: Mutex<Option<String>>,
}

fn lock<T>(mutex: &Mutex<T>) -> Result<MutexGuard<'_, T>, AppError> {
    mutex
        .lock()
        .map_err(|_| AppError::Internal("volume state lock poisoned".to_string()))
}

impl VolumeState {
    /// The source behind `disk_id`; `None` for a device that has no open handle.
    ///
    /// # Errors
    ///
    /// - [`AppError::DiskNotFound`] if the image is requested but none is open
    /// - [`AppError::Internal`] if a state lock is poisoned
    pub fn resolve(&self, disk_id: &str) -> Result<Option<VolumeSource>, AppError> {
        if disk_id == IMAGE_ID {
            let path = lock(&self.image)?.clone();
            return path
                .map(|p| Some(VolumeSource::Image(p)))
                .ok_or_else(|| AppError::DiskNotFound(disk_id.to_string()));
        }
        Ok(lock(&self.device)?
            .as_ref()
            .filter(|d| d.id == disk_id)
            .map(|d| VolumeSource::Device(Arc::clone(&d.handle), d.size)))
    }

    /// Keep `handle` as the open device, replacing any previous one.
    ///
    /// # Errors
    ///
    /// [`AppError::Internal`] if the state lock is poisoned.
    pub fn attach_device(
        &self,
        disk_id: &str,
        handle: File,
        size: u64,
    ) -> Result<VolumeSource, AppError> {
        let handle = Arc::new(handle);
        *lock(&self.device)? = Some(Device {
            id: disk_id.to_string(),
            handle: Arc::clone(&handle),
            size,
        });
        Ok(VolumeSource::Device(handle, size))
    }

    /// Start over for a scan of `disk_id`: drop the open device, so a re-plugged
    /// disk is never read through it, and record what is being scanned.
    ///
    /// # Errors
    ///
    /// [`AppError::Internal`] if a state lock is poisoned.
    pub fn begin_scan(&self, disk_id: &str) -> Result<(), AppError> {
        *lock(&self.device)? = None;
        *lock(&self.scanned)? = (disk_id != IMAGE_ID).then(|| disk_id.to_string());
        Ok(())
    }

    /// The disk being scanned; `None` for an image or before any scan.
    ///
    /// # Errors
    ///
    /// [`AppError::Internal`] if the state lock is poisoned.
    pub fn scanned(&self) -> Result<Option<String>, AppError> {
        Ok(lock(&self.scanned)?.clone())
    }
}

/// Something holding an `ExFAT` volume.
#[derive(Clone)]
pub enum VolumeSource {
    /// A disk image file.
    Image(PathBuf),
    /// A raw partition handle and its size in bytes.
    Device(Arc<File>, u64),
}

/// Seekable byte source of a volume.
pub trait Source: Read + Seek + Send {}
impl<T: Read + Seek + Send> Source for T {}

impl VolumeSource {
    fn reader(&self) -> Result<Box<dyn Source>, AppError> {
        Ok(match self {
            Self::Image(path) => Box::new(File::open(path)?),
            Self::Device(handle, size) => Box::new(SectorReader::new(Arc::clone(handle), *size)),
        })
    }
}

/// An opened volume, usable as both recovery source and probability probe.
pub struct ExFatVolume {
    pub volume: ExFat<Box<dyn Source>>,
    bitmap: Option<Vec<u8>>,
}

impl ExFatVolume {
    /// Open `source` read-only.
    ///
    /// # Errors
    ///
    /// - [`AppError::Io`] if it cannot be read
    /// - [`AppError::UnsupportedFilesystem`] if it is not an `ExFAT` volume
    pub fn open(source: &VolumeSource) -> Result<Self, AppError> {
        let mut volume = ExFat::open(source.reader()?)?;
        let bitmap = volume.allocation_bitmap();
        Ok(Self { volume, bitmap })
    }
}

impl ExtentReader for ExFatVolume {
    fn block_size(&self) -> u64 {
        self.volume.cluster_size()
    }

    fn read_block(&mut self, block_addr: u64) -> Result<Vec<u8>, AppError> {
        self.volume.read_cluster(block_addr)
    }
}

impl BlockProbe for ExFatVolume {
    fn block_size(&self) -> u64 {
        self.volume.cluster_size()
    }

    fn is_free(&mut self, block_addr: u64) -> Result<Option<bool>, AppError> {
        Ok(self.bitmap.as_deref().and_then(|b| is_free(b, block_addr)))
    }

    fn read_head(&mut self, block_addr: u64, len: usize) -> Result<Vec<u8>, AppError> {
        self.volume.read_head(block_addr, len)
    }
}

/// Check that `path` is an `ExFAT` image and describe it as a disk.
fn describe(path: &Path) -> Result<DiskInfo, AppError> {
    ExFatVolume::open(&VolumeSource::Image(path.to_path_buf()))?;
    let display_name = path.file_name().map_or_else(
        || "Disk image".to_string(),
        |n| n.to_string_lossy().into_owned(),
    );
    Ok(DiskInfo {
        id: IMAGE_ID.to_string(),
        display_name,
        size_bytes: std::fs::metadata(path)?.len(),
        drive_type: DriveType::Virtual,
        filesystem: FileSystem::ExFAT,
        mount_points: vec![],
        encrypted: false,
        trim_enabled: false,
        serial: None,
    })
}

/// Pick an `ExFAT` disk image. `Ok(None)` when the user cancels.
///
/// # Errors
///
/// - [`AppError::UnsupportedFilesystem`] if the file is not an `ExFAT` image
/// - [`AppError::Io`] if it cannot be read
/// - [`AppError::Internal`] on dialog or task failure
#[tauri::command]
pub async fn open_disk_image(
    app: AppHandle,
    state: State<'_, VolumeState>,
) -> Result<Option<DiskInfo>, AppError> {
    let (tx, rx) = oneshot::channel();
    app.dialog().file().pick_file(move |picked| {
        let _ = tx.send(picked);
    });
    let picked = rx
        .await
        .map_err(|e| AppError::Internal(format!("dialog channel closed: {e}")))?;
    let Some(picked) = picked else {
        return Ok(None);
    };
    let path = picked
        .into_path()
        .map_err(|e| AppError::Internal(format!("unusable image path: {e}")))?;

    let candidate = path.clone();
    let info = tokio::task::spawn_blocking(move || describe(&candidate))
        .await
        .map_err(|e| AppError::Internal(format!("spawn_blocking join error: {e}")))??;
    *lock(&state.image)? = Some(path);
    Ok(Some(info))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_maps_only_the_image_id() {
        let state = VolumeState::default();
        assert!(matches!(state.resolve("disk2"), Ok(None)));
        assert!(state.resolve(IMAGE_ID).is_err(), "nothing opened yet");

        // JUSTIFIED: test-only; a fresh mutex cannot be poisoned
        *state.image.lock().expect("unpoisoned") = Some(PathBuf::from("/tmp/a.img"));
        assert!(matches!(
            state.resolve(IMAGE_ID),
            Ok(Some(VolumeSource::Image(_)))
        ));
        assert!(matches!(state.resolve("/tmp/a.img"), Ok(None)));
    }

    #[test]
    fn device_handle_is_tied_to_its_id_until_forgotten() -> Result<(), AppError> {
        let path = std::env::temp_dir().join(format!("fr_device_{}", std::process::id()));
        std::fs::write(&path, [0u8; 8192])?;
        let state = VolumeState::default();
        let source = state.attach_device("disk8s2", File::open(&path)?, 8192)?;
        std::fs::remove_file(&path)?;

        assert!(matches!(
            ExFatVolume::open(&source),
            Err(AppError::UnsupportedFilesystem(_))
        ));
        assert!(matches!(
            state.resolve("disk8s2")?,
            Some(VolumeSource::Device(_, 8192))
        ));
        assert!(state.resolve("disk8s1")?.is_none(), "other partition");
        state.begin_scan("disk9")?;
        assert!(state.resolve("disk8s2")?.is_none(), "forgotten");
        assert_eq!(state.scanned()?.as_deref(), Some("disk9"));
        state.begin_scan(IMAGE_ID)?;
        assert_eq!(state.scanned()?, None);
        Ok(())
    }

    #[test]
    fn describe_rejects_files_that_are_not_exfat() {
        let path = std::env::temp_dir().join(format!("fr_not_exfat_{}", std::process::id()));
        // JUSTIFIED: test-only; the temp directory is writable
        std::fs::write(&path, [0u8; 1024]).expect("write temp file");
        let result = describe(&path);
        let _ = std::fs::remove_file(&path);
        assert!(matches!(result, Err(AppError::UnsupportedFilesystem(_))));
    }
}
