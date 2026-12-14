# Performance

## How to measure

```bash
# Create 1,000,000 files (about 40 MB on disk) in a scratch folder
cargo run --release -p spacerise-core --example gen_tree -- /tmp/spacerise-bench 1000000
# Scan it three times
cargo run --release -p spacerise-core --example bench_scan -- /tmp/spacerise-bench 3
```

## Results

Apple Silicon Mac, 18 cores, APFS SSD, warm file-system cache.

| Tool | Entries | Wall time | Peak memory |
|---|---|---|---|
| `spacerise` scan, first version | 1,010,111 | 2.1 s | 476 MB |
| `spacerise` scan, shared parent paths | 1,010,111 | 2.1–2.4 s | 334 MB |
| `spacerise` scan, name buffers + depth index | 1,010,111 | 2.0–2.4 s | **~200 MB** |
| `du -sk` (single-threaded) | 1,010,111 | 5.2 s | — |

Most of the time is spent in the kernel (`lstat`), spread over all cores.

Real folders on the same Mac: `~/Library` (444,514 files) scans in 2.1 s; a duplicate search
over `~/.cargo` (1.1 GB) takes 0.1 s, because only files that share a size are ever read.

## What was optimised

- **Shared parent paths.** During the walk each entry used to keep its full path. Entries
  now keep only their name and a reference-counted pointer to their parent folder's path,
  shared by all siblings (worker threads see a folder's entries together, so a one-item
  cache is enough). Peak memory went down by 30% at the same speed.
- **No copy while building the tree.** Entries are bucketed by depth and moved straight into
  the tree, so names are never copied.
- **Compact tree.** Nodes link to each other with `u32` indices (parent, first child, next
  sibling) instead of per-node vectors, and are 64 bytes each: dates use a sentinel instead
  of `Option`, counters are 32-bit.
- **Names in buffers, not allocations.** Names live back to back in one buffer per worker
  batch during the walk and in one buffer for the whole tree afterwards (bytes on Unix,
  UTF-16 on Windows, so non-UTF-8 names stay exact). That replaces two million small
  allocations per million files.
- **No copies while ordering.** Building the tree needs parents before children. A counting
  sort produces an 8-byte index per entry instead of copying every record into per-depth
  vectors, which used to cost 70+ MB at the peak.

Peak memory is measured with macOS's "peak memory footprint" (`/usr/bin/time -l`), which,
unlike the maximum resident size, does not count memory the allocator has already freed.
