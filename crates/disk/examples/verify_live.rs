//! Check that FileResque reads a drive correctly: compare an existing file read
//! through the raw partition with the operating system's copy. Read-only.
//!
//! Arguments: the partition id (for example `disk8s2`) and the path of an
//! existing file on that mounted volume.

#[cfg(target_os = "macos")]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use fileresque_disk::{exfat::ExFat, macos::authopen, sector::SectorReader};
    use std::io::Read;

    let args: Vec<String> = std::env::args().skip(1).collect();
    let [disk_id, file] = args.as_slice() else {
        return Err("usage: verify_live <partition id> /Volumes/NAME/path/to/file".into());
    };
    // Drop "Volumes" and the volume name, leaving the path inside the volume.
    let inside: Vec<&str> = file.split('/').filter(|p| !p.is_empty()).skip(2).collect();
    let mut expected = std::fs::File::open(file)?;

    let device = authopen::open_readonly(disk_id)?;
    // The size is only an upper bound here; reads stop at the real device end.
    let mut volume = ExFat::open(SectorReader::new(device, 1 << 62))?;
    let (len, clusters) = volume
        .find_live(&inside)
        .ok_or("file not found on the raw volume")?;

    let mut done = 0u64;
    for cluster in &clusters {
        let raw = volume.read_cluster(u64::from(*cluster))?;
        let take = usize::try_from((len - done).min(raw.len() as u64))?;
        let mut os = vec![0u8; take];
        expected.read_exact(&mut os)?;
        if let Some(at) = raw[..take].iter().zip(&os).position(|(a, b)| a != b) {
            println!("MISMATCH at byte {} of {len}", done + at as u64);
            return Ok(());
        }
        done += take as u64;
    }
    println!(
        "MATCH: {done} bytes in {} clusters of {} bytes",
        clusters.len(),
        volume.cluster_size()
    );
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("verify_live is only implemented for macOS");
}
