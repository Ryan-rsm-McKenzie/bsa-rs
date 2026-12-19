use std::{fs, path::Path};

use anyhow::Context as _;
use ba2::{
    fo4::{
        Archive, ArchiveKey, ArchiveOptions, ChunkCompressionOptions, CompressionFormat, File,
        FileReadOptions, FileWriteOptions, Format, Version,
    },
    prelude::*,
    Borrowed,
};

#[test]
fn starfield_texture_ba2_lz4_extract_matches_uncompressed_write() -> anyhow::Result<()> {
    let dds_path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("data/fo4_dds_test")
        .join("Fence006_1K_Roughness.dds");
    let dds_bytes = fs::read(&dds_path).context("failed to read DDS fixture")?;
    let file_read_options = FileReadOptions::builder().format(Format::DX10).build();
    let mut file = File::read(Borrowed(&dds_bytes), &file_read_options)?;
    let file_write_options = FileWriteOptions::builder()
        .compression_format(CompressionFormat::LZ4)
        .build();
    let mut expected = Vec::new();
    file.write(&mut expected, &file_write_options)?;

    let chunk_compression_options = ChunkCompressionOptions::builder()
        .compression_format(CompressionFormat::LZ4)
        .build();
    for chunk in file.iter_mut() {
        *chunk = chunk.compress(&chunk_compression_options)?;
    }

    let key = ArchiveKey::from("Textures\\Fence006_1K_Roughness.dds");
    let mut archive = Archive::new();
    assert!(archive.insert(key.clone(), file).is_none());

    let archive_options = ArchiveOptions::builder()
        .format(Format::DX10)
        .version(Version::v3)
        .compression_format(CompressionFormat::LZ4)
        .strings(true)
        .build();
    let mut archive_bytes = Vec::new();
    archive.write(&mut archive_bytes, &archive_options)?;

    let (archive, read_options) = Archive::read(Borrowed(&archive_bytes))?;
    assert_eq!(read_options.version(), Version::v3);
    assert_eq!(read_options.format(), Format::DX10);
    assert_eq!(read_options.compression_format(), CompressionFormat::LZ4);
    let file = archive.get(&key).context("texture missing from BA2")?;
    assert!(file.iter().all(ba2::fo4::Chunk::is_compressed));

    let mut extracted = Vec::new();
    file.write(&mut extracted, &file_write_options)?;

    assert_eq!(extracted, expected);
    Ok(())
}
