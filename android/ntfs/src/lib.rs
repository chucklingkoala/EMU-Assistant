//! Read-only NTFS access. All offsets are relative to a single bounded partition.
use anyhow::{ensure, Context, Result};
use ntfs::indexes::NtfsFileNameIndex;
use ntfs::structured_values::{NtfsFileAttributeFlags as Flags, NtfsFileNamespace};
use ntfs::{Ntfs, NtfsAttributeFlags, NtfsReadSeek};
use serde_json::json;
use std::io::{Read, Seek};

#[cfg(target_os = "android")]
mod android;

fn inspect<T: Read + Seek>(
    fs: &mut T, path: &str, max_bytes: Option<u64>,
    output: impl FnMut(&mut T, &[u8]) -> Result<()>,
) -> Result<String> {
    access(fs, path, max_bytes, false, output)
}

fn access<T: Read + Seek>(
    fs: &mut T, path: &str, max_bytes: Option<u64>, size_only: bool,
    mut output: impl FnMut(&mut T, &[u8]) -> Result<()>,
) -> Result<String> {
    ensure!(path.len() <= 32768 && path.split('/').count() <= 128, "Path too deep");
    let mut ntfs = Ntfs::new(fs)?;
    ntfs.read_upcase_table(fs)?;
    let mut file = ntfs.root_directory(fs)?;
    if !path.is_empty() {
        for part in path.split('/') {
            ensure!(safe(part), "Invalid NTFS path component");
            let child = {
                let index = file.directory_index(fs)?;
                let mut finder = index.finder();
                let entry = NtfsFileNameIndex::find(&mut finder, &ntfs, fs, part)
                    .context("Entry not found")??;
                let key = entry.key().context("Missing entry key")??;
                ensure!(!key.file_attributes().contains(Flags::REPARSE_POINT), "Reparse points unsupported");
                entry.to_file(&ntfs, fs)?
            };
            file = child;
        }
    }
    if let Some(limit) = max_bytes {
        ensure!(!file.is_directory(), "Expected a file");
        let item = file.data(fs, "").context("No default data stream")??;
        let attr = item.to_attribute()?;
        ensure!(!attr.flags().intersects(NtfsAttributeFlags::COMPRESSED | NtfsAttributeFlags::ENCRYPTED),
                "Compressed or encrypted files unsupported");
        let mut value = attr.value(fs)?;
        let size = value.len();
        if size_only { return Ok(size.to_string()); }
        ensure!(size <= limit, "File exceeds size limit");
        let mut remaining = size;
        let mut buffer = vec![0; 128 * 1024];
        while remaining > 0 {
            let want = remaining.min(buffer.len() as u64) as usize;
            let n = value.read(fs, &mut buffer[..want])?;
            ensure!(n > 0 && n <= want, "Unexpected end of NTFS stream");
            output(fs, &buffer[..n])?;
            remaining -= n as u64;
        }
        return Ok(size.to_string());
    }

    let index = file.directory_index(fs)?;
    let mut iter = index.entries();
    let mut entries = Vec::new();
    let mut scanned = 0;
    while let Some(item) = iter.next(fs) {
        scanned += 1;
        ensure!(scanned <= 50000, "Directory exceeds 50000 entries");
        let key = item?.key().context("Missing filename")??;
        if key.namespace() == NtfsFileNamespace::Dos || key.file_attributes().contains(Flags::REPARSE_POINT) {
            continue;
        }
        let Ok(name) = key.name().to_string() else { continue; };
        if !safe(&name) || name.starts_with('$') { continue; }
        // The size in the index is only for display. Copies ask for the real one.
        entries.push(json!({"name": name, "dir": key.is_directory(), "size": key.data_size()}));
    }
    Ok(serde_json::to_string(&entries)?)
}

fn safe(name: &str) -> bool {
    !matches!(name, "" | "." | "..") && !name.contains(['/', '\\', ':', '\0'])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_unsafe_names() {
        for part in ["", "..", ".", "a/b", "a\\b", "x:y", "x\0"] {
            assert!(!safe(part));
        }
    }

    #[test]
    #[ignore = "set NTFS_TEST_IMAGE to ntfs-0.4.0/testdata/testfs1"]
    fn sample_disk() -> Result<()> {
        let mut disk = std::fs::File::open(std::env::var("NTFS_TEST_IMAGE")?)?;
        let root = inspect(&mut disk, "", None, |_, _| Ok(()))?;
        assert!(root.contains("many_subdirs"));
        let root: Vec<serde_json::Value> = serde_json::from_str(&root)?;
        assert!(root.iter().any(|e| e["name"] == "1000-bytes-file" && e["size"] == 1000));
        let list = inspect(&mut disk, "MANY_subdirs", None, |_, _| Ok(()))?;
        assert_eq!(serde_json::from_str::<Vec<serde_json::Value>>(&list)?.len(), 512);
        for (name, count) in [("file-with-12345", 1), ("1000-bytes-file", 200)] {
            let mut data = vec![];
            inspect(&mut disk, name, Some(1000), |_, chunk| {
                data.extend_from_slice(chunk);
                Ok(())
            })?;
            assert_eq!(data, b"12345".repeat(count));
        }
        assert!(inspect(&mut disk, "1000-bytes-file", Some(999), |_, _| Ok(())).is_err());
        assert_eq!(access(&mut disk, "1000-bytes-file", Some(0), true, |_, _| panic!())?, "1000");
        Ok(())
    }
}
