//! Dev tool: drive a Poko running on a *private* X display with synthetic input
//! (XTEST) and take screenshots. Never point it at your real desktop.
//!
//!   DISPLAY=:99 cargo run --release --example xprobe -- find hover 0 -20 sleep 400 click 3 sleep 200 shot /tmp/a.png
//!
//! Commands: `find` (locate Poko's window), `hover DX DY` (move relative to her
//! feet, in her pixels), `move X Y` (absolute), `click B`, `down B`, `up B`,
//! `key NAME` (Down, Up, Left, Right, Return, Escape), `sleep MS`, `shot FILE`.
use x11rb::connection::Connection;
use x11rb::protocol::xproto::*;
use x11rb::protocol::xtest::ConnectionExt as _;

fn find(conn: &impl Connection, root: Window, name: &[u8]) -> Option<(i32, i32, u32, u32)> {
    for w in conn.query_tree(root).ok()?.reply().ok()?.children {
        let n = conn.get_property(false, w, AtomEnum::WM_NAME, AtomEnum::STRING, 0, 64).ok()?.reply().ok()?;
        let attrs = conn.get_window_attributes(w).ok()?.reply().ok()?;
        if n.value == name && attrs.map_state == MapState::VIEWABLE {
            let g = conn.get_geometry(w).ok()?.reply().ok()?;
            return Some((g.x as i32, g.y as i32, g.width as u32, g.height as u32));
        }
    }
    None
}

fn png(w: usize, h: usize, rgba: &[u8]) -> Vec<u8> {
    fn crc32(d: &[u8]) -> u32 {
        let mut c = 0xffff_ffffu32;
        for &b in d {
            c ^= b as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 };
            }
        }
        !c
    }
    fn adler(d: &[u8]) -> u32 {
        let (mut a, mut b) = (1u32, 0u32);
        for &x in d {
            a = (a + x as u32) % 65521;
            b = (b + a) % 65521;
        }
        b << 16 | a
    }
    let mut raw = Vec::new();
    for y in 0..h {
        raw.push(0);
        raw.extend_from_slice(&rgba[y * w * 4..(y + 1) * w * 4]);
    }
    let mut z = vec![0x78, 0x01];
    for (i, ch) in raw.chunks(65535).enumerate() {
        let last = (i + 1) * 65535 >= raw.len();
        z.push(last as u8);
        z.extend_from_slice(&(ch.len() as u16).to_le_bytes());
        z.extend_from_slice(&(!(ch.len() as u16)).to_le_bytes());
        z.extend_from_slice(ch);
    }
    z.extend_from_slice(&adler(&raw).to_be_bytes());
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |t: &[u8], d: &[u8]| {
        out.extend_from_slice(&(d.len() as u32).to_be_bytes());
        let mut c = t.to_vec();
        c.extend_from_slice(d);
        out.extend_from_slice(&c);
        out.extend_from_slice(&crc32(&c).to_be_bytes());
    };
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&(w as u32).to_be_bytes());
    ihdr.extend_from_slice(&(h as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    chunk(b"IHDR", &ihdr);
    chunk(b"IDAT", &z);
    chunk(b"IEND", &[]);
    out
}

fn main() {
    let (conn, n) = x11rb::connect(None).expect("connect to $DISPLAY");
    let screen = conn.setup().roots[n].clone();
    let root = screen.root;
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut it = args.iter();
    let mut pet = (0, 0, 0u32, 0u32);
    let num = |s: Option<&String>| -> i32 { s.and_then(|v| v.parse().ok()).unwrap_or(0) };
    let mut ptr = (0i32, 0i32);
    while let Some(cmd) = it.next() {
        match cmd.as_str() {
            "find" => {
                pet = find(&conn, root, b"Poko").expect("no Poko window on this display");
                println!("poko window at {},{} {}x{}", pet.0, pet.1, pet.2, pet.3);
            }
            "hover" | "move" => {
                let (a, b) = (num(it.next()), num(it.next()));
                ptr = if cmd == "hover" {
                    // her window is 176x104 logical px; feet at (142, 103)
                    let s = pet.2 as i32 / 176;
                    (pet.0 + (142 + a) * s, pet.1 + (103 + b) * s)
                } else {
                    (a, b)
                };
                conn.xtest_fake_input(MOTION_NOTIFY_EVENT, 0, 0, root, ptr.0 as i16, ptr.1 as i16, 0).unwrap();
                println!("pointer {},{}", ptr.0, ptr.1);
            }
            "click" | "down" | "up" => {
                let b = num(it.next()) as u8;
                if cmd != "up" {
                    conn.xtest_fake_input(BUTTON_PRESS_EVENT, b, 0, root, 0, 0, 0).unwrap();
                }
                if cmd != "down" {
                    conn.flush().unwrap();
                    std::thread::sleep(std::time::Duration::from_millis(40));
                    conn.xtest_fake_input(BUTTON_RELEASE_EVENT, b, 0, root, 0, 0, 0).unwrap();
                }
            }
            "key" => {
                let sym: u32 = match it.next().map(|s| s.as_str()) {
                    Some("Down") => 0xff54,
                    Some("Up") => 0xff52,
                    Some("Left") => 0xff51,
                    Some("Right") => 0xff53,
                    Some("Return") => 0xff0d,
                    _ => 0xff1b,
                };
                let setup = conn.setup();
                let (lo, hi) = (setup.min_keycode, setup.max_keycode);
                let map = conn.get_keyboard_mapping(lo, hi - lo + 1).unwrap().reply().unwrap();
                let per = map.keysyms_per_keycode as usize;
                let kc = map.keysyms.chunks(per).position(|c| c.contains(&sym)).map(|i| i as u8 + lo).expect("keycode");
                conn.xtest_fake_input(KEY_PRESS_EVENT, kc, 0, root, 0, 0, 0).unwrap();
                conn.xtest_fake_input(KEY_RELEASE_EVENT, kc, 0, root, 0, 0, 0).unwrap();
            }
            "type" => {
                // lowercase ASCII text via XTEST (keysym = the character)
                let text = it.next().expect("type TEXT").clone();
                let setup = conn.setup();
                let (lo, hi) = (setup.min_keycode, setup.max_keycode);
                let map = conn.get_keyboard_mapping(lo, hi - lo + 1).unwrap().reply().unwrap();
                let per = map.keysyms_per_keycode as usize;
                for ch in text.chars() {
                    let sym = ch as u32;
                    if let Some(kc) = map.keysyms.chunks(per).position(|c| c.first() == Some(&sym)).map(|i| i as u8 + lo) {
                        conn.xtest_fake_input(KEY_PRESS_EVENT, kc, 0, root, 0, 0, 0).unwrap();
                        conn.xtest_fake_input(KEY_RELEASE_EVENT, kc, 0, root, 0, 0, 0).unwrap();
                    }
                }
            }
            "chord" => {
                // chord MOD KEY  (mods: ctrl, alt, shift, super; key: space or a letter)
                let m = it.next().expect("chord MOD KEY").clone();
                let k = it.next().expect("chord MOD KEY").clone();
                let msym: u32 = match m.as_str() { "ctrl" => 0xffe3, "alt" => 0xffe9, "shift" => 0xffe1, _ => 0xffeb };
                let ksym: u32 = if k == "space" { 0x20 } else { k.chars().next().unwrap() as u32 };
                let setup = conn.setup();
                let (lo, hi) = (setup.min_keycode, setup.max_keycode);
                let map = conn.get_keyboard_mapping(lo, hi - lo + 1).unwrap().reply().unwrap();
                let per = map.keysyms_per_keycode as usize;
                let kc = |sym: u32| map.keysyms.chunks(per).position(|c| c.contains(&sym)).map(|i| i as u8 + lo).expect("keycode");
                let (mk, kk) = (kc(msym), kc(ksym));
                conn.xtest_fake_input(KEY_PRESS_EVENT, mk, 0, root, 0, 0, 0).unwrap();
                conn.xtest_fake_input(KEY_PRESS_EVENT, kk, 0, root, 0, 0, 0).unwrap();
                conn.xtest_fake_input(KEY_RELEASE_EVENT, kk, 0, root, 0, 0, 0).unwrap();
                conn.xtest_fake_input(KEY_RELEASE_EVENT, mk, 0, root, 0, 0, 0).unwrap();
            }
            "sleep" => {
                conn.flush().unwrap();
                std::thread::sleep(std::time::Duration::from_millis(num(it.next()) as u64));
            }
            "shot" => {
                let path = it.next().expect("shot FILE");
                let (w, h) = (screen.width_in_pixels, screen.height_in_pixels);
                let img = conn.get_image(ImageFormat::Z_PIXMAP, root, 0, 0, w, h, !0).unwrap().reply().unwrap();
                let mut rgba = Vec::with_capacity(w as usize * h as usize * 4);
                for px in img.data.chunks(4) {
                    rgba.extend_from_slice(&[px[2], px[1], px[0], 255]);
                }
                std::fs::write(path, png(w as usize, h as usize, &rgba)).unwrap();
                println!("wrote {path}");
            }
            other => panic!("unknown command {other}"),
        }
        conn.flush().unwrap();
    }
    let _ = ptr;
}
