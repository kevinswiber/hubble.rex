//! Non-interlaced truecolor and indexed PNGs for Kitty transfers.
use super::{Encoder, Image, channels, chunks, compress, invalid};
use std::io::{self, Write};

fn chunk(out: &mut Vec<u8>, name: &[u8; 4], data: &[u8]) -> io::Result<()> {
    let len = i32::try_from(data.len()).map_err(|_| invalid())?;
    out.extend(len.to_be_bytes());
    let start = out.len();
    out.extend(name);
    out.extend(data);
    out.extend(libdeflater::crc32(&out[start..]).to_be_bytes());
    Ok(())
}

impl Encoder {
    /// Upload packed RGB or RGBA as PNG. Subtracting the previous pixel
    /// makes smooth gradients more compressible without reducing precision.
    pub fn upload_png(
        &mut self,
        out: &mut impl Write,
        id: u32,
        width: u32,
        height: u32,
        pixels: &[u8],
    ) -> io::Result<Image> {
        let n = channels(id, width, height, pixels.len())?;
        if width > i32::MAX as u32 || height > i32::MAX as u32 {
            return Err(invalid());
        }
        let stride = width as usize * n;
        let bytes = pixels
            .len()
            .checked_add(height as usize)
            .ok_or_else(invalid)?;
        self.png.resize(bytes, 0);
        let rows = self.png.chunks_exact_mut(stride + 1);
        for (dst, src) in rows.zip(pixels.chunks_exact(stride)) {
            dst[0] = 1; // PNG Sub. The first pixel on each row has no left neighbor.
            dst[1..=n].copy_from_slice(&src[..n]);
            for ((d, &value), &left) in dst[n + 1..].iter_mut().zip(&src[n..]).zip(src) {
                *d = value.wrapping_sub(left);
            }
        }
        let image = Image { id, width, height };
        self.finish_png(&image, if n == 3 { 2 } else { 6 }, &[])?;
        self.send_png(out, image)
    }

    /// Upload one byte per pixel and a palette of 1 to 256 opaque RGB colors.
    /// Every index must refer to a supplied color. The caller chooses the
    /// colors and how to map the source image to them.
    pub fn upload_indexed_png(
        &mut self,
        out: &mut impl Write,
        id: u32,
        width: u32,
        height: u32,
        indices: &[u8],
        palette: &[[u8; 3]],
    ) -> io::Result<Image> {
        let image = self.indexed_png(id, width, height, indices, palette)?;
        self.send_png(out, image)
    }

    /// Finish the PNG in the encoder's buffer before choosing a transport.
    pub(super) fn indexed_png(
        &mut self,
        id: u32,
        width: u32,
        height: u32,
        indices: &[u8],
        palette: &[[u8; 3]],
    ) -> io::Result<Image> {
        if id == 0
            || width == 0
            || height == 0
            || width > i32::MAX as u32
            || height > i32::MAX as u32
            || (width as usize).checked_mul(height as usize) != Some(indices.len())
            || !(1..=256).contains(&palette.len())
            || (palette.len() < 256 && indices.iter().any(|&i| usize::from(i) >= palette.len()))
        {
            return Err(invalid());
        }
        let stride = width as usize;
        let len = indices
            .len()
            .checked_add(height as usize)
            .ok_or_else(invalid)?;
        self.png.resize(len, 0);
        let rows = self.png.chunks_exact_mut(stride + 1);
        for (dst, src) in rows.zip(indices.chunks_exact(stride)) {
            dst[0] = 0; // Adjacent palette indices need not be similar.
            dst[1..].copy_from_slice(src);
        }
        let image = Image { id, width, height };
        self.finish_png(&image, 3, palette)?;
        Ok(image)
    }

    fn finish_png(&mut self, image: &Image, color: u8, palette: &[[u8; 3]]) -> io::Result<()> {
        let zlib = compress(&mut self.compressor, &mut self.scratch, &self.png)?;
        // Reuse the scanline buffer. PNG already wraps zlib, so omit o=z.
        self.png.clear();
        self.png.extend(b"\x89PNG\r\n\x1a\n");
        let mut header = [0; 13];
        header[..4].copy_from_slice(&image.width.to_be_bytes());
        header[4..8].copy_from_slice(&image.height.to_be_bytes());
        header[8] = 8;
        header[9] = color;
        chunk(&mut self.png, b"IHDR", &header)?;
        if !palette.is_empty() {
            chunk(&mut self.png, b"PLTE", palette.as_flattened())?;
        }
        chunk(&mut self.png, b"IDAT", zlib)?;
        chunk(&mut self.png, b"IEND", &[])
    }

    fn send_png(&self, out: &mut impl Write, image: Image) -> io::Result<Image> {
        write!(out, "\x1b_Ga=t,t=d,f=100,i={},", image.id)?;
        chunks(out, &self.png, false)?;
        Ok(image)
    }
}
