//! Raw-device helpers: device path validation and sector-aligned reading.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};

use fileresque_core::error::AppError;

/// `"disk8s2"` → `"/dev/rdisk8s2"`. Only `disk<N>` and `disk<N>s<M>` are accepted.
///
/// # Errors
///
/// [`AppError::Internal`] for any other identifier.
pub fn raw_device_path(disk_id: &str) -> Result<String, AppError> {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let valid = disk_id.strip_prefix("disk").is_some_and(|rest| {
        rest.split_once('s')
            .map_or_else(|| digits(rest), |(d, s)| digits(d) && digits(s))
    });
    if valid {
        Ok(format!("/dev/r{disk_id}"))
    } else {
        Err(AppError::Internal(format!("Invalid disk_id: {disk_id}")))
    }
}

/// Positioned read that does not depend on a shared file cursor.
pub trait ReadAt {
    /// Read into `buf` starting at `offset`.
    ///
    /// # Errors
    ///
    /// Any I/O error from the source.
    fn read_at(&self, buf: &mut [u8], offset: u64) -> io::Result<usize>;
}

impl ReadAt for File {
    #[cfg(unix)]
    fn read_at(&self, buf: &mut [u8], offset: u64) -> io::Result<usize> {
        std::os::unix::fs::FileExt::read_at(self, buf, offset)
    }

    #[cfg(windows)]
    fn read_at(&self, buf: &mut [u8], offset: u64) -> io::Result<usize> {
        std::os::windows::fs::FileExt::seek_read(self, buf, offset)
    }
}

impl<T: ReadAt + ?Sized> ReadAt for std::sync::Arc<T> {
    fn read_at(&self, buf: &mut [u8], offset: u64) -> io::Result<usize> {
        (**self).read_at(buf, offset)
    }
}

/// Alignment of every device read; a multiple of both 512 and 4096 byte sectors.
const SECTOR: u64 = 4096;
/// Largest single device read.
const MAX_SPAN: u64 = 1 << 20;

/// `Read + Seek` over a raw device, which only accepts sector-aligned reads.
pub struct SectorReader<R> {
    inner: R,
    len: u64,
    pos: u64,
}

impl<R: ReadAt> SectorReader<R> {
    /// `len` is the device size; a device cannot report it through `seek`.
    pub fn new(inner: R, len: u64) -> Self {
        Self { inner, len, pos: 0 }
    }
}

impl<R: ReadAt> Read for SectorReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let left = self.len.saturating_sub(self.pos);
        let want = left.min(buf.len() as u64).min(MAX_SPAN);
        if want == 0 {
            return Ok(0);
        }
        let start = self.pos - self.pos % SECTOR;
        let span = (self.pos + want).next_multiple_of(SECTOR) - start;
        let mut aligned = vec![0u8; usize::try_from(span).map_err(io::Error::other)?];
        let got = self.inner.read_at(&mut aligned, start)?;
        let skip = usize::try_from(self.pos - start).map_err(io::Error::other)?;
        let wanted = usize::try_from(want).map_err(io::Error::other)?;
        let n = got.saturating_sub(skip).min(wanted);
        if n > 0 {
            buf[..n].copy_from_slice(&aligned[skip..skip + n]);
        }
        self.pos += n as u64;
        Ok(n)
    }
}

impl<R: ReadAt> Seek for SectorReader<R> {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let target = match to {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::End(d) => self.len.checked_add_signed(d),
            SeekFrom::Current(d) => self.pos.checked_add_signed(d),
        };
        self.pos = target.ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
        Ok(self.pos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A device that rejects unaligned reads, as a raw device does.
    struct Strict(Vec<u8>);

    impl ReadAt for Strict {
        fn read_at(&self, buf: &mut [u8], offset: u64) -> io::Result<usize> {
            if !offset.is_multiple_of(SECTOR) || !(buf.len() as u64).is_multiple_of(SECTOR) {
                return Err(io::Error::from(io::ErrorKind::InvalidInput));
            }
            let from = usize::try_from(offset)
                .map_err(io::Error::other)?
                .min(self.0.len());
            let n = buf.len().min(self.0.len() - from);
            buf[..n].copy_from_slice(&self.0[from..from + n]);
            Ok(n)
        }
    }

    #[test]
    fn raw_device_path_accepts_only_disks_and_partitions() {
        for id in ["disk0", "disk12", "disk8s2"] {
            let expected = format!("/dev/r{id}");
            assert!(
                matches!(raw_device_path(id), Ok(p) if p == expected),
                "{id}"
            );
        }
        for id in [
            "",
            "disk",
            "sda",
            "diskX",
            "disk1s",
            "disks1",
            "disk1s2s3",
            "disk1/../x",
            "disk1 -w",
        ] {
            assert!(raw_device_path(id).is_err(), "{id}");
        }
    }

    #[test]
    fn unaligned_reads_return_the_right_bytes() -> io::Result<()> {
        let data: Vec<u8> = (0..10_000u32).map(|i| (i % 251) as u8).collect();
        let mut reader = SectorReader::new(Strict(data.clone()), data.len() as u64);
        for (offset, len) in [(0usize, 1usize), (3, 4), (4090, 20), (5000, 5000)] {
            let mut buf = vec![0u8; len];
            reader.seek(SeekFrom::Start(offset as u64))?;
            reader.read_exact(&mut buf)?;
            assert_eq!(buf, data[offset..offset + len], "offset {offset}");
        }
        Ok(())
    }

    #[test]
    fn reads_stop_at_the_device_end_and_bad_seeks_fail() -> io::Result<()> {
        let mut reader = SectorReader::new(Strict(vec![7; 5000]), 5000);
        assert_eq!(reader.seek(SeekFrom::End(-2))?, 4998);
        let mut buf = [0u8; 16];
        assert_eq!(reader.read(&mut buf)?, 2);
        assert_eq!(reader.read(&mut buf)?, 0);
        assert_eq!(reader.seek(SeekFrom::Current(100))?, 5100);
        assert_eq!(reader.read(&mut buf)?, 0);
        assert!(reader.seek(SeekFrom::End(-6000)).is_err());
        Ok(())
    }
}
