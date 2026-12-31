# Read-only NTFS reader

This independent Rust crate uses the [ntfs library](https://github.com/ColinFinck/ntfs) and JNI. Gradle builds it for ARM64 Android with the NDK. It does not change the Windows Cargo build.

The Android USB library limits reads to one partition and caches 64 pages of up to 64 KiB. The Rust side looks up paths from the root, filters DOS aliases and reparse points, and streams unnamed data in chunks. Directories are limited to 50,000 index entries. Compressed and encrypted data streams are unsupported. The optional format-1 manifest is limited to 8 MiB.

## Tests

From this directory run `cargo test --locked`. To exercise the upstream sample disk, set NTFS_TEST_IMAGE to the path of the downloaded ntfs-0.4.0 crate's testdata/testfs1 and run `cargo test --locked -- --include-ignored`.

For the on-device debug smoke test, stage that same 2 MiB sample in the app-private no_backup/testfs1 using ADB run-as before cold start. The debug app checks a directory with 512 entries, maps two synthetic consoles, rejects an incomplete console list and verifies two pending downloads totalling 1,005 bytes. It removes the temporary downloads and fixture after success and records the result in the probe log. The sample is not included in the APK.
