//! Count why deleted files on an `ExFAT` partition look unrecoverable. Read-only.
//!
//! Arguments: the partition id (for example `disk8s2`) and, optionally, part of
//! a file name. The summary holds counts only; names are printed just for the
//! files that match the optional argument.

#[cfg(target_os = "macos")]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use fileresque_disk::{
        exfat::{is_free, ExFat},
        macos::authopen,
        sector::SectorReader,
    };
    use fileresque_recovery::probability::content_matches;
    use std::collections::BTreeMap;

    /// Most matching files to print in detail.
    const MAX_DETAILS: usize = 20;

    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(disk_id) = args.first() else {
        return Err("usage: diagnose <partition id> [part of a file name]".into());
    };
    let wanted = args.get(1).map(|s| s.to_lowercase());

    let device = authopen::open_readonly(disk_id)?;
    // The size is only an upper bound here; reads stop at the real device end.
    let mut volume = ExFat::open(SectorReader::new(device, 1 << 62))?;
    let bitmap = volume
        .allocation_bitmap()
        .ok_or("allocation bitmap not readable")?;

    let mut entries = Vec::new();
    volume.scan(&mut |entry| {
        entries.push(entry);
        true
    })?;

    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    let mut hidden = 0usize;
    let mut details = 0usize;
    for entry in &entries {
        let name = entry.name.as_deref().unwrap_or_default();
        if name.starts_with('.') || name.starts_with('_') {
            hidden += 1;
            continue;
        }
        let mut clusters = entry
            .extents
            .iter()
            .flat_map(|&(start, count)| start..start.saturating_add(count));
        let Some(first) = clusters.next() else {
            continue;
        };
        let used = std::iter::once(first)
            .chain(clusters)
            .filter(|&c| is_free(&bitmap, c) != Some(true))
            .count();
        let head = volume.read_head(first, 512)?;
        let verdict = if used > 0 {
            "1. space marked in use"
        } else if head.iter().all(|&b| b == 0) {
            "2. free, but reads as zeros"
        } else {
            match content_matches(name, &head) {
                Some(true) => "3. free, content matches its type",
                Some(false) => "4. free, holds different data",
                None => "5. free, has data, type not checked",
            }
        };
        *counts.entry(verdict).or_default() += 1;

        let matched = wanted
            .as_deref()
            .is_some_and(|w| name.to_lowercase().contains(w));
        if matched && details < MAX_DETAILS {
            details += 1;
            println!(
                "{}: {} bytes, extents {:?}, layout guessed: {}, {used} cluster(s) in use, {verdict}, starts {:02x?}",
                // Names come from the disk: no terminal escape sequences.
                name.replace(char::is_control, "?"),
                entry.size_bytes,
                entry.extents,
                entry.layout_guessed,
                &head[..16.min(head.len())]
            );
        }
    }

    println!(
        "{} deleted files, {hidden} of them hidden or system files (not counted below)",
        entries.len()
    );
    for (verdict, count) in counts {
        println!("{count:>8}  {verdict}");
    }
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("diagnose is only implemented for macOS");
}
