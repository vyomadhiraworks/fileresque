//! Walk a hand-built APFS container held in an ordinary temporary file.
//! The layout follows what the parser reads; it is not a mountable volume.

use std::path::PathBuf;

use tokio::sync::mpsc;

use super::{
    reader::BlockReader,
    scan_apfs, scan_apfs_sync, scan_volume,
    scanner::{omap_lookup, parse_apfs_superblock, parse_nx_superblock, walk_fs_btree},
    spaceman::AllocationMap,
    structs::{NxSuperblock, APFS_MAGIC, NX_MAGIC},
};

const BS: usize = 4096;
const BLOCKS: usize = 32;
const SPACEMAN_OID: u64 = 1000;
const VOLUME_OID: u64 = 7;
const TREE_OID: u64 = 200;

struct Image(Vec<u8>);

impl Image {
    fn put(&mut self, block: usize, offset: usize, bytes: &[u8]) {
        let at = block * BS + offset;
        self.0[at..at + bytes.len()].copy_from_slice(bytes);
    }
    fn u16(&mut self, block: usize, offset: usize, value: u16) {
        self.put(block, offset, &value.to_le_bytes());
    }
    fn u32(&mut self, block: usize, offset: usize, value: u32) {
        self.put(block, offset, &value.to_le_bytes());
    }
    fn u64(&mut self, block: usize, offset: usize, value: u64) {
        self.put(block, offset, &value.to_le_bytes());
    }

    /// B-tree node header: level and key count.
    fn node(&mut self, block: usize, level: u16, keys: u32) {
        self.u16(block, 34, level);
        self.u32(block, 36, keys);
    }

    /// Object-map leaf holding `(oid, xid, address)` records.
    fn omap_leaf(&mut self, block: usize, records: &[(u64, u64, u64)]) {
        self.node(block, 0, u32::try_from(records.len()).unwrap_or(0));
        for (i, &(oid, xid, address)) in records.iter().enumerate() {
            self.u64(block, 72 + i * 16, oid);
            self.u64(block, 72 + i * 16 + 8, xid);
            self.u64(block, 72 + records.len() * 16 + i * 16 + 8, address);
        }
    }

    fn checkpoint_map(&mut self, block: usize, xid: u64, oid: u64, address: u64) {
        self.u64(block, 16, xid);
        self.u32(block, 24, 0x0c);
        self.u32(block, 36, 1);
        self.u64(block, 40 + 16, oid);
        self.u64(block, 40 + 24, address);
    }

    /// Inode key followed by the parts of its value the scanner reads.
    fn inode(&mut self, block: usize, offset: usize, id: u64, links: u32) {
        self.u64(block, offset, (3 << 60) | id);
        self.u64(block, offset + 8 + 24, 1_700_000_000_000_000_000);
        self.u32(block, offset + 8 + 56, links);
    }

    fn save(&self, name: &str) -> PathBuf {
        let path =
            std::env::temp_dir().join(format!("fileresque-apfs-{}-{name}", std::process::id()));
        std::fs::write(&path, &self.0).expect("write test image");
        path
    }
}

/// Container with one volume holding deleted inode 42 and live inode 43.
fn container() -> Image {
    let mut img = Image(vec![0; BS * BLOCKS]);

    img.u32(0, 32, NX_MAGIC);
    img.u32(0, 36, 4096);
    img.u64(0, 40, BLOCKS as u64);
    img.u32(0, 104, 8); // checkpoint descriptor blocks
    img.u64(0, 112, 12); // their base
    img.u32(0, 140, 3); // how many are in use
    img.u64(0, 148, SPACEMAN_OID);
    img.u64(0, 156, 3); // container object map
    img.u32(0, 176, 1);
    img.u64(0, 180, VOLUME_OID);

    // Container object map: header, an internal node, then the leaf.
    img.u64(3, 48, 4);
    img.node(4, 1, 1);
    img.u64(4, 72, 100); // separator above the volume id
    img.u64(4, 88, 5); // child below it
    img.u64(4, 96, 6);
    // Two versions of the volume: the higher transaction id wins.
    img.omap_leaf(5, &[(VOLUME_OID, 1, 31), (VOLUME_OID, 2, 7)]);

    // Volume superblock, its object map, and the file-system tree.
    img.u32(7, 32, APFS_MAGIC);
    img.u64(7, 128, 8);
    img.u64(7, 136, TREE_OID);
    img.put(7, 574, b"Test volume\0");
    img.u64(8, 48, 9);
    img.omap_leaf(9, &[(TREE_OID, 1, 10)]);
    img.node(10, 1, 1);
    img.u64(10, BS / 2, 11);
    img.node(11, 0, 3);
    img.inode(11, 72, 42, 0);
    img.inode(11, 200, 43, 1);
    img.inode(11, 328, 44, 5000); // implausible, ignored

    // Checkpoint area: an old mapping, the newest one, and an unrelated block.
    img.checkpoint_map(12, 4, SPACEMAN_OID, 30);
    img.checkpoint_map(13, 5, SPACEMAN_OID, 20);

    // Space manager pointing straight at one chunk-info block.
    img.u32(20, 24, 0x05);
    img.u32(20, 80, 1);
    img.u32(20, 96, 200);
    img.u64(20, 200, 21);

    // Chunks: (first block, blocks, free blocks, bitmap block).
    let chunks: [(u64, u32, u32, u64); 3] = [(0, 64, 60, 23), (64, 8, 8, 0), (72, 8, 5, 24)];
    img.u32(21, 36, 3);
    for (i, (first, blocks, free, bitmap)) in chunks.into_iter().enumerate() {
        let base = 40 + i * 32;
        img.u64(21, base + 8, first);
        img.u32(21, base + 16, blocks);
        img.u32(21, base + 20, free);
        img.u64(21, base + 24, bitmap);
    }
    img.put(23, 0, &[0x0F]); // blocks 0..4 are in use

    img
}

fn open(img: &Image, name: &str) -> (BlockReader, NxSuperblock, PathBuf) {
    let path = img.save(name);
    let mut reader = BlockReader::open(path.to_str().expect("utf-8 path")).expect("open image");
    let block0 = reader.read_block(0).expect("block 0");
    let sb = parse_nx_superblock(&block0).expect("superblock");
    (reader, sb, path)
}

#[test]
fn finds_the_deleted_inode_through_both_object_maps() {
    let (mut reader, sb, path) = open(&container(), "walk");
    let (tx, mut rx) = mpsc::channel(8);

    scan_volume(&mut reader, &sb, VOLUME_OID, &tx).expect("scan");

    let found = rx.try_recv().expect("one deleted file");
    assert_eq!(found.inode_id, 42);
    assert!(found.deleted_at.is_some());
    assert!(
        rx.try_recv().is_err(),
        "live and implausible inodes skipped"
    );

    let volume_block = omap_lookup(&mut reader, sb.omap_oid, VOLUME_OID).expect("lookup");
    assert_eq!(volume_block, 7);
    let volume = reader.read_block(volume_block).expect("volume");
    let parsed = parse_apfs_superblock(&volume).expect("volume superblock");
    assert_eq!(parsed.volume_name, "Test volume");
    std::fs::remove_file(path).ok();
}

#[test]
fn damaged_structures_are_errors_or_skipped() {
    let mut img = container();
    img.node(11, 0, 0); // empty leaf
    let (mut reader, sb, path) = open(&img, "damaged");
    let (tx, mut rx) = mpsc::channel(8);

    walk_fs_btree(&mut reader, 10, &tx).expect("empty tree is fine");
    assert!(rx.try_recv().is_err());
    assert!(omap_lookup(&mut reader, sb.omap_oid, 55).is_err());
    assert!(scan_volume(&mut reader, &sb, 55, &tx).is_err());
    assert!(parse_apfs_superblock(&[0; 64]).is_err());
    assert!(parse_apfs_superblock(&[0; 4096]).is_err());
    assert!(reader.read_block(BLOCKS as u64).is_err());
    assert!(reader.read_block(u64::MAX).is_err());
    std::fs::remove_file(path).ok();
}

#[test]
fn allocation_map_reads_free_and_used_blocks() {
    let mut indirect = container();
    // Same chunks, reached through a chunk-info address block.
    indirect.u32(20, 84, 1);
    indirect.u64(20, 200, 22);
    indirect.u32(22, 36, 1);
    indirect.u64(22, 40, 21);

    for (name, img) in [("direct", container()), ("indirect", indirect)] {
        let (mut reader, sb, path) = open(&img, name);
        let mut map = AllocationMap::load(&mut reader, &sb).expect(name);
        for (block, expected) in [
            (0, Some(false)),
            (3, Some(false)),
            (4, Some(true)),
            (63, Some(true)),
            (64, Some(true)), // chunk with no bitmap, all free
            (72, None),       // bitmap disagrees with its free count
            (500, None),      // outside every chunk
        ] {
            let free = map.is_free(&mut reader, block).expect(name);
            assert_eq!(free, expected, "{name}: block {block}");
        }
        std::fs::remove_file(path).ok();
    }
}

#[test]
fn allocation_map_rejects_a_missing_or_wrong_space_manager() {
    let mut wrong_type = container();
    wrong_type.u32(20, 24, 0x02);
    let mut unmapped = container();
    unmapped.u64(0, 148, 4321);

    for (name, img) in [("wrong-type", wrong_type), ("unmapped", unmapped)] {
        let (mut reader, sb, path) = open(&img, name);
        assert!(AllocationMap::load(&mut reader, &sb).is_err(), "{name}");
        std::fs::remove_file(path).ok();
    }
}

#[tokio::test]
async fn scanning_rejects_an_invalid_disk_id() {
    let (tx, _rx) = mpsc::channel(1);
    assert!(scan_apfs_sync("../etc/passwd", &tx).is_err());
    assert!(scan_apfs("nonsense".to_string(), tx).await.is_err());
}
