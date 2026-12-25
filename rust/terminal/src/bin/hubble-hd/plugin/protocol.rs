//! What Rex and a block plugin say to each other. Rex has not published this
//! protocol. It is written against revision 71, and the tests here hold the
//! shapes that a server of that revision was seen to accept.
use crate::config::Config;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use rustix::termios::Winsize;
use serde_json::{Value, json};
use std::collections::BTreeMap;

const REVISION: u64 = 71;
pub const CREATOR: &str = "dev.swiber.hubble";
pub const FLAVOR: &str = "field";
/// A terminal's input is short. Anything near this is not a frame.
const LONGEST_FRAME: usize = 16 << 20;

pub const INPUT: u8 = 1;
pub const RESIZE: u8 = 2;
pub const WATCHED: u8 = 3;
pub const BOUND: u8 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Pause,
    NewCourse,
}

impl Method {
    pub fn named(name: &str) -> Option<Self> {
        match name {
            "pause" => Some(Self::Pause),
            "new_course" => Some(Self::NewCourse),
            _ => None,
        }
    }
}

/// The server refuses a revision above its own, and accepts any below it.
pub fn welcome(hello: &Value) -> Value {
    let revision = hello["api_revision"].as_u64().unwrap_or(REVISION);
    let nothing = json!({ "type": "object", "additionalProperties": false });
    let flag = |name: &str, about: &str| {
        json!({
            "type": "object",
            "properties": { name: { "type": "boolean", "description": about } },
            "required": [name],
            "additionalProperties": false,
        })
    };
    let pause = "Hold the flight where it is, or let it go on.";
    let course = "Start over with a new seed.";
    json!({
        "type": "welcome",
        "api_revision": revision.min(REVISION),
        "version": env!("CARGO_PKG_VERSION"),
        "creators": [{
            "name": CREATOR,
            "title": "Hubble",
            "description": "An endless flight through a field of galaxies.",
            "data_streams": true,
            "api": {
                "methods": {
                    "pause": {
                        "description": pause,
                        "input_schema": nothing,
                        "output_schema": flag("paused", "Whether someone asked for a hold."),
                        "action": { "title": "Pause Hubble", "description": pause },
                    },
                    "new_course": {
                        "description": course,
                        "input_schema": nothing,
                        "output_schema": flag("started", "False until the block's terminal opens."),
                        "action": { "title": "New Hubble Course", "description": course },
                    },
                },
                "keys": [
                    { "key": "p", "action": "pause", "title": "Pause" },
                    { "key": "n", "action": "new_course", "title": "New course" },
                ],
            },
            "flavors": [{
                "name": FLAVOR,
                "title": "Hubble field",
                "description": "The endless field. Any key without an action ends it.",
                "ui": ["terminal"],
                "bound_actions": true,
                "options_schema": {
                    "type": "object",
                    "description": "Hubble settings by name, such as seed, fps, scale or gpu.",
                    "additionalProperties": { "type": ["string", "number"] },
                },
            }],
        }],
    })
}

/// Turn a block's options into Hubble's arguments, or give Hubble's own
/// message for the setting it refuses.
pub fn arguments(options: &Value) -> Result<Vec<String>, String> {
    let mut args = vec![format!("scene={FLAVOR}")];
    match options {
        Value::Null => {}
        // Lua has one empty table for both, so Rex can send a list here.
        Value::Array(list) if list.is_empty() => {}
        Value::Object(settings) => {
            // Another crate can turn on insertion order for the whole build.
            for (key, value) in settings.iter().collect::<BTreeMap<_, _>>() {
                if key == "scene" {
                    return Err("the block type sets the scene, so leave out scene".into());
                }
                let value = setting(value)
                    .ok_or_else(|| format!("the value of {key} must be a string or a number"))?;
                args.push(format!("{key}={value}"));
            }
        }
        _ => return Err("options must be an object of Hubble settings".into()),
    }
    Config::parse(args.iter().map(String::as_str))?;
    Ok(args)
}

/// Lua and JavaScript have one number type, so a seed can arrive as 101.0.
/// Hubble reads whole settings without a decimal point.
fn setting(value: &Value) -> Option<String> {
    const EXACT: f64 = (1_u64 << 53) as f64;
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(n) => Some(match n.as_f64() {
            Some(f) if n.is_f64() && f.fract() == 0. && f.abs() <= EXACT => (f as i64).to_string(),
            _ => n.to_string(),
        }),
        _ => None,
    }
}

pub fn token(text: &str) -> Option<[u8; 16]> {
    let bytes = URL_SAFE_NO_PAD.decode(text.trim_end_matches('=')).ok()?;
    bytes.try_into().ok()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Size {
    pub columns: u32,
    pub rows: u32,
    pub cell: [u32; 2],
}

impl Size {
    pub fn from_json(size: &Value) -> Self {
        let field = |name: &str, usual| {
            size[name]
                .as_u64()
                .and_then(|n| n.try_into().ok())
                .unwrap_or(usual)
        };
        Self {
            columns: field("columns", 80),
            rows: field("rows", 24),
            cell: [field("cell_width", 8), field("cell_height", 16)],
        }
    }

    pub fn from_frame(payload: &[u8]) -> Option<Self> {
        let (words, _) = payload.as_chunks::<4>();
        let &[columns, rows, width, height] = words.first_chunk()?;
        let [columns, rows, width, height] = [columns, rows, width, height].map(u32::from_be_bytes);
        Some(Self {
            columns,
            rows,
            cell: [width, height],
        })
    }

    /// Hubble reads the pixel size here to choose what it paints.
    pub fn window(self) -> Winsize {
        let fit = |n: u32| u16::try_from(n).unwrap_or(u16::MAX);
        Winsize {
            ws_col: fit(self.columns),
            ws_row: fit(self.rows),
            ws_xpixel: fit(self.columns.saturating_mul(self.cell[0])),
            ws_ypixel: fit(self.rows.saturating_mul(self.cell[1])),
        }
    }
}

/// The server's side of a terminal stream: a type byte, a big-endian length
/// and a payload. A read can end anywhere in them.
#[derive(Default)]
pub struct Frames(Vec<u8>);

impl Frames {
    pub fn push(&mut self, bytes: &[u8]) {
        self.0.extend_from_slice(bytes);
    }

    /// The next whole frame, or None until more arrives. An error means that
    /// the two ends no longer agree on where a frame starts.
    pub fn next(&mut self) -> Result<Option<(u8, Vec<u8>)>, ()> {
        let Some((&[kind, a, b, c, d], rest)) = self.0.split_first_chunk() else {
            return Ok(None);
        };
        let length = u32::from_be_bytes([a, b, c, d]) as usize;
        if length > LONGEST_FRAME {
            return Err(());
        }
        let Some(payload) = rest.get(..length).map(<[u8]>::to_vec) else {
            return Ok(None);
        };
        self.0.drain(..5 + length);
        Ok(Some((kind, payload)))
    }
}

/// The block's own action that the next input's key is bound to.
pub fn bound(payload: &[u8]) -> Option<Method> {
    let frame: Value = serde_json::from_slice(payload).ok()?;
    frame["actions"]
        .as_array()?
        .iter()
        .find_map(|action| Method::named(action["method"].as_str()?))
}

/// A terminal answers questions and reports its colors on the same path as
/// the keyboard. No key sends more than an Escape and one of these bytes.
pub fn is_report(input: &[u8]) -> bool {
    matches!(
        input,
        [0x1b, b'[', b'?', ..] | [0x1b, b'_' | b'P' | b']', _, ..]
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(kind: u8, payload: &[u8]) -> Vec<u8> {
        let mut bytes = vec![kind];
        bytes.extend((payload.len() as u32).to_be_bytes());
        bytes.extend(payload);
        bytes
    }

    #[test]
    fn frames_survive_a_split_at_any_byte() {
        let wire = [
            frame(WATCHED, &[0]),
            frame(4, b"\x01{}"),
            frame(INPUT, b""),
            frame(INPUT, b"p"),
        ]
        .concat();
        let whole = [
            (WATCHED, vec![0]),
            (4, b"\x01{}".to_vec()),
            (INPUT, vec![]),
            (INPUT, b"p".to_vec()),
        ];
        for size in 1..=wire.len() {
            let mut frames = Frames::default();
            let mut seen = Vec::new();
            for part in wire.chunks(size) {
                frames.push(part);
                while let Some(frame) = frames.next().unwrap() {
                    seen.push(frame);
                }
            }
            assert_eq!(seen, whole, "{size} bytes at a time");
            assert!(frames.0.is_empty());
        }
    }

    #[test]
    fn an_absurd_frame_length_ends_the_stream() {
        let mut frames = Frames::default();
        frames.push(&[INPUT, 0xff, 0xff, 0xff, 0xff]);
        assert!(frames.next().is_err());
    }

    #[test]
    fn a_resize_carries_cells_and_their_pixels() {
        let payload = [100_u32, 30, 9, 18].map(u32::to_be_bytes).concat();
        let size = Size::from_frame(&payload).unwrap();
        let sent = json!({ "columns": 100, "rows": 30, "cell_width": 9, "cell_height": 18 });
        assert_eq!(size, Size::from_json(&sent));
        let window = size.window();
        assert_eq!((window.ws_col, window.ws_row), (100, 30));
        assert_eq!((window.ws_xpixel, window.ws_ypixel), (900, 540));
        assert_eq!(Size::from_frame(&payload[..15]), None);
        let huge = Size::from_frame(&[0xff; 16]).unwrap().window();
        assert_eq!((huge.ws_col, huge.ws_xpixel), (u16::MAX, u16::MAX));
    }

    #[test]
    fn tokens_are_sixteen_bytes_of_unpadded_base64url() {
        let bytes = token("Y9qYSYUcki1hi98OugML9g").unwrap();
        assert_eq!(bytes[..4], [0x63, 0xda, 0x98, 0x49]);
        assert_eq!(token("Y9qYSYUcki1hi98OugML9g=="), Some(bytes));
        assert_eq!(token("-_-_-_-_-_-_-_-_-_-_-w").unwrap()[0], 0xfb);
        for bad in [
            "",
            "Y9qY",
            "Y9qYSYUcki1hi98OugML9gAA",
            "not a token at all !!",
        ] {
            assert_eq!(token(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_welcome_offers_one_terminal_block_with_two_bound_actions() {
        let revision = |hello| welcome(&hello)["api_revision"].clone();
        assert_eq!(revision(json!({ "api_revision": 71 })), 71);
        assert_eq!(revision(json!({ "api_revision": 80 })), 71);
        assert_eq!(revision(json!({ "api_revision": 70 })), 70);
        let hello = welcome(&json!({}));
        assert_eq!(hello["type"], "welcome");
        assert_eq!(hello["creators"].as_array().unwrap().len(), 1);
        let creator = &hello["creators"][0];
        assert_eq!(creator["name"], "dev.swiber.hubble");
        // Without this on the creator the server finds no provider for streams.
        assert_eq!(creator["data_streams"], true);
        let flavor = &creator["flavors"][0];
        assert_eq!(flavor["name"], "field");
        assert_eq!(flavor["ui"], json!(["terminal"]));
        assert_eq!(flavor["bound_actions"], true);
        assert_eq!(flavor["options_schema"]["type"], "object");
        let keys = creator["api"]["keys"].as_array().unwrap();
        let bound: Vec<_> = keys
            .iter()
            .map(|k| (k["key"].as_str().unwrap(), k["action"].as_str().unwrap()))
            .collect();
        assert_eq!(bound, [("p", "pause"), ("n", "new_course")]);
        for (_, action) in bound {
            assert!(Method::named(action).is_some());
            let method = &creator["api"]["methods"][action];
            assert!(method["action"]["title"].is_string(), "{action}");
        }
    }

    #[test]
    fn options_become_sorted_arguments_with_whole_numbers() {
        let args = |options| arguments(&options).unwrap();
        // Lua cannot say whether an empty table is a list.
        for none in [Value::Null, json!({}), json!([])] {
            assert_eq!(args(none), ["scene=field"]);
        }
        assert_eq!(
            args(json!({ "seed": 101.0, "fps": 60, "scale": 0.5, "only": "pair,ring" })),
            [
                "scene=field",
                "fps=60",
                "only=pair,ring",
                "scale=0.5",
                "seed=101"
            ]
        );
        let seed = u64::MAX;
        assert_eq!(args(json!({ "seed": seed }))[1], format!("seed={seed}"));
    }

    #[test]
    fn options_are_refused_with_hubbles_own_message() {
        let refusal = |options| arguments(&options).unwrap_err();
        assert_eq!(
            refusal(json!({ "fps": 61 })),
            "invalid option \"fps=61\" (see --help)"
        );
        assert!(refusal(json!({ "seed": 1.5 })).contains("seed=1.5"));
        assert!(refusal(json!({ "warp": 9 })).contains("warp=9"));
        assert!(refusal(json!({ "mode": "dense" })).contains("mode=filtered"));
        assert!(refusal(json!({ "scene": "field" })).contains("scene"));
        // A key cannot smuggle in another setting or a flag.
        for key in ["scene=pass", "--stats", "seed=1 fps"] {
            assert!(arguments(&json!({ key: 1 })).is_err(), "{key}");
        }
        for value in [json!(true), json!(null), json!([1]), json!({})] {
            assert!(refusal(json!({ "seed": value })).contains("seed"));
        }
        for whole in [json!([1]), json!("seed=1"), json!(3), json!(false)] {
            assert!(refusal(whole).contains("object"));
        }
        if !cfg!(feature = "gpu") {
            assert!(refusal(json!({ "gpu": 1 })).contains("--features gpu"));
        }
    }

    #[test]
    fn a_bound_key_names_one_of_the_blocks_actions() {
        let one = br#"{"actions":[{"method":"pause","default":true}]}"#;
        assert_eq!(bound(one), Some(Method::Pause));
        let later = br#"{"actions":[{"method":"other"},{"method":"new_course"}]}"#;
        assert_eq!(bound(later), Some(Method::NewCourse));
        for none in [&b"{}"[..], b"", br#"{"actions":[{"method":"copy"}]}"#] {
            assert_eq!(bound(none), None);
        }
    }

    #[test]
    fn terminal_reports_are_not_keys() {
        for report in [&b"\x1b[?997;1n"[..], b"\x1b[?62;4c", b"\x1b_Gi=31;OK\x1b\\"] {
            assert!(is_report(report));
        }
        // Escape, arrows, a click and Alt with punctuation.
        for key in [
            &b"x"[..],
            b"\x1b",
            b"\x1b[A",
            b"\x1b[<0;3;4M",
            b"\x1b_",
            b"\x1b]",
        ] {
            assert!(!is_report(key));
        }
    }
}
