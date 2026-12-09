//! Catalog walking and extent reading on hand-built buffers and files.

use std::io::Write;

use tokio::sync::mpsc;

use super::{
    scan_hfsplus, scan_hfsplus_sync,
    scanner::{read_extents_from_device, walk_catalog_leaves},
};

const NODE: usize = 1024;

/// A catalog record: empty-ish key, then a record of `kind` for file `id`.
fn record(kind: u16, id: u32, extent: (u32, u32)) -> Vec<u8> {
    let mut data = vec![0u8; 152];
    data[0..2].copy_from_slice(&kind.to_be_bytes());
    data[8..12].copy_from_slice(&id.to_be_bytes());
    data[48..56].copy_from_slice(&4096u64.to_be_bytes());
    data[88..92].copy_from_slice(&extent.0.to_be_bytes());
    data[92..96].copy_from_slice(&extent.1.to_be_bytes());
    let mut full = vec![0, 2, 0, 0]; // key length 2, then the key
    full.extend(data);
    full
}

/// A leaf node with its record offset table at the end.
fn leaf(records: &[Vec<u8>]) -> Vec<u8> {
    let mut node = vec![0u8; NODE];
    node[8] = 0xFF; // leaf
    let count = u16::try_from(records.len()).expect("few records");
    node[10..12].copy_from_slice(&count.to_be_bytes());
    let mut at = 14usize;
    for (i, rec) in records.iter().enumerate() {
        node[at..at + rec.len()].copy_from_slice(rec);
        let slot = NODE - 2 * (i + 1);
        let offset = u16::try_from(at).expect("inside the node");
        node[slot..slot + 2].copy_from_slice(&offset.to_be_bytes());
        at += rec.len();
    }
    node
}

#[test]
fn only_files_with_free_blocks_are_candidates() {
    // Blocks 0..8 in use, everything after free.
    let bitmap = [0xFFu8];
    let mut catalog = leaf(&[
        record(0x0200, 16, (20, 2)), // free space: candidate
        record(0x0200, 17, (2, 2)),  // still allocated: live
        record(0x0400, 18, (20, 1)), // thread record
    ]);
    catalog.extend(vec![0u8; NODE]); // not a leaf
    catalog.extend(leaf(&[])); // empty leaf

    let found = walk_catalog_leaves(&catalog, 1024, &bitmap).expect("walk");

    let ids: Vec<u32> = found.iter().map(|f| f.cnid).collect();
    assert_eq!(ids, vec![16]);
    assert_eq!(found[0].data_size, 4096);
    assert_eq!(found[0].extents, vec![(20, 2)]);
    assert!(walk_catalog_leaves(&catalog, 0, &bitmap).is_err());
}

#[test]
fn damaged_records_are_skipped() {
    let mut node = leaf(&[vec![0, 200, 0, 0], record(0x0200, 5, (20, 1))]);
    // A third slot pointing past the node.
    node[10..12].copy_from_slice(&3u16.to_be_bytes());
    node[NODE - 6..NODE - 4].copy_from_slice(&2000u16.to_be_bytes());

    assert!(walk_catalog_leaves(&node, 1024, &[]).is_ok());
}

#[test]
fn extents_are_read_in_order() {
    let path = std::env::temp_dir().join(format!("fileresque-hfs-{}", std::process::id()));
    let bytes: Vec<u8> = (0..4u8).flat_map(|block| [block; 512]).collect();
    std::fs::File::create(&path)
        .and_then(|mut f| f.write_all(&bytes))
        .expect("write test image");
    let mut device = std::fs::File::open(&path).expect("open");

    let data = read_extents_from_device(&mut device, &[(2, 1), (0, 0), (1, 1)], 512).expect("read");

    assert_eq!(data.len(), 1024);
    assert_eq!((data[0], data[512]), (2, 1));
    assert!(read_extents_from_device(&mut device, &[(0, 1)], 0).is_err());
    assert!(read_extents_from_device(&mut device, &[(9, 1)], 512).is_err());
    std::fs::remove_file(path).ok();
}

#[tokio::test]
async fn scanning_a_missing_device_fails() {
    let (tx, _rx) = mpsc::channel(1);
    assert!(scan_hfsplus_sync("nonexistent_test_xyz", &tx).is_err());
    assert!(scan_hfsplus("nonexistent_test_xyz".to_string(), tx)
        .await
        .is_err());
}
