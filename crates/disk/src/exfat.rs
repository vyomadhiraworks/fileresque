//! ExFAT deleted-file scanner (P6-T01). Pure parsing over any `Read + Seek`
//! source whose first byte is the volume boot sector.
//!
//! Deleting a file on ExFAT clears the in-use bit on its directory entries; the
//! name, size and first cluster usually survive. Extents reported here are
//! **cluster numbers**, read back with [`ExFat::read_cluster`].
//!
//! Every value read from the volume is untrusted: cluster numbers are range
//! checked, chains and directories are bounded, and directory loops are broken.

use std::collections::HashSet;
use std::io::{Read, Seek, SeekFrom};

use fileresque_core::{
    error::AppError,
    types::{DeletedFileEntry, FileSystem},
};

const ENTRY_LEN: usize = 32;
/// Directory size limit from the ExFAT specification.
const MAX_DIR_BYTES: u64 = 256 * 1024 * 1024;
const MAX_PATH_BYTES: usize = 4096;
const END_OF_CHAIN: u32 = 0xFFFF_FFFF;
const IN_USE: u8 = 0x80;
const TYPE_BITMAP: u8 = 0x81;
const TYPE_FILE: u8 = 0x85;
const TYPE_STREAM: u8 = 0xC0;
const TYPE_NAME: u8 = 0xC1;
const ATTR_DIRECTORY: u16 = 0x10;
const FLAG_NO_FAT_CHAIN: u8 = 0x02;

/// An opened ExFAT volume.
pub struct ExFat<R> {
    src: R,
    /// Bytes available in `src`; no file can be larger.
    src_len: u64,
    cluster_size: u64,
    fat_offset: u64,
    heap_offset: u64,
    cluster_count: u32,
    root_cluster: u32,
}

/// One parsed file or directory entry set.
struct EntrySet {
    /// Byte position of the primary entry within its directory.
    position: usize,
    deleted: bool,
    is_dir: bool,
    name: String,
    first_cluster: u32,
    len: u64,
    contiguous: bool,
}

/// A directory waiting to be walked.
struct Dir {
    clusters: Vec<u32>,
    first_cluster: u32,
    deleted: bool,
    path: String,
}

fn le_u16(buf: &[u8], at: usize) -> u16 {
    buf.get(at..at + 2)
        .and_then(|b| b.try_into().ok())
        .map_or(0, u16::from_le_bytes)
}

fn le_u32(buf: &[u8], at: usize) -> u32 {
    buf.get(at..at + 4)
        .and_then(|b| b.try_into().ok())
        .map_or(0, u32::from_le_bytes)
}

fn le_u64(buf: &[u8], at: usize) -> u64 {
    buf.get(at..at + 8)
        .and_then(|b| b.try_into().ok())
        .map_or(0, u64::from_le_bytes)
}

fn unsupported() -> AppError {
    AppError::UnsupportedFilesystem("not an ExFAT volume".to_string())
}

/// Whether the allocation bitmap marks `cluster` as unused. `None` when the
/// cluster lies outside the bitmap.
#[must_use]
pub fn is_free(bitmap: &[u8], cluster: u64) -> Option<bool> {
    let index = cluster.checked_sub(2)?;
    let byte = bitmap.get(usize::try_from(index / 8).ok()?)?;
    Some(byte & (1 << (index % 8)) == 0)
}

impl<R: Read + Seek> ExFat<R> {
    /// Parse the boot sector at the start of `src`.
    ///
    /// # Errors
    ///
    /// - [`AppError::UnsupportedFilesystem`] if this is not a valid ExFAT volume
    /// - [`AppError::Io`] if the boot sector cannot be read
    pub fn open(mut src: R) -> Result<Self, AppError> {
        let mut boot = [0u8; 512];
        src.seek(SeekFrom::Start(0))?;
        src.read_exact(&mut boot)?;
        if &boot[3..11] != b"EXFAT   " || boot[510..512] != [0x55, 0xAA] {
            return Err(unsupported());
        }
        let sector_shift = u32::from(boot[108]);
        let cluster_shift = u32::from(boot[109]);
        // Specification limits: 512..4096 byte sectors, clusters up to 32 MiB.
        if !(9..=12).contains(&sector_shift) || cluster_shift > 25 - sector_shift {
            return Err(unsupported());
        }
        // ponytail: seeking to the end gives the size of an image file; a raw
        // device reports 0 on macOS and would need its size passed in.
        let src_len = src.seek(SeekFrom::End(0))?;
        let volume = Self {
            src,
            src_len,
            cluster_size: 1u64 << (sector_shift + cluster_shift),
            fat_offset: u64::from(le_u32(&boot, 80)) << sector_shift,
            heap_offset: u64::from(le_u32(&boot, 88)) << sector_shift,
            cluster_count: le_u32(&boot, 92),
            root_cluster: le_u32(&boot, 96),
        };
        if !volume.is_valid(volume.root_cluster) {
            return Err(unsupported());
        }
        Ok(volume)
    }

    /// Cluster size in bytes.
    #[must_use]
    pub fn cluster_size(&self) -> u64 {
        self.cluster_size
    }

    fn is_valid(&self, cluster: u32) -> bool {
        cluster >= 2 && cluster - 2 < self.cluster_count
    }

    /// Read the first `len` bytes (at most one cluster) of `cluster`.
    ///
    /// # Errors
    ///
    /// - [`AppError::Internal`] if the cluster number is out of range
    /// - [`AppError::Io`] if the read fails
    pub fn read_head(&mut self, cluster: u64, len: usize) -> Result<Vec<u8>, AppError> {
        let number = u32::try_from(cluster)
            .ok()
            .filter(|&c| self.is_valid(c))
            .ok_or_else(|| AppError::Internal(format!("cluster {cluster} out of range")))?;
        let size = usize::try_from(self.cluster_size).unwrap_or(usize::MAX);
        let mut buf = vec![0u8; len.min(size)];
        let offset = self.heap_offset + u64::from(number - 2) * self.cluster_size;
        self.src.seek(SeekFrom::Start(offset))?;
        self.src.read_exact(&mut buf)?;
        Ok(buf)
    }

    /// Read one whole cluster.
    ///
    /// # Errors
    ///
    /// Same as [`ExFat::read_head`].
    pub fn read_cluster(&mut self, cluster: u64) -> Result<Vec<u8>, AppError> {
        self.read_head(cluster, usize::MAX)
    }

    /// FAT entry for `cluster`; `None` when it cannot be read.
    fn fat_entry(&mut self, cluster: u32) -> Option<u32> {
        let mut buf = [0u8; 4];
        let offset = self.fat_offset + u64::from(cluster) * 4;
        self.src.seek(SeekFrom::Start(offset)).ok()?;
        self.src.read_exact(&mut buf).ok()?;
        Some(u32::from_le_bytes(buf))
    }

    /// Follow the FAT from `first` for at most `max` clusters. The flag is true
    /// when the chain ended with a proper end marker.
    fn follow_chain(&mut self, first: u32, max: u64) -> (Vec<u32>, bool) {
        let mut chain = Vec::new();
        let mut next = first;
        while self.is_valid(next) && (chain.len() as u64) < max {
            chain.push(next);
            next = self.fat_entry(next).unwrap_or(0);
        }
        (chain, next == END_OF_CHAIN)
    }

    /// Clusters holding `len` bytes starting at `first`. Uses the FAT chain when
    /// it is intact and otherwise assumes the data is contiguous. Empty when the
    /// metadata is impossible for this volume.
    fn clusters_for(&mut self, first: u32, len: u64, contiguous: bool) -> Vec<u32> {
        self.layout(first, len, contiguous).0
    }

    /// Clusters of a file, and whether they are a guess: the volume neither marks
    /// the file contiguous nor still holds its chain, and it needs more than one.
    fn layout(&mut self, first: u32, len: u64, contiguous: bool) -> (Vec<u32>, bool) {
        let wanted = len.div_ceil(self.cluster_size);
        // The size check bounds memory when a crafted volume claims billions
        // of clusters.
        if !self.is_valid(first) || wanted > u64::from(self.cluster_count) || len > self.src_len {
            return (Vec::new(), false);
        }
        if !contiguous {
            let (chain, ended) = self.follow_chain(first, wanted);
            if ended && chain.len() as u64 == wanted {
                return (chain, false);
            }
        }
        // ponytail: a fragmented file whose chain was wiped is read as contiguous
        // and may come out corrupt; signature carving would be the upgrade.
        let end = u64::from(first) + wanted;
        if end > u64::from(self.cluster_count) + 2 {
            return (Vec::new(), false);
        }
        let run = (first..)
            .take(usize::try_from(wanted).unwrap_or(0))
            .collect();
        (run, !contiguous && wanted > 1)
    }

    /// Concatenate `clusters`, stopping at the first unreadable one.
    fn read_all(&mut self, clusters: &[u32]) -> Vec<u8> {
        let limit = (MAX_DIR_BYTES / self.cluster_size).max(1);
        let mut data = Vec::new();
        for &cluster in clusters.iter().take(usize::try_from(limit).unwrap_or(0)) {
            let Ok(bytes) = self.read_cluster(u64::from(cluster)) else {
                break;
            };
            data.extend_from_slice(&bytes);
        }
        data
    }

    fn root_clusters(&mut self) -> Vec<u32> {
        let max = MAX_DIR_BYTES / self.cluster_size;
        self.follow_chain(self.root_cluster, max.max(1)).0
    }

    /// Load the allocation bitmap, if the root directory describes one.
    pub fn allocation_bitmap(&mut self) -> Option<Vec<u8>> {
        let clusters = self.root_clusters();
        let root = self.read_all(&clusters);
        let entry = root
            .chunks_exact(ENTRY_LEN)
            .take_while(|e| e[0] != 0)
            .find(|e| e[0] == TYPE_BITMAP && e[1] & 1 == 0)?;
        let needed = u64::from(self.cluster_count).div_ceil(8);
        let len = le_u64(entry, 24).min(needed);
        let clusters = self.clusters_for(le_u32(entry, 20), len, false);
        let mut bitmap = self.read_all(&clusters);
        bitmap.truncate(usize::try_from(len).ok()?);
        (!bitmap.is_empty()).then_some(bitmap)
    }

    /// Size and clusters of the existing file at `path` (names from the volume
    /// root). Used to check reads against the operating system's own copy.
    pub fn find_live(&mut self, path: &[&str]) -> Option<(u64, Vec<u32>)> {
        let mut clusters = self.root_clusters();
        for (depth, name) in path.iter().enumerate() {
            let data = self.read_all(&clusters);
            let set = parse_directory(&data)
                .into_iter()
                .find(|s| !s.deleted && s.name == *name)?;
            let last = depth + 1 == path.len();
            if set.is_dir == last {
                return None;
            }
            clusters = self.clusters_for(set.first_cluster, set.len, set.contiguous);
            if last {
                return (!clusters.is_empty()).then_some((set.len, clusters));
            }
        }
        None
    }

    /// Walk every directory and pass each deleted file to `sink`. Stops early
    /// when `sink` returns false.
    ///
    /// # Errors
    ///
    /// [`AppError::Internal`] if the root directory cannot be read.
    pub fn scan(&mut self, sink: &mut dyn FnMut(DeletedFileEntry) -> bool) -> Result<(), AppError> {
        let root = self.root_clusters();
        let mut seen: HashSet<u32> = HashSet::new();
        let mut live = vec![Dir {
            first_cluster: self.root_cluster,
            clusters: root,
            deleted: false,
            path: String::new(),
        }];
        // Walked only after every existing folder: renaming or moving a folder
        // leaves a deleted record pointing at the same clusters, and following
        // it first would report the folder's existing files as deleted.
        let mut removed: Vec<Dir> = Vec::new();
        let mut is_root = true;

        while let Some(dir) = live.pop().or_else(|| removed.pop()) {
            if !seen.insert(dir.first_cluster) {
                continue;
            }
            let data = self.read_all(&dir.clusters);
            if is_root && data.is_empty() {
                return Err(AppError::Internal("root directory unreadable".to_string()));
            }
            is_root = false;
            for set in parse_directory(&data) {
                let deleted = dir.deleted || set.deleted;
                if set.is_dir {
                    let queue = if deleted { &mut removed } else { &mut live };
                    queue.push(Dir {
                        clusters: self.clusters_for(set.first_cluster, set.len, set.contiguous),
                        first_cluster: set.first_cluster,
                        deleted,
                        path: join(&dir.path, &set.name),
                    });
                } else if deleted {
                    let found = self.deleted_entry(set, &dir);
                    if found.is_some_and(|entry| !sink(entry)) {
                        return Ok(());
                    }
                }
            }
        }
        Ok(())
    }

    /// Convert a deleted file set into a scan result. `None` when there is no
    /// recoverable data.
    fn deleted_entry(&mut self, set: EntrySet, dir: &Dir) -> Option<DeletedFileEntry> {
        if set.len == 0 {
            return None;
        }
        let (clusters, layout_guessed) = self.layout(set.first_cluster, set.len, set.contiguous);
        if clusters.is_empty() {
            return None;
        }
        // Unique id: the byte offset of the directory entry on the volume.
        let size = usize::try_from(self.cluster_size).ok()?;
        let holder = *dir.clusters.get(set.position / size)?;
        let id = self.heap_offset
            + u64::from(holder - 2) * self.cluster_size
            + (set.position % size) as u64;
        Some(DeletedFileEntry {
            inode_id: id,
            name: (!set.name.is_empty()).then_some(set.name),
            size_bytes: set.len,
            // ExFAT records no deletion time.
            deleted_at: None,
            extents: to_extents(&clusters),
            filesystem: FileSystem::ExFAT,
            path: dir.path.clone(),
            layout_guessed,
        })
    }
}

/// Collapse a cluster list into `(start, count)` runs.
/// Append a folder name read from disk to a display path. A path at the limit
/// stops growing, so a very deep tree cannot exhaust memory.
fn join(parent: &str, name: &str) -> String {
    if parent.len() >= MAX_PATH_BYTES {
        return parent.to_string();
    }
    let name = name.replace('/', "_");
    if parent.is_empty() {
        name
    } else {
        format!("{parent}/{name}")
    }
}

fn to_extents(clusters: &[u32]) -> Vec<(u64, u64)> {
    let mut runs: Vec<(u64, u64)> = Vec::new();
    for &cluster in clusters {
        let cluster = u64::from(cluster);
        match runs.last_mut() {
            Some((start, count)) if *start + *count == cluster => *count += 1,
            _ => runs.push((cluster, 1)),
        }
    }
    runs
}

/// All well-formed file and directory entry sets in a directory's bytes.
fn parse_directory(data: &[u8]) -> Vec<EntrySet> {
    let entries: Vec<&[u8]> = data.chunks_exact(ENTRY_LEN).collect();
    entries
        .iter()
        .take_while(|e| e[0] != 0)
        .enumerate()
        .filter(|(_, e)| e[0] | IN_USE == TYPE_FILE)
        .filter_map(|(i, _)| parse_set(&entries, i))
        .collect()
}

/// Parse the set whose primary (file) entry is at `index`.
fn parse_set(entries: &[&[u8]], index: usize) -> Option<EntrySet> {
    let primary = entries.get(index)?;
    let secondaries = usize::from(primary[1]);
    let set = entries.get(index + 1..=index + secondaries)?;
    let (stream, names) = set.split_first()?;
    // Secondary entries must share the primary's in-use state.
    let in_use = primary[0] & IN_USE;
    if stream[0] != (TYPE_STREAM & !IN_USE) | in_use {
        return None;
    }
    let name_len = usize::from(stream[3]);
    let units: Vec<u16> = names
        .iter()
        .take_while(|e| e[0] == (TYPE_NAME & !IN_USE) | in_use)
        .flat_map(|e| (2..ENTRY_LEN).step_by(2).map(|at| le_u16(e, at)))
        .take(name_len)
        .collect();
    if units.len() < name_len {
        return None;
    }
    Some(EntrySet {
        position: index * ENTRY_LEN,
        deleted: in_use == 0,
        is_dir: le_u16(primary, 4) & ATTR_DIRECTORY != 0,
        name: String::from_utf16_lossy(&units),
        first_cluster: le_u32(stream, 20),
        len: le_u64(stream, 24),
        contiguous: stream[1] & FLAG_NO_FAT_CHAIN != 0,
    })
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    const SECTOR: usize = 512;
    const CLUSTERS: u32 = 32;
    const ROOT: u32 = 2;
    const BITMAP: u32 = 3;

    /// Synthetic volume: boot sector, one FAT sector, 32 one-sector clusters.
    struct Image {
        bytes: Vec<u8>,
        root_used: usize,
    }

    impl Image {
        fn new() -> Self {
            let mut bytes = vec![0u8; SECTOR * (2 + CLUSTERS as usize)];
            bytes[3..11].copy_from_slice(b"EXFAT   ");
            bytes[80..84].copy_from_slice(&1u32.to_le_bytes());
            bytes[88..92].copy_from_slice(&2u32.to_le_bytes());
            bytes[92..96].copy_from_slice(&CLUSTERS.to_le_bytes());
            bytes[96..100].copy_from_slice(&ROOT.to_le_bytes());
            bytes[108] = 9;
            bytes[510..512].copy_from_slice(&[0x55, 0xAA]);
            let mut image = Self {
                bytes,
                root_used: 0,
            };
            image.fat(ROOT, END_OF_CHAIN);
            image.fat(BITMAP, END_OF_CHAIN);
            let mut bitmap = [0u8; 32];
            bitmap[0] = TYPE_BITMAP;
            bitmap[20..24].copy_from_slice(&BITMAP.to_le_bytes());
            bitmap[24..32].copy_from_slice(&4u64.to_le_bytes());
            image.add_root(&bitmap);
            // Clusters 2 and 3 (root and bitmap) are allocated.
            image.cluster(BITMAP, &[0b0000_0011]);
            image
        }

        fn fat(&mut self, cluster: u32, value: u32) {
            let at = SECTOR + cluster as usize * 4;
            self.bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }

        fn cluster(&mut self, cluster: u32, data: &[u8]) {
            let at = SECTOR * cluster as usize;
            self.bytes[at..at + data.len()].copy_from_slice(data);
        }

        fn add_root(&mut self, data: &[u8]) {
            let at = SECTOR * ROOT as usize + self.root_used;
            self.bytes[at..at + data.len()].copy_from_slice(data);
            self.root_used += data.len();
        }

        fn scan(self) -> Vec<DeletedFileEntry> {
            let mut volume = ExFat::open(Cursor::new(self.bytes)).expect("valid image");
            let mut found = Vec::new();
            volume
                .scan(&mut |e| {
                    found.push(e);
                    true
                })
                .expect("scan succeeds");
            found
        }
    }

    struct Spec {
        name: &'static str,
        first: u32,
        len: u64,
        deleted: bool,
        dir: bool,
        contiguous: bool,
    }

    fn file(name: &'static str, first: u32, len: u64) -> Spec {
        Spec {
            name,
            first,
            len,
            deleted: true,
            dir: false,
            contiguous: true,
        }
    }

    /// Encode a file entry set (primary, stream, name entries).
    fn set(spec: &Spec) -> Vec<u8> {
        let units: Vec<u16> = spec.name.encode_utf16().collect();
        let name_entries = units.len().div_ceil(15);
        let mut out = vec![0u8; ENTRY_LEN * (2 + name_entries)];
        let mask = if spec.deleted { !IN_USE } else { 0xFF };
        out[0] = TYPE_FILE & mask;
        out[1] = u8::try_from(1 + name_entries).expect("short name");
        out[4] = if spec.dir { 0x10 } else { 0x20 };
        out[32] = TYPE_STREAM & mask;
        out[33] = if spec.contiguous { 0x03 } else { 0x01 };
        out[35] = u8::try_from(units.len()).expect("short name");
        out[52..56].copy_from_slice(&spec.first.to_le_bytes());
        out[56..64].copy_from_slice(&spec.len.to_le_bytes());
        for (i, chunk) in units.chunks(15).enumerate() {
            let base = ENTRY_LEN * (2 + i);
            out[base] = TYPE_NAME & mask;
            for (j, unit) in chunk.iter().enumerate() {
                let at = base + 2 + j * 2;
                out[at..at + 2].copy_from_slice(&unit.to_le_bytes());
            }
        }
        out
    }

    #[test]
    fn deleted_contiguous_file_is_found_and_readable() {
        let mut image = Image::new();
        image.add_root(&set(&file("a long holiday photo.jpg", 5, 600)));
        image.cluster(5, &[7u8; 512]);
        image.cluster(6, &[8u8; 88]);
        let bytes = image.bytes.clone();

        let found = image.scan();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name.as_deref(), Some("a long holiday photo.jpg"));
        assert_eq!(found[0].size_bytes, 600);
        assert_eq!(found[0].extents, vec![(5, 2)]);

        let mut volume = ExFat::open(Cursor::new(bytes)).expect("valid image");
        assert_eq!(volume.read_cluster(6).expect("readable")[..88], [8u8; 88]);
        assert_eq!(volume.read_head(5, 4).expect("readable"), vec![7u8; 4]);
    }

    #[test]
    fn find_live_returns_only_existing_files() {
        let mut image = Image::new();
        let mut live = file("here.txt", 5, 600);
        live.deleted = false;
        image.add_root(&set(&live));
        image.add_root(&set(&file("gone.txt", 7, 10)));
        let mut volume = ExFat::open(Cursor::new(image.bytes)).expect("valid image");
        assert_eq!(volume.find_live(&["here.txt"]), Some((600, vec![5, 6])));
        assert_eq!(volume.find_live(&["gone.txt"]), None);
        assert_eq!(volume.find_live(&["here.txt", "child"]), None);
        assert_eq!(volume.find_live(&[]), None);
    }

    #[test]
    fn extents_follow_the_fat_or_fall_back() {
        // (case, FAT links, expected extents)
        type Case<'a> = (&'a str, &'a [(u32, u32)], Vec<(u64, u64)>);
        let cases: [Case; 3] = [
            (
                "intact chain",
                &[(5, 9), (9, END_OF_CHAIN)],
                vec![(5, 1), (9, 1)],
            ),
            ("zeroed chain", &[], vec![(5, 2)]),
            ("looping chain", &[(5, 5)], vec![(5, 2)]),
        ];
        for (case, links, expected) in cases {
            let mut image = Image::new();
            for &(from, to) in links {
                image.fat(from, to);
            }
            let mut spec = file("f.bin", 5, 1000);
            spec.contiguous = false;
            image.add_root(&set(&spec));
            let found = image.scan();
            assert_eq!(found[0].extents, expected, "{case}");
            let guessed = case != "intact chain";
            assert_eq!(found[0].layout_guessed, guessed, "{case}");
        }
    }

    #[test]
    fn only_deleted_files_with_sane_metadata_are_reported() {
        let mut live = file("live.txt", 5, 10);
        live.deleted = false;
        let cases = [
            ("live file", live),
            ("empty file", file("empty", 5, 0)),
            ("cluster below range", file("low", 1, 10)),
            ("cluster above range", file("high", 999, 10)),
            ("length past end", file("long", 30, 4096)),
            ("absurd length", file("huge", 5, u64::MAX)),
        ];
        for (case, spec) in cases {
            let mut image = Image::new();
            image.add_root(&set(&spec));
            assert!(image.scan().is_empty(), "{case}");
        }
    }

    #[test]
    fn file_larger_than_the_source_is_rejected_despite_huge_cluster_count() {
        let mut image = Image::new();
        image.bytes[92..96].copy_from_slice(&u32::MAX.to_le_bytes());
        image.add_root(&set(&file("bomb", 5, 1 << 40)));
        assert!(image.scan().is_empty());
    }

    #[test]
    fn truncated_entry_set_is_ignored() {
        let mut image = Image::new();
        let mut broken = set(&file("name.txt", 5, 10));
        broken.truncate(ENTRY_LEN * 2); // name entry missing
        image.add_root(&broken);
        assert!(image.scan().is_empty());
    }

    #[test]
    fn deleted_directory_reports_children_and_loops_terminate() {
        let mut image = Image::new();
        let mut folder = file("folder", 8, 512);
        folder.dir = true;
        image.add_root(&set(&folder));
        let mut child = file("inside.txt", 10, 5);
        child.deleted = false;
        let mut back = file("loop", ROOT, 512);
        back.dir = true;
        image.cluster(8, &[set(&child), set(&back)].concat());

        let found = image.scan();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name.as_deref(), Some("inside.txt"));
        assert_eq!(found[0].inode_id, 8 * 512);
        assert_eq!(found[0].path, "folder");
    }

    #[test]
    fn stale_record_of_a_renamed_folder_does_not_report_live_files() {
        let mut image = Image::new();
        let mut old = file("before", 8, 512);
        old.dir = true;
        let mut new = file("after", 8, 512);
        new.dir = true;
        new.deleted = false;
        image.add_root(&set(&old));
        image.add_root(&set(&new));
        let mut kept = file("kept.txt", 10, 5);
        kept.deleted = false;
        image.cluster(8, &set(&kept));
        assert!(image.scan().is_empty());
    }

    #[test]
    fn nested_folder_paths_are_joined() {
        assert_eq!(join("", "a"), "a");
        assert_eq!(join("a", "b/c"), "a/b_c");
        let long = "x".repeat(MAX_PATH_BYTES);
        assert_eq!(join(&long, "more"), long);
    }

    #[test]
    fn scan_stops_when_sink_declines() {
        let mut image = Image::new();
        image.add_root(&set(&file("one", 5, 1)));
        image.add_root(&set(&file("two", 6, 1)));
        let mut volume = ExFat::open(Cursor::new(image.bytes)).expect("valid image");
        let mut calls = 0;
        volume
            .scan(&mut |_| {
                calls += 1;
                false
            })
            .expect("scan succeeds");
        assert_eq!(calls, 1);
    }

    #[test]
    fn bitmap_reports_allocation() {
        let mut volume = ExFat::open(Cursor::new(Image::new().bytes)).expect("valid image");
        let bitmap = volume.allocation_bitmap().expect("bitmap present");
        assert_eq!(is_free(&bitmap, 2), Some(false));
        assert_eq!(is_free(&bitmap, 5), Some(true));
        assert_eq!(is_free(&bitmap, 1), None);
        assert_eq!(is_free(&bitmap, 999), None);
    }

    #[test]
    fn invalid_boot_sectors_are_rejected() {
        let mutations: [(&str, usize, u8); 5] = [
            ("signature", 3, b'N'),
            ("boot marker", 510, 0),
            ("sector shift", 108, 8),
            ("cluster shift", 109, 40),
            ("root cluster", 96, 0),
        ];
        for (case, at, value) in mutations {
            let mut image = Image::new();
            image.bytes[at] = value;
            let result = ExFat::open(Cursor::new(image.bytes));
            assert!(
                matches!(result, Err(AppError::UnsupportedFilesystem(_))),
                "{case}"
            );
        }
        assert!(ExFat::open(Cursor::new(vec![0u8; 10])).is_err(), "short");
    }

    #[test]
    fn truncated_volume_fails_on_unreadable_root() {
        let mut bytes = Image::new().bytes;
        bytes.truncate(SECTOR * 2);
        let mut volume = ExFat::open(Cursor::new(bytes)).expect("boot sector intact");
        assert!(volume.scan(&mut |_| true).is_err());
    }
}
