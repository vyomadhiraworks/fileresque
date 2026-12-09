pub mod reader;
pub mod scanner;
pub mod spaceman;
pub mod structs;

#[cfg(test)]
mod image_tests;

use fileresque_core::{error::AppError, types::DeletedFileEntry};
use tokio::sync::mpsc;

use crate::sector::raw_device_path;

use reader::BlockReader;
use scanner::{omap_lookup, parse_apfs_superblock, parse_nx_superblock, walk_fs_btree};

/// Async entry point: scan an APFS container for deleted file entries.
///
/// `disk_id` is the OS-assigned identifier from [`DiskInfo`] (e.g. `"disk0"`).
/// Results are sent through `tx`; the channel is closed when scanning
/// completes or an unrecoverable error occurs.
///
/// Disk I/O is executed on a blocking thread via `spawn_blocking`.
///
/// # Errors
///
/// - [`AppError::PermissionDenied`] if Full Disk Access is not granted
/// - [`AppError::Internal`] for parse failures or `spawn_blocking` panics
pub async fn scan_apfs(
    disk_id: String,
    tx: mpsc::Sender<DeletedFileEntry>,
) -> Result<(), AppError> {
    tokio::task::spawn_blocking(move || scan_apfs_sync(&disk_id, &tx))
        .await
        .map_err(|e| AppError::Internal(format!("spawn_blocking panic: {e}")))?
}

/// Synchronous APFS scan — called from [`scan_apfs`] via `spawn_blocking`.
///
/// Opens `/dev/rdiskN`, reads the container superblock, then walks each APFS
/// volume's file-system B-tree collecting deleted inode records.
///
/// # Errors
///
/// - [`AppError::PermissionDenied`] if the raw device cannot be opened
/// - [`AppError::Internal`] on malformed on-disk structures
pub fn scan_apfs_sync(disk_id: &str, tx: &mpsc::Sender<DeletedFileEntry>) -> Result<(), AppError> {
    let raw_device = raw_device_path(disk_id)?;
    let mut reader = BlockReader::open(&raw_device)?;

    // Block 0 is always the container superblock
    let block0 = reader.read_block(0)?;
    let nx_sb = parse_nx_superblock(&block0)?;

    // Update the reader's block size from the parsed superblock
    reader.block_size = nx_sb.block_size;

    for &fs_oid in &nx_sb.fs_oids {
        if let Err(e) = scan_volume(&mut reader, &nx_sb, fs_oid, tx) {
            // Log individual volume failures but continue with remaining volumes
            eprintln!("[FileResque] APFS volume OID {fs_oid} scan error: {e}");
        }
    }

    Ok(())
}

/// Scan a single APFS volume identified by `fs_oid`.
fn scan_volume(
    reader: &mut BlockReader,
    nx_sb: &structs::NxSuperblock,
    fs_oid: u64,
    tx: &mpsc::Sender<DeletedFileEntry>,
) -> Result<(), AppError> {
    // Resolve volume superblock block address from container OMap
    let vol_block = omap_lookup(reader, nx_sb.omap_oid, fs_oid)?;
    let vol_buf = reader.read_block(vol_block)?;
    let apfs_sb = parse_apfs_superblock(&vol_buf)?;

    // Resolve root FS B-tree block address from volume OMap
    let root_block = omap_lookup(reader, apfs_sb.omap_oid, apfs_sb.root_tree_oid)?;

    walk_fs_btree(reader, root_block, tx)
}
