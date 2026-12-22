use base64::{Engine, engine::general_purpose::STANDARD};
use libdeflater::Decompressor;
use rex_saver::Encoder;
use std::io::{Cursor, ErrorKind};

#[test]
fn round_trips_single_and_multi_chunk_images() {
    let mut encoder = Encoder::default();
    for (side, depth, edit) in [
        (1, 3, false),
        (99, 4, false),
        (97, 3, false),
        (1, 4, false),
        (97, 3, true),
        (99, 4, true),
    ] {
        let mut state = 42u32;
        let pixels: Vec<_> = (0..side * side * depth)
            .map(|_| {
                state = state.wrapping_mul(1664525).wrapping_add(1013904223);
                (state >> 24) as u8
            })
            .collect();
        let mut data = Vec::new();
        if edit {
            let base = vec![0; ((side + 2) * (side + 3) * depth) as usize];
            let image = encoder
                .upload(&mut data, 23, side + 2, side + 3, &base)
                .unwrap();
            data.clear();
            assert!(
                encoder
                    .edit(&mut data, &image, [3, 3, side, side], &pixels)
                    .is_err()
            );
            assert!(data.is_empty());
            encoder
                .edit(&mut data, &image, [2, 3, side, side], &pixels)
                .unwrap();
        } else {
            encoder.upload(&mut data, 23, side, side, &pixels).unwrap();
        }
        let data = std::str::from_utf8(&data).unwrap();
        let chunks: Vec<_> = data
            .strip_suffix("\x1b\\")
            .unwrap()
            .split("\x1b\\")
            .collect();
        assert_eq!(chunks.len() > 1, side > 1);
        let mut compressed = Vec::new();
        for (index, chunk) in chunks.iter().enumerate() {
            let (command, payload) = chunk.split_once(';').unwrap();
            let more = index + 1 < chunks.len();
            let header = if index == 0 {
                let action = if edit { "a=f,r=1,X=1,x=2,y=3," } else { "a=t," };
                format!("{action}t=d,f={},o=z,s={side},v={side},i=23,", depth * 8)
            } else if edit {
                "a=f,".to_owned()
            } else {
                String::new()
            };
            assert_eq!(command, format!("\x1b_G{header}q=2,m={}", u8::from(more)));
            assert!(payload.len() <= 4096 && (!more || payload.len() == 4096));
            compressed.extend(STANDARD.decode(payload).unwrap());
        }
        let mut decoded = vec![0; pixels.len()];
        let n = Decompressor::new()
            .zlib_decompress(&compressed, &mut decoded)
            .unwrap();
        assert_eq!(n, pixels.len());
        assert_eq!(decoded, pixels);
    }
}

#[test]
fn png_round_trip_preserves_color_alpha_and_palette_indices() {
    let mut encoder = Encoder::default();
    let mut state = 3u32;
    let palette: Vec<_> = (0..=255).map(|k| [k, 255 - k, k / 2]).collect();
    for (width, height, channels) in [
        (1, 2, 3),
        (1, 1, 4),
        (1, 3, 1),
        (106, 97, 3),
        (95, 95, 1),
        (97, 89, 4),
    ] {
        let stride = width * channels;
        let pixels: Vec<u8> = (0..stride * height)
            .map(|_| {
                state = state.wrapping_mul(1664525).wrapping_add(1013904223);
                (state >> 24) as u8
            })
            .collect();
        let mut out = Vec::new();
        let color = match channels {
            1 => {
                encoder
                    .upload_indexed_png(&mut out, 7, width as u32, height as u32, &pixels, &palette)
                    .unwrap();
                3
            }
            _ => {
                encoder
                    .upload_png(&mut out, 7, width as u32, height as u32, &pixels)
                    .unwrap();
                if channels == 3 { 2 } else { 6 }
            }
        };
        let data = std::str::from_utf8(&out).unwrap();
        let mut png = Vec::new();
        let mut parts = data.split_terminator("\x1b\\").peekable();
        while let Some(chunk) = parts.next() {
            let (head, payload) = chunk.split_once(';').unwrap();
            let header = if png.is_empty() {
                "a=t,t=d,f=100,i=7,"
            } else {
                ""
            };
            let more = parts.peek().is_some();
            assert_eq!(head, format!("\x1b_G{header}q=2,m={}", u8::from(more)));
            assert!(payload.len() <= 4096 && (!more || payload.len() == 4096));
            png.extend(STANDARD.decode(payload).unwrap());
        }
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        let mut cursor = 8;
        let mut read = |kind: &[u8; 4]| {
            let len = u32::from_be_bytes(png[cursor..cursor + 4].try_into().unwrap()) as usize;
            cursor += 4;
            assert_eq!(&png[cursor..cursor + 4], kind);
            let end = cursor + 4 + len;
            let body = &png[cursor + 4..end];
            assert_eq!(
                libdeflater::crc32(&png[cursor..end]).to_be_bytes(),
                png[end..end + 4]
            );
            cursor = end + 4;
            body
        };
        let header = read(b"IHDR");
        assert_eq!(&header[..4], &(width as u32).to_be_bytes());
        assert_eq!(&header[4..8], &(height as u32).to_be_bytes());
        assert_eq!(&header[8..], &[8, color, 0, 0, 0]);
        if color == 3 {
            assert_eq!(read(b"PLTE"), palette.as_flattened());
        }
        let mut rows = vec![0; (stride + 1) * height];
        assert_eq!(
            Decompressor::new()
                .zlib_decompress(read(b"IDAT"), &mut rows)
                .unwrap(),
            rows.len()
        );
        for (row, original) in rows
            .chunks_exact_mut(stride + 1)
            .zip(pixels.chunks_exact(stride))
        {
            if color == 3 {
                assert_eq!(row[0], 0);
            } else {
                assert_eq!(row[0], 1);
                for i in channels + 1..row.len() {
                    row[i] = row[i].wrapping_add(row[i - channels]);
                }
            }
            assert_eq!(&row[1..], original);
        }
        assert!(read(b"IEND").is_empty());
        assert_eq!(cursor, png.len());
    }
    let mut out = Vec::new();
    assert!(encoder.upload_png(&mut out, 0, 1, 1, &[0; 3]).is_err());
    assert!(encoder.upload_png(&mut out, 1, 1, 1, &[0; 5]).is_err());
    assert!(out.is_empty());
}

#[test]
fn indexed_png_checks_dimensions_and_palette_before_writing() {
    let mut encoder = Encoder::default();
    let mut out = Vec::new();
    for (id, w, h, index, colors) in [
        (0, 1, 1, 0, 1),
        (1, 0, 1, 0, 1),
        (1, 1, 2, 0, 1),
        (1, 1, 1, 0, 0),
        (1, 1, 1, 1, 1),
        (1, 1, 1, 255, 255),
        (1, 1, 1, 0, 257),
    ] {
        assert!(
            encoder
                .upload_indexed_png(&mut out, id, w, h, &[index], &vec![[0; 3]; colors])
                .is_err()
        );
        #[cfg(feature = "shared")]
        assert!(
            rex_saver::shared::Prepared::upload_indexed_png(
                &mut encoder,
                &mut out,
                id,
                w,
                h,
                vec![index],
                &vec![[0; 3]; colors],
            )
            .is_err()
        );
        assert!(out.is_empty());
    }
    encoder
        .upload_indexed_png(&mut out, 1, 1, 1, &[0], &[[1, 2, 3]])
        .unwrap();
}

#[test]
fn reject_bad_dimensions_and_report_writer_failure() {
    let mut encoder = Encoder::default();
    let mut out = Vec::new();
    for (id, w, h) in [(0, 2, 1), (9, 1, 0), (9, u32::MAX, u32::MAX), (9, 1, 1)] {
        assert_eq!(
            encoder
                .upload(&mut out, id, w, h, &[0; 6])
                .unwrap_err()
                .kind(),
            ErrorKind::InvalidInput
        );
    }
    assert!(out.is_empty());
    let mut short = Cursor::new([0; 6]);
    assert_eq!(
        encoder
            .upload(&mut short, 1, 2, 1, &[0; 6])
            .unwrap_err()
            .kind(),
        ErrorKind::WriteZero
    );
}

#[test]
fn crops_and_deletes_only_the_uploaded_image() {
    let mut out = Vec::new();
    let image = Encoder::default()
        .upload(&mut out, 23, 4, 3, &[20; 36])
        .unwrap();
    out.clear();
    for crop in [
        [0, 0, 0, 2],
        [3, 1, 2, 1],
        [1, 2, 1, 2],
        [u32::MAX, 0, 2, 1],
    ] {
        assert!(image.place(&mut out, 1, crop, [80, 24], 1).is_err());
    }
    image.place(&mut out, 7, [1, 1, 3, 2], [80, 24], 2).unwrap();
    image.delete(&mut out).unwrap();
    assert_eq!(out, b"\x1b_Ga=p,i=23,p=7,x=1,y=1,w=3,h=2,c=80,r=24,C=1,z=2,q=2\x1b\\\x1b_Ga=d,d=I,i=23,q=2\x1b\\");
}
