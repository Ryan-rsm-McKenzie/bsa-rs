use crate::{
    containers::CompressableBytes,
    derive,
    fo4::{
        ArchiveOptions, Chunk, ChunkCompressionOptions, CompressionFormat, CompressionLevel, Error,
        Format, Result,
    },
    io::Source,
    CompressionResult, Sealed,
};
use core::{
    fmt::{self, Debug, Display, Formatter},
    num::NonZeroU32,
    ops::{Index, IndexMut, Range, RangeBounds},
    result,
};
use dds::header::{
    AlphaMode, Dx10Header as DdsDx10Header, Dx9Header, DxgiFormat, Header as DdsHeader, MiscFlags,
    ParseOptions, ResourceDimension,
};
use dds::{DataLayout, DataRegion, PixelInfo, Size};
use std::{
    error,
    io::{Cursor, Write},
};

/// File is at chunk capacity.
pub struct CapacityError<'bytes>(Chunk<'bytes>);

impl<'bytes> CapacityError<'bytes> {
    #[must_use]
    pub fn into_element(self) -> Chunk<'bytes> {
        self.0
    }
}

impl Debug for CapacityError<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        <Self as Display>::fmt(self, f)
    }
}

impl Display for CapacityError<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "could not insert another chunk because the file was already full"
        )
    }
}

impl error::Error for CapacityError<'_> {}

/// See also [`FileReadOptions`](ReadOptions).
#[derive(Debug, Default)]
#[repr(transparent)]
pub struct ReadOptionsBuilder(ReadOptions);

impl ReadOptionsBuilder {
    #[must_use]
    pub fn build(self) -> ReadOptions {
        self.0
    }

    #[must_use]
    pub fn compression_format(mut self, compression_format: CompressionFormat) -> Self {
        self.0.compression_options.compression_format = compression_format;
        self
    }

    #[must_use]
    pub fn compression_level(mut self, compression_level: CompressionLevel) -> Self {
        self.0.compression_options.compression_level = compression_level;
        self
    }

    #[must_use]
    pub fn compression_result(mut self, compression_result: CompressionResult) -> Self {
        self.0.compression_result = compression_result;
        self
    }

    #[must_use]
    pub fn format(mut self, format: Format) -> Self {
        self.0.format = format;
        self
    }

    /// This setting corresponds to the _Single Mip Chunk Area_ setting from _Archive2.exe_.
    /// This is __not__ the same as the size of the texture itself.
    /// This is a heuristic for splitting mips into [chunks](Chunk).
    /// Using anything other than the default setting is almost always a mistake.
    /// Do not change this setting unless you know what you're doing.
    #[must_use]
    pub fn mip_chunk_height(mut self, mip_chunk_height: usize) -> Self {
        self.0.mip_chunk_height = mip_chunk_height;
        self
    }

    /// See also [`mip_chunk_height`](Self::mip_chunk_height).
    #[must_use]
    pub fn mip_chunk_width(mut self, mip_chunk_width: usize) -> Self {
        self.0.mip_chunk_width = mip_chunk_width;
        self
    }

    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

impl From<ArchiveOptions> for ReadOptionsBuilder {
    fn from(value: ArchiveOptions) -> Self {
        (&value).into()
    }
}

impl From<&ArchiveOptions> for ReadOptionsBuilder {
    fn from(value: &ArchiveOptions) -> Self {
        Self(value.into())
    }
}

/// Common parameters to configure how files are read.
///
/// ```rust
/// use ba2::{
///     fo4::{CompressionFormat, CompressionLevel, FileReadOptions, Format},
///     CompressionResult,
/// };
///
/// // Read and compress a file for FO4/FO76, GNRL format
/// let _ = FileReadOptions::builder()
///     .format(Format::GNRL)
///     .compression_format(CompressionFormat::Zip)
///     .compression_level(CompressionLevel::FO4)
///     .compression_result(CompressionResult::Compressed)
///     .build();
///
/// // Read and compress a file for FO4/FO76, DX10 format
/// let _ = FileReadOptions::builder()
///     .format(Format::DX10)
///     .compression_format(CompressionFormat::Zip)
///     .compression_level(CompressionLevel::FO4)
///     .compression_result(CompressionResult::Compressed)
///     .build();
///
/// // Read and compress a file for FO4 on the xbox, GNRL format
/// let _ = FileReadOptions::builder()
///     .format(Format::GNRL)
///     .compression_format(CompressionFormat::Zip)
///     .compression_level(CompressionLevel::FO4Xbox)
///     .compression_result(CompressionResult::Compressed)
///     .build();
///
/// // Read and compress a file for FO4 on the xbox, DX10 format
/// let _ = FileReadOptions::builder()
///     .format(Format::DX10)
///     .compression_format(CompressionFormat::Zip)
///     .compression_level(CompressionLevel::FO4Xbox)
///     .compression_result(CompressionResult::Compressed)
///     .build();
///
/// // Read and compress a file for SF, GNRL format
/// let _ = FileReadOptions::builder()
///     .format(Format::GNRL)
///     .compression_format(CompressionFormat::Zip)
///     .compression_level(CompressionLevel::SF)
///     .compression_result(CompressionResult::Compressed)
///     .build();
///
/// // Read and compress a file for SF, DX10 format
/// let _ = FileReadOptions::builder()
///     .format(Format::DX10)
///     .compression_format(CompressionFormat::LZ4)
///     .compression_result(CompressionResult::Compressed)
///     .build();
/// ```
#[derive(Clone, Copy, Debug)]
pub struct ReadOptions {
    format: Format,
    mip_chunk_width: usize,
    mip_chunk_height: usize,
    compression_options: ChunkCompressionOptions,
    compression_result: CompressionResult,
}

impl ReadOptions {
    #[must_use]
    pub fn builder() -> ReadOptionsBuilder {
        ReadOptionsBuilder::new()
    }

    #[must_use]
    pub fn compression_format(&self) -> CompressionFormat {
        self.compression_options.compression_format
    }

    #[must_use]
    pub fn compression_level(&self) -> CompressionLevel {
        self.compression_options.compression_level
    }

    #[must_use]
    pub fn compression_result(&self) -> CompressionResult {
        self.compression_result
    }

    #[must_use]
    pub fn format(&self) -> Format {
        self.format
    }

    #[must_use]
    pub fn mip_chunk_height(&self) -> usize {
        self.mip_chunk_height
    }

    #[must_use]
    pub fn mip_chunk_width(&self) -> usize {
        self.mip_chunk_width
    }
}

impl Default for ReadOptions {
    fn default() -> Self {
        Self {
            format: Format::default(),
            mip_chunk_width: 512,
            mip_chunk_height: 512,
            compression_options: ChunkCompressionOptions::default(),
            compression_result: CompressionResult::default(),
        }
    }
}

impl From<ArchiveOptions> for ReadOptions {
    fn from(value: ArchiveOptions) -> Self {
        (&value).into()
    }
}

impl From<&ArchiveOptions> for ReadOptions {
    fn from(value: &ArchiveOptions) -> Self {
        Self {
            format: value.format(),
            compression_options: value.into(),
            ..Default::default()
        }
    }
}

/// See also [`FileWriteOptions`](WriteOptions).
#[derive(Debug, Default)]
#[repr(transparent)]
pub struct WriteOptionsBuilder(WriteOptions);

impl WriteOptionsBuilder {
    #[must_use]
    pub fn build(self) -> WriteOptions {
        self.0
    }

    #[must_use]
    pub fn compression_format(mut self, compression_format: CompressionFormat) -> Self {
        self.0.compression_format = compression_format;
        self
    }

    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

impl From<ArchiveOptions> for WriteOptionsBuilder {
    fn from(value: ArchiveOptions) -> Self {
        (&value).into()
    }
}

impl From<&ArchiveOptions> for WriteOptionsBuilder {
    fn from(value: &ArchiveOptions) -> Self {
        Self(value.into())
    }
}

/// Common parameters to configure how files are written.
///
/// ```rust
/// use ba2::fo4::{CompressionFormat, FileWriteOptions, Format};
///
/// // Write a file for FO4/FO76
/// let _ = FileWriteOptions::builder()
///     .compression_format(CompressionFormat::Zip)
///     .build();
///
/// // Write a file for SF, GNRL format
/// let _ = FileWriteOptions::builder()
///     .compression_format(CompressionFormat::Zip)
///     .build();
///
/// // Write a file for SF, DX10 format
/// let _ = FileWriteOptions::builder()
///     .compression_format(CompressionFormat::LZ4)
///     .build();
/// ```
#[derive(Clone, Copy, Debug, Default)]
pub struct WriteOptions {
    compression_format: CompressionFormat,
}

impl WriteOptions {
    #[must_use]
    pub fn builder() -> WriteOptionsBuilder {
        WriteOptionsBuilder::new()
    }

    #[must_use]
    pub fn compression_format(&self) -> CompressionFormat {
        self.compression_format
    }
}

impl From<ArchiveOptions> for WriteOptions {
    fn from(value: ArchiveOptions) -> Self {
        (&value).into()
    }
}

impl From<&ArchiveOptions> for WriteOptions {
    fn from(value: &ArchiveOptions) -> Self {
        Self {
            compression_format: value.compression_format(),
        }
    }
}

/// File header for DX10 archives.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct DX10 {
    pub height: u16,
    pub width: u16,
    pub mip_count: u8,
    pub format: u8,
    pub flags: u8,
    pub tile_mode: u8,
}

/// File header for GNMF archives.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GNMF {
    /// See [here](https://github.com/tge-was-taken/GFD-Studio/blob/dad6c2183a6ec0716c3943b71991733bfbd4649d/GFDLibrary/Textures/GNF/GNFTexture.cs#L529-L536) for more info.
    pub metadata: [u32; 8],
}

impl Default for GNMF {
    fn default() -> Self {
        Self {
            metadata: [0, 0, 0x7000_0000, 0x90D0_0FAC, 1, 0, 0, 0],
        }
    }
}

fn set_gnmf_field(
    metadata: &mut [u32; 8],
    slot: usize,
    shift: u32,
    width: u32,
    value: u32,
) -> Result<()> {
    let value_mask = (1_u32 << width) - 1;
    if value > value_mask {
        return Err(Error::IntegralTruncation);
    }
    let mask = value_mask << shift;
    metadata[slot] = (metadata[slot] & !mask) | (value << shift);
    Ok(())
}

fn gnmf_field(metadata: &[u32; 8], slot: usize, shift: u32, width: u32) -> u32 {
    (metadata[slot] >> shift) & ((1_u32 << width) - 1)
}

fn dx10_header_from_dds(header: &DdsHeader) -> Result<DdsDx10Header> {
    header
        .dx10()
        .cloned()
        .or_else(|| header.dx9().and_then(Dx9Header::to_dx10))
        .ok_or(Error::NotImplemented)
}

impl TryFrom<&DdsHeader> for GNMF {
    type Error = Error;

    fn try_from(header: &DdsHeader) -> Result<Self> {
        let dx10 = dx10_header_from_dds(header)?;
        let (surface_format, channel_type) = match dx10.dxgi_format {
            DxgiFormat::R8G8B8A8_UNORM => (0xA, 0x0),
            DxgiFormat::R8G8B8A8_UNORM_SRGB => (0xA, 0x9),
            DxgiFormat::R8G8B8A8_UINT => (0xA, 0x4),
            DxgiFormat::R8G8B8A8_SNORM => (0xA, 0x1),
            DxgiFormat::R8G8B8A8_SINT => (0xA, 0x5),
            DxgiFormat::BC1_UNORM => (0x23, 0x0),
            DxgiFormat::BC1_UNORM_SRGB => (0x23, 0x9),
            DxgiFormat::BC2_UNORM => (0x24, 0x0),
            DxgiFormat::BC2_UNORM_SRGB => (0x24, 0x9),
            DxgiFormat::BC3_UNORM => (0x25, 0x0),
            DxgiFormat::BC3_UNORM_SRGB => (0x25, 0x9),
            DxgiFormat::BC4_UNORM => (0x26, 0x0),
            DxgiFormat::BC4_SNORM => (0x26, 0x1),
            DxgiFormat::BC5_UNORM => (0x27, 0x0),
            DxgiFormat::BC5_SNORM => (0x27, 0x1),
            DxgiFormat::BC6H_UF16 | DxgiFormat::BC6H_SF16 => (0x28, 0x7),
            DxgiFormat::BC7_UNORM => (0x29, 0x0),
            DxgiFormat::BC7_UNORM_SRGB => (0x29, 0x9),
            _ => return Err(Error::NotImplemented),
        };

        let texture_type = if dx10.is_cube_map() {
            0xB
        } else {
            match dx10.resource_dimension {
                ResourceDimension::Texture1D => 0x8,
                ResourceDimension::Texture2D => 0x9,
                ResourceDimension::Texture3D => 0xA,
            }
        };
        let array_size = if dx10.is_cube_map() {
            dx10.array_size
                .checked_mul(6)
                .ok_or(Error::IntegralOverflow)?
        } else {
            dx10.array_size
        };
        let last_array_slice = array_size.checked_sub(1).ok_or(Error::NotImplemented)?;

        let mut result = Self::default();
        set_gnmf_field(&mut result.metadata, 1, 20, 6, surface_format)?;
        set_gnmf_field(&mut result.metadata, 1, 26, 4, channel_type)?;
        set_gnmf_field(
            &mut result.metadata,
            2,
            0,
            14,
            dx10.width.checked_sub(1).ok_or(Error::NotImplemented)?,
        )?;
        set_gnmf_field(
            &mut result.metadata,
            2,
            14,
            14,
            dx10.height.checked_sub(1).ok_or(Error::NotImplemented)?,
        )?;
        set_gnmf_field(&mut result.metadata, 3, 16, 4, dx10.mipmap_count.get() - 1)?;
        set_gnmf_field(&mut result.metadata, 3, 28, 4, texture_type)?;
        set_gnmf_field(
            &mut result.metadata,
            4,
            0,
            13,
            dx10.depth
                .unwrap_or(1)
                .checked_sub(1)
                .ok_or(Error::NotImplemented)?,
        )?;
        set_gnmf_field(&mut result.metadata, 5, 13, 13, last_array_slice)?;
        Ok(result)
    }
}

impl TryFrom<&GNMF> for DdsHeader {
    type Error = Error;

    fn try_from(gnmf: &GNMF) -> Result<Self> {
        let surface_format = gnmf_field(&gnmf.metadata, 1, 20, 6);
        let channel_type = gnmf_field(&gnmf.metadata, 1, 26, 4);
        let dxgi_format = match (surface_format, channel_type) {
            (0xA, 0x0) => DxgiFormat::R8G8B8A8_UNORM,
            (0xA, 0x9) => DxgiFormat::R8G8B8A8_UNORM_SRGB,
            (0xA, 0x4) => DxgiFormat::R8G8B8A8_UINT,
            (0xA, 0x1) => DxgiFormat::R8G8B8A8_SNORM,
            (0xA, 0x5) => DxgiFormat::R8G8B8A8_SINT,
            (0x23, 0x0) => DxgiFormat::BC1_UNORM,
            (0x23, 0x9) => DxgiFormat::BC1_UNORM_SRGB,
            (0x24, 0x0) => DxgiFormat::BC2_UNORM,
            (0x24, 0x9) => DxgiFormat::BC2_UNORM_SRGB,
            (0x25, 0x0) => DxgiFormat::BC3_UNORM,
            (0x25, 0x9) => DxgiFormat::BC3_UNORM_SRGB,
            (0x26, 0x0) => DxgiFormat::BC4_UNORM,
            (0x26, 0x1) => DxgiFormat::BC4_SNORM,
            (0x27, 0x0) => DxgiFormat::BC5_UNORM,
            (0x27, 0x1) => DxgiFormat::BC5_SNORM,
            (0x28, _) => DxgiFormat::BC6H_UF16,
            (0x29, 0x0) => DxgiFormat::BC7_UNORM,
            (0x29, 0x9) => DxgiFormat::BC7_UNORM_SRGB,
            _ => return Err(Error::NotImplemented),
        };

        let texture_type = gnmf_field(&gnmf.metadata, 3, 28, 4);
        let is_cube_map = texture_type == 0xB;
        let resource_dimension = match texture_type {
            0x8 => ResourceDimension::Texture1D,
            0x9 | 0xB => ResourceDimension::Texture2D,
            0xA => ResourceDimension::Texture3D,
            _ => return Err(Error::NotImplemented),
        };
        let first_array_slice = gnmf_field(&gnmf.metadata, 5, 0, 13);
        let last_array_slice = gnmf_field(&gnmf.metadata, 5, 13, 13);
        let array_count = last_array_slice
            .checked_sub(first_array_slice)
            .and_then(|count| count.checked_add(1))
            .ok_or(Error::NotImplemented)?;
        let array_size = if is_cube_map {
            if array_count % 6 != 0 {
                return Err(Error::NotImplemented);
            }
            array_count / 6
        } else {
            array_count
        };
        let width = gnmf_field(&gnmf.metadata, 2, 0, 14) + 1;
        let height = gnmf_field(&gnmf.metadata, 2, 14, 14) + 1;
        let depth = gnmf_field(&gnmf.metadata, 4, 0, 13) + 1;
        let mipmaps = gnmf_field(&gnmf.metadata, 3, 16, 4) + 1;

        Ok(Self::Dx10(DdsDx10Header {
            height,
            width,
            depth: (resource_dimension == ResourceDimension::Texture3D).then_some(depth),
            mipmap_count: NonZeroU32::new(mipmaps).ok_or(Error::NotImplemented)?,
            dxgi_format,
            resource_dimension,
            misc_flag: if is_cube_map {
                MiscFlags::TEXTURE_CUBE
            } else {
                MiscFlags::empty()
            },
            array_size,
            alpha_mode: AlphaMode::Unknown,
        }))
    }
}

/// Optionally present file header.
///
/// The header variant must match the archive [`Format`] when writing.
#[allow(clippy::upper_case_acronyms)]
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub enum Header {
    #[default]
    GNRL,
    DX10(DX10),
    GNMF(GNMF),
}

impl From<DX10> for Header {
    fn from(value: DX10) -> Self {
        Self::DX10(value)
    }
}

impl From<GNMF> for Header {
    fn from(value: GNMF) -> Self {
        Self::GNMF(value)
    }
}

#[derive(Clone, Copy)]
struct DdsSurface {
    offset: u64,
    len: u64,
}

fn collect_surfaces(surfaces: impl IntoIterator<Item = dds::SurfaceDescriptor>) -> Vec<DdsSurface> {
    surfaces
        .into_iter()
        .map(|surface| DdsSurface {
            offset: surface.data_offset(),
            len: surface.data_len(),
        })
        .collect()
}

fn dds_surfaces(layout: DataLayout) -> (PixelInfo, Vec<DdsSurface>) {
    match layout {
        DataLayout::Texture(texture) => {
            (texture.pixel_info(), collect_surfaces(texture.iter_mips()))
        }
        DataLayout::Volume(volume) => (
            volume.pixel_info(),
            collect_surfaces(volume.iter_mips().flat_map(|mip| mip.iter_depth_slices())),
        ),
        DataLayout::TextureArray(array) => (
            array.pixel_info(),
            collect_surfaces(array.iter().flat_map(|texture| texture.iter_mips())),
        ),
    }
}

type Container<'bytes> = Vec<Chunk<'bytes>>;

/// Represents a file within the FO4 virtual filesystem.
#[derive(Clone, Debug, Default)]
pub struct File<'bytes> {
    pub(crate) chunks: Container<'bytes>,
    pub header: Header,
}

impl Sealed for File<'_> {}

derive::reader_with_options!(File: ReadOptions);

impl<'bytes> File<'bytes> {
    #[must_use]
    pub fn as_mut_ptr(&mut self) -> *mut Chunk<'bytes> {
        self.chunks.as_mut_ptr()
    }

    #[must_use]
    pub fn as_mut_slice(&mut self) -> &mut [Chunk<'bytes>] {
        self.chunks.as_mut_slice()
    }

    #[must_use]
    pub fn as_ptr(&self) -> *const Chunk<'bytes> {
        self.chunks.as_ptr()
    }

    #[must_use]
    pub fn as_slice(&self) -> &[Chunk<'bytes>] {
        self.chunks.as_slice()
    }

    pub fn clear(&mut self) {
        self.chunks.clear();
    }

    /// # Panics
    ///
    /// Panics if [`start_bound`](RangeBounds::start_bound) exceeds [`end_bound`](RangeBounds::end_bound), or if [`end_bound`](RangeBounds::end_bound) exceeds [`len`](Self::len).
    pub fn drain<R>(&mut self, range: R) -> impl Iterator<Item = Chunk<'bytes>> + '_
    where
        R: RangeBounds<usize>,
    {
        self.chunks.drain(range)
    }

    /// # Panics
    ///
    /// Panics if `index` exceeds [`len`](Self::len), or [`is_full`](Self::is_full).
    pub fn insert(&mut self, index: usize, element: Chunk<'bytes>) {
        self.try_insert(index, element).unwrap();
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.chunks.is_empty()
    }

    #[must_use]
    pub fn is_full(&self) -> bool {
        self.len() >= 4
    }

    pub fn iter(&self) -> impl Iterator<Item = &Chunk<'bytes>> {
        self.chunks.iter()
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut Chunk<'bytes>> {
        self.chunks.iter_mut()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.chunks.len()
    }

    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn pop(&mut self) -> Option<Chunk<'bytes>> {
        self.chunks.pop()
    }

    /// # Panics
    ///
    /// Panics if [`is_full`](Self::is_full).
    pub fn push(&mut self, element: Chunk<'bytes>) {
        self.try_push(element).unwrap();
    }

    #[must_use]
    pub fn remaining_capacity(&self) -> usize {
        4usize.saturating_sub(self.len())
    }

    /// # Panics
    ///
    /// Panics if `index` exceeds [`len`](Self::len).
    pub fn remove(&mut self, index: usize) -> Chunk<'bytes> {
        self.chunks.remove(index)
    }

    pub fn retain_mut<F>(&mut self, f: F)
    where
        F: FnMut(&mut Chunk<'bytes>) -> bool,
    {
        self.chunks.retain_mut(f);
    }

    /// # Panics
    ///
    /// Panics if `index` exceeds [`len`](Self::len), or [`is_empty`](Self::is_empty).
    pub fn swap_remove(&mut self, index: usize) -> Chunk<'bytes> {
        self.try_swap_remove(index).unwrap()
    }

    pub fn truncate(&mut self, len: usize) {
        self.chunks.truncate(len);
    }

    /// # Panics
    ///
    /// Panics if `index` exceeds [`len`](Self::len).
    pub fn try_insert(
        &mut self,
        index: usize,
        element: Chunk<'bytes>,
    ) -> result::Result<(), CapacityError<'bytes>> {
        if self.is_full() {
            Err(CapacityError(element))
        } else {
            self.do_reserve();
            self.chunks.insert(index, element);
            Ok(())
        }
    }

    pub fn try_push(
        &mut self,
        element: Chunk<'bytes>,
    ) -> result::Result<(), CapacityError<'bytes>> {
        if self.is_full() {
            Err(CapacityError(element))
        } else {
            self.do_reserve();
            self.chunks.push(element);
            Ok(())
        }
    }

    /// # Panics
    ///
    /// Panics if `index` exceeds [`len`](Self::len).
    pub fn try_swap_remove(&mut self, index: usize) -> Option<Chunk<'bytes>> {
        if index < self.len() {
            Some(self.chunks.swap_remove(index))
        } else {
            None
        }
    }

    pub fn write<Out>(&self, stream: &mut Out, options: &WriteOptions) -> Result<()>
    where
        Out: ?Sized + Write,
    {
        match &self.header {
            Header::GNRL => self.write_gnrl(stream, *options),
            Header::DX10(x) => self.write_dx10(stream, *options, *x),
            Header::GNMF(_) => Err(Error::NotImplemented), //self.write_gnmf(stream, *options, x)?,
        }
    }

    fn do_reserve(&mut self) {
        match self.len() {
            0 | 3 => self.chunks.reserve_exact(1),
            1 => self.chunks.reserve_exact(3),
            2 => self.chunks.reserve_exact(2),
            _ => (),
        }
    }

    fn do_read<In>(stream: &mut In, options: &ReadOptions) -> Result<Self>
    where
        In: ?Sized + Source<'bytes>,
    {
        let mut this = match options.format {
            Format::GNRL => Self::read_gnrl(stream),
            Format::DX10 => Self::read_dx10(stream, options),
            Format::GNMF => Err(Error::NotImplemented), // Self::read_gnmf(stream, options),
        }?;

        if options.compression_result == CompressionResult::Compressed {
            for chunk in &mut this {
                *chunk = chunk.compress(&options.compression_options)?;
            }
        }

        Ok(this)
    }

    fn make_chunks(
        data: &[u8],
        data_offset: usize,
        dds_header: &DdsHeader,
        layout: DataLayout,
        options: &ReadOptions,
    ) -> Result<Vec<Chunk<'bytes>>> {
        let (pixel_info, images) = dds_surfaces(layout);
        let mip_count = usize::try_from(dds_header.mipmap_count().get())?;
        let last_mip = mip_count - 1;

        let chunk_from_mips = |range: Range<usize>| -> Result<Chunk<'bytes>> {
            let start_mip = range.start.min(last_mip).try_into()?;
            let end_mip = (range.end - 1).min(last_mip).try_into()?;
            let mut bytes = Vec::new();
            for image in &images[range] {
                let offset = usize::try_from(image.offset)?;
                let len = usize::try_from(image.len)?;
                let start = data_offset
                    .checked_add(offset)
                    .ok_or(Error::IntegralOverflow)?;
                let end = start.checked_add(len).ok_or(Error::IntegralOverflow)?;
                let pixels = data
                    .get(start..end)
                    .ok_or_else(|| Error::Io(std::io::ErrorKind::UnexpectedEof.into()))?;
                bytes.extend_from_slice(pixels);
            }
            Ok(Chunk {
                bytes: CompressableBytes::from_owned(bytes.into(), None),
                mips: Some(start_mip..=end_mip),
            })
        };

        let chunks = if images.is_empty() {
            Vec::new()
        } else if dds_header.is_cube_map() {
            vec![chunk_from_mips(0..images.len())?]
        } else {
            let pitch_size = Size::new(
                options.mip_chunk_width.try_into()?,
                options.mip_chunk_height.try_into()?,
            );
            let chunk_size = pixel_info
                .surface_bytes(pitch_size)
                .ok_or(Error::IntegralOverflow)?;

            let mut chunks = Vec::with_capacity(4);
            let mut size = 0_u64;
            let mut start = 0;
            let mut stop = 0;
            loop {
                let image_size = images[stop].len;
                if size == 0
                    || size
                        .checked_add(image_size)
                        .ok_or(Error::IntegralOverflow)?
                        < chunk_size
                {
                    size += image_size;
                } else {
                    chunks.push(chunk_from_mips(start..stop)?);
                    start = stop;
                    size = image_size;
                }

                if chunks.len() == 3 {
                    break;
                }

                stop += 1;
                if stop == images.len() {
                    break;
                }
            }

            if stop < images.len() {
                chunks.push(chunk_from_mips(stop..images.len())?);
            } else {
                chunks.push(chunk_from_mips(start..stop)?);
            }

            debug_assert!(chunks.len() <= 4);
            chunks
        };

        Ok(chunks)
    }

    fn read_dx10<In>(stream: &In, options: &ReadOptions) -> Result<Self>
    where
        In: ?Sized + Source<'bytes>,
    {
        let data = stream.as_bytes();
        let file_len = u64::try_from(data.len())?;
        let mut reader = Cursor::new(data);
        let parse_options = ParseOptions::new_permissive(Some(file_len));
        let dds_header = DdsHeader::read(&mut reader, &parse_options)
            .map_err(|error| Error::Dds(error.into()))?;
        let layout = DataLayout::from_header(&dds_header)?;
        let dx10_header = dds_header
            .dx10()
            .cloned()
            .or_else(|| dds_header.dx9().and_then(Dx9Header::to_dx10))
            .ok_or(Error::NotImplemented)?;
        let header = DX10 {
            height: dds_header.height().try_into()?,
            width: dds_header.width().try_into()?,
            mip_count: dds_header.mipmap_count().get().try_into()?,
            format: u32::from(dx10_header.dxgi_format).try_into()?,
            flags: dds_header.is_cube_map().into(),
            tile_mode: 8,
        };

        let chunks = Self::make_chunks(
            data,
            usize::try_from(reader.position())?,
            &dds_header,
            layout,
            options,
        )?;
        Ok(Self {
            chunks,
            header: header.into(),
        })
    }

    #[allow(clippy::unnecessary_wraps)]
    fn read_gnrl<In>(stream: &mut In) -> Result<Self>
    where
        In: ?Sized + Source<'bytes>,
    {
        let bytes = stream.read_bytes_to_end().into_compressable(None);
        let chunk = Chunk { bytes, mips: None };
        Ok([chunk].into_iter().collect())
    }

    fn write_dx10<Out>(&self, mut stream: &mut Out, options: WriteOptions, dx10: DX10) -> Result<()>
    where
        Out: ?Sized + Write,
    {
        let is_cubemap = (dx10.flags & 1) != 0;
        let dx10_header = DdsDx10Header {
            height: dx10.height.into(),
            width: dx10.width.into(),
            depth: None,
            mipmap_count: NonZeroU32::new(dx10.mip_count.into()).ok_or(Error::NotImplemented)?,
            dxgi_format: DxgiFormat::try_from(u32::from(dx10.format))
                .map_err(Error::InvalidFormat)?,
            resource_dimension: ResourceDimension::Texture2D,
            misc_flag: if is_cubemap {
                MiscFlags::TEXTURE_CUBE
            } else {
                MiscFlags::empty()
            },
            array_size: 1,
            alpha_mode: AlphaMode::Unknown,
        };
        let header = dx10_header
            .to_dx9()
            .map(DdsHeader::Dx9)
            .unwrap_or(DdsHeader::Dx10(dx10_header));
        header.write(&mut stream)?;
        self.write_gnrl(stream, options)
    }

    fn write_gnrl<Out>(&self, stream: &mut Out, options: WriteOptions) -> Result<()>
    where
        Out: ?Sized + Write,
    {
        let mut bytes_buffer = Vec::new();
        let options: ChunkCompressionOptions = options.into();

        for chunk in self {
            let bytes = if chunk.is_compressed() {
                bytes_buffer.clear();
                chunk.decompress_into(&mut bytes_buffer, &options)?;
                &bytes_buffer
            } else {
                chunk.as_bytes()
            };
            stream.write_all(bytes)?;
        }

        Ok(())
    }
}

impl<'bytes> Index<usize> for File<'bytes> {
    type Output = Chunk<'bytes>;

    fn index(&self, index: usize) -> &Self::Output {
        &self.chunks[index]
    }
}

impl IndexMut<usize> for File<'_> {
    fn index_mut(&mut self, index: usize) -> &mut Self::Output {
        &mut self.chunks[index]
    }
}

impl<'bytes> FromIterator<Chunk<'bytes>> for File<'bytes> {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = Chunk<'bytes>>,
    {
        let chunks: Vec<_> = iter.into_iter().collect();
        assert!(chunks.len() <= 4);
        Self {
            chunks,
            header: Header::default(),
        }
    }
}

impl<'bytes> IntoIterator for File<'bytes> {
    type Item = <Container<'bytes> as IntoIterator>::Item;
    type IntoIter = <Container<'bytes> as IntoIterator>::IntoIter;

    fn into_iter(self) -> Self::IntoIter {
        self.chunks.into_iter()
    }
}

impl<'bytes, 'this> IntoIterator for &'this File<'bytes> {
    type Item = <&'this Container<'bytes> as IntoIterator>::Item;
    type IntoIter = <&'this Container<'bytes> as IntoIterator>::IntoIter;

    fn into_iter(self) -> Self::IntoIter {
        self.chunks.iter()
    }
}

impl<'bytes, 'this> IntoIterator for &'this mut File<'bytes> {
    type Item = <&'this mut Container<'bytes> as IntoIterator>::Item;
    type IntoIter = <&'this mut Container<'bytes> as IntoIterator>::IntoIter;

    fn into_iter(self) -> Self::IntoIter {
        self.chunks.iter_mut()
    }
}

#[cfg(test)]
mod tests {
    use super::{AlphaMode, DdsDx10Header, DdsHeader, DxgiFormat, GNMF};
    use crate::fo4::File;
    use core::num::NonZeroU32;

    #[test]
    fn default_state() {
        let f = File::default();
        assert!(f.is_empty());
        assert!(f.as_slice().is_empty());
        assert!(!f.is_full());
    }

    #[test]
    fn gnmf_metadata_roundtrips_through_a_dds_header() {
        let header = DdsHeader::Dx10(
            DdsDx10Header::new_cube_map(256, 256, DxgiFormat::BC1_UNORM)
                .with_mipmap_count(NonZeroU32::new(9).unwrap())
                .with_alpha_mode(AlphaMode::Unknown),
        );
        let gnmf = GNMF::try_from(&header).unwrap();

        assert_eq!(DdsHeader::try_from(&gnmf).unwrap(), header);
    }
}
