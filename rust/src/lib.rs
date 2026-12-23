//! Upload a raster once, then animate by moving a crop over it. The caller owns
//! the terminal, chooses nonzero image IDs and serializes access to its writer.
//! Direct transfers work without a shared filesystem or a Rex-specific API.

use base64::{Engine, engine::general_purpose::STANDARD};
use libdeflater::{CompressionLvl, Compressor};
use std::io::{self, Write};

#[cfg(feature = "luajit")]
mod luajit;
mod png;
#[cfg(feature = "shared")]
pub mod shared;

/// Reuse across images to keep the compression workspace warm.
pub struct Encoder {
    compressor: Compressor,
    scratch: Vec<u8>,
    png: Vec<u8>,
}

/// A transmitted image. Drop does no I/O. Call [Image::delete] when done.
#[derive(Debug)]
pub struct Image {
    id: u32,
    width: u32,
    height: u32,
}

fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        "invalid Kitty image or placement",
    )
}

fn channels(id: u32, width: u32, height: u32, len: usize) -> io::Result<usize> {
    let area = (width as usize)
        .checked_mul(height as usize)
        .ok_or_else(invalid)?;
    if id == 0 || area == 0 || !len.is_multiple_of(area) {
        return Err(invalid());
    }
    match len / area {
        n @ (3 | 4) => Ok(n),
        _ => Err(invalid()),
    }
}

impl Default for Encoder {
    fn default() -> Self {
        Self::with_level(CompressionLvl::new(1).unwrap())
    }
}

impl Encoder {
    /// Keep the zlib framing and checksum, but store the payload verbatim.
    /// This trades larger transfers for less work in the codec.
    pub fn with_stored_blocks() -> Self {
        Self::with_level(CompressionLvl::new(0).unwrap())
    }

    fn with_level(level: CompressionLvl) -> Self {
        Self {
            compressor: Compressor::new(level),
            scratch: Vec::new(),
            png: Vec::new(),
        }
    }

    /// Send tightly packed, row-major RGB or RGBA. The byte count determines
    /// the format. Use a buffered writer or a Vec and flush before displaying.
    pub fn upload(
        &mut self,
        out: &mut impl Write,
        id: u32,
        width: u32,
        height: u32,
        pixels: &[u8],
    ) -> io::Result<Image> {
        self.encode(out, id, width, height, pixels, None)?;
        Ok(Image { id, width, height })
    }

    /// Overwrite a rectangle in the first frame of an existing image. Probe
    /// for Kitty frame edits first. Finish each edit before the next command.
    pub fn edit(
        &mut self,
        out: &mut impl Write,
        image: &Image,
        [x, y, w, h]: [u32; 4],
        pixels: &[u8],
    ) -> io::Result<()> {
        if !image.contains(x, y, w, h) {
            return Err(invalid());
        }
        self.encode(out, image.id, w, h, pixels, Some([x, y]))
    }

    fn encode(
        &mut self,
        out: &mut impl Write,
        id: u32,
        width: u32,
        height: u32,
        pixels: &[u8],
        edit: Option<[u32; 2]>,
    ) -> io::Result<()> {
        let bits = 8 * channels(id, width, height, pixels.len())?;
        let compressed = compress(&mut self.compressor, &mut self.scratch, pixels)?;
        if let Some([x, y]) = edit {
            write!(out, "\x1b_Ga=f,r=1,X=1,x={x},y={y},")?;
        } else {
            out.write_all(b"\x1b_Ga=t,")?;
        }
        write!(out, "t=d,f={bits},o=z,s={width},v={height},i={id},")?;
        chunks(out, compressed, edit.is_some())
    }
}

fn compress<'a>(
    compressor: &mut Compressor,
    scratch: &'a mut Vec<u8>,
    pixels: &[u8],
) -> io::Result<&'a [u8]> {
    let bound = compressor.zlib_compress_bound(pixels.len());
    if scratch.len() < bound {
        scratch.resize(bound, 0);
    }
    let size = compressor
        .zlib_compress(pixels, scratch)
        .map_err(|_| io::Error::other("zlib compression failed"))?;
    Ok(&scratch[..size])
}

fn chunks(out: &mut impl Write, data: &[u8], edit: bool) -> io::Result<()> {
    // 3072 raw bytes give 4096 base64 characters, the limit per command.
    let mut chunk = [0; 4096];
    let mut pieces = data.chunks(3072).peekable();
    while let Some(piece) = pieces.next() {
        let more = pieces.peek().is_some();
        let n = STANDARD.encode_slice(piece, &mut chunk).unwrap();
        write!(out, "q=2,m={};", u8::from(more))?;
        out.write_all(&chunk[..n])?;
        out.write_all(b"\x1b\\")?;
        if more {
            out.write_all(b"\x1b_G")?;
            if edit {
                out.write_all(b"a=f,")?;
            }
        }
    }
    Ok(())
}

impl Image {
    fn contains(&self, x: u32, y: u32, w: u32, h: u32) -> bool {
        w > 0 && h > 0 && w <= self.width.saturating_sub(x) && h <= self.height.saturating_sub(y)
    }

    /// Put a pixel crop at the cursor, stretched to a rectangle of cells.
    /// Reuse a placement ID to replace it in place without moving the cursor.
    pub fn place(
        &self,
        out: &mut impl Write,
        placement: u32,
        [x, y, w, h]: [u32; 4],
        [cols, rows]: [u16; 2],
        z: i32,
    ) -> io::Result<()> {
        if placement == 0 || cols == 0 || rows == 0 || !self.contains(x, y, w, h) {
            return Err(invalid());
        }
        write!(
            out,
            "\x1b_Ga=p,i={},p={placement},x={x},y={y},w={w},h={h},c={cols},r={rows},C=1,z={z},q=2\x1b\\",
            self.id
        )
    }

    /// Release this image and its placements, leaving unrelated images alone.
    pub fn delete(self, out: &mut impl Write) -> io::Result<()> {
        write!(out, "\x1b_Ga=d,d=I,i={},q=2\x1b\\", self.id)
    }
}
