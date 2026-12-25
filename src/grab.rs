//! Classify open/closed hand resources without relying on browser class names.
use crate::motion::Shape;
use std::ptr::null_mut;
use windows_sys::Win32::{Graphics::Gdi::*, UI::WindowsAndMessaging::*};
const SMALL_OPEN: &[u32] = &[
    0xebac08ae, 0x08246a93, 0x4c6da6a2, 0x35a3b480, 0x12c590e4, // Chromium
    // Additional Windows pan resources at 16–26 px.
    0x47ee8713, 0xc76b7666, 0xd857f218, 0x9093b461, 0xd96e2a43, 0x0954c6bc, 0x703fd1fa, 0x857691cf,
    0xaa905687, 0xe13fa840, 0x54586182, 0x2276e3f6, 0x0f3422be, // Windows
    0x3938f6ab, 0xe9902f22, 0xc78566e2, 0x4f0e852f, 0x6cc5f305, // Monochrome
    0x386a8b1f, 0x091b6322, 0x8d77159d, 0x9078cfe5,
];
const SMALL_CLOSED: &[u32] = &[
    0x16e15e5e, 0x9eb4e68e, 0x3e121ab5, 0x94aa215d, // Chromium
    0x0e8bba89, 0xd8ff074f, 0x8b112a57, 0xd2ed5d55, 0xb4b48f68, 0xb8eb4e1d, 0xc0e7d6d2, 0xe3c43444,
    0x18ec67d7, 0x659358c3, 0x0c8fffa4, 0x4302f12c, 0xc9e43fbe, 0xca62be22,
    0x981f3dac, // Windows
    0x3a49cbe2, 0xda61d39a, 0x4e99e0c7, 0xbd6e4f86, 0x2e8fec8d,
];
const OPEN: &[(u64, u64, usize)] = &[
    (0x3c7c7efffcfc7c30, 0x183c7e7ff8383410, 100), // Chromium
    (0x7c7efffffcfcfe7c, 0x387c7efff8787c10, 100),
    (0x3c7c7efffffc7c38, 0x183c7e7e7cfc3400, 100),
    (0x78fcfefffcfcfc38, 0x307cfefaf8f83810, 75),  // Qt
    (0x7c7efefffcfc7e18, 0x387c7efcfcfc3400, 85),  // Windows pan
    (0x7c7c7efffffe7e38, 0x383c7e7efcbc3e00, 100), // Monochrome open hand
    (0x7c7e7e7ffffe7e3e, 0x00383e7a782c2a00, 100),
    (0x787cfefffefc7e10, 0x387c7c7ab8b43400, 100),
    (0x3c3c7e7ffffe7e18, 0x003c3e7e7d7c3a08, 100),
    (0x7c7cfefffffc7e38, 0x387c7cfefc343400, 100),
    (0x3c3c7ffffffefe3e, 0x183c3e7ffcfc3a00, 100),
    (0x383c7e7ffefc3e10, 0x00383c7a78343400, 100),
];
const CLOSED: &[(u64, u64, usize)] = &[
    (0x3e7e7ffffffe7e3c, 0x1c3c7e7ffe7c3c00, 100), // Chromium
    (0x3c7e7efffffe7e3c, 0x001c3e7e7e3c3c18, 100),
    (0x3c7e7f7ffefe7c10, 0x003c7e7e7c7c2000, 100),
    (0x3e7efffffffe7e08, 0x003e7f7ffe2c2c00, 108),
    (0x3e7f7fffffffff7e, 0x1c3e7f7ffffe2e28, 100),
    (0x3c7effffffff7e3c, 0x187c7efffffc3c04, 100), // Qt
    (0x7c7cfefffffc7c38, 0x387c7e7efcfc3c00, 106), // Windows pan
    (0x7cfefefffffefe38, 0x787c7efefcfc7c00, 100),
];
fn classify(px: &mut [u32], w: usize, h: usize, hx: usize, hy: usize) -> Option<Shape> {
    let (mut l, mut t, mut r, mut b) = (w, h, 0, 0);
    let lum = |p: u32| ((p & 255) + 2 * ((p >> 8) & 255) + ((p >> 16) & 255)) as i32 / 4;
    for i in 0..w * h {
        let black = lum(px[i]);
        let white = lum(px[i + w * h]);
        px[i] = 0;
        if !(0..=127).contains(&(white - black)) {
            continue;
        }
        px[i] = if black + white >= 255 { 2 } else { 1 };
        l = l.min(i % w);
        t = t.min(i / w);
        r = r.max(i % w);
        b = b.max(i / w);
    }
    if !(l..=r).contains(&hx) || !(t..=b).contains(&hy) {
        return None;
    }
    let (width, height) = (r + 1 - l, b + 1 - t);
    if width < 6 || height < 6 {
        return None;
    }
    if width <= 16 && height <= 16 {
        let mut key = (2166136261u32 ^ (width * 256 + height) as u32).wrapping_mul(16777619);
        let mut outline = 0;
        for y in t..=b {
            for x in l..=r {
                let p = px[y * w + x];
                if outline == 0 {
                    outline = p;
                }
                key = (key
                    ^ if p == 0 {
                        0
                    } else if p == outline {
                        1
                    } else {
                        2
                    })
                .wrapping_mul(16777619);
            }
        }
        if SMALL_OPEN.contains(&key) {
            return Some(Shape::Grab);
        }
        if SMALL_CLOSED.contains(&key) {
            return Some(Shape::Grabbing);
        }
    }
    if width < 9 || height < 9 {
        return None;
    }
    let mut cells = [[0; 3]; 64];
    let mut palm = 0i32;
    for y in 0..32 {
        for x in 0..32 {
            let p = px[(t + (2 * y + 1) * height / 64) * w + l + (2 * x + 1) * width / 64] as usize;
            cells[y / 4 * 8 + x / 4][p] += 1;
            if p != 0 && (10..22).contains(&x) && (16..24).contains(&y) {
                palm += if p == 2 { 1 } else { -1 };
            }
        }
    }
    let fill = if palm > 0 { 2 } else { 1 };
    if palm.abs() < 54 || px[(t + height / 2) * w + l + width / 2] != fill {
        return None;
    }
    if !(t..t + height * 2 / 5).any(|y| {
        let mut inside = false;
        let mut runs = 0;
        for x in l..=r {
            let next = px[y * w + x] == fill;
            if next && !inside {
                runs += 1
            }
            inside = next;
        }
        runs >= if height < 15 { 2 } else { 3 }
    }) {
        return None;
    }
    let (mut outer, mut inner) = (0u64, 0u64);
    for (i, cell) in cells.iter().enumerate() {
        if cell[1] + cell[2] >= 8 {
            outer |= 1 << i;
        }
        if cell[fill as usize] >= 8 {
            inner |= 1 << i;
        }
    }
    let mirrored = (
        outer.reverse_bits().swap_bytes(),
        inner.reverse_bits().swap_bytes(),
    );
    if mirrored == (outer, inner) {
        return None;
    }
    let distance = |patterns: &[(u64, u64, usize)]| {
        patterns
            .iter()
            .map(|&(a, b, ratio)| {
                let cost = |(o, i): (u64, u64)| (o ^ a).count_ones() + (i ^ b).count_ones();
                cost((outer, inner)).min(cost(mirrored)) as usize
                    + (100 * width / height).abs_diff(ratio) / 3
            })
            .min()
            .unwrap()
    };
    let (open, closed) = (distance(OPEN), distance(CLOSED));
    if open == closed || open.min(closed) > 10 {
        None
    } else if open < closed {
        Some(Shape::Grab)
    } else {
        Some(Shape::Grabbing)
    }
}
pub fn detect(cursor: HCURSOR) -> Option<Shape> {
    unsafe {
        let mut info = ICONINFO::default();
        if GetIconInfo(cursor, &mut info) == 0 {
            return None;
        }
        let mut mask = BITMAP::default();
        GetObjectW(
            info.hbmMask,
            size_of::<BITMAP>() as _,
            (&mut mask as *mut BITMAP).cast(),
        );
        DeleteObject(info.hbmMask);
        let mono = info.hbmColor.is_null();
        if !mono {
            DeleteObject(info.hbmColor);
        }
        let (width, height) = (mask.bmWidth, mask.bmHeight / if mono { 2 } else { 1 });
        if info.fIcon != 0 || !(9..=256).contains(&width) || !(9..=256).contains(&height) {
            return None;
        }
        let (w, h) = if !mono && width == height && width > 32 {
            (32, 32)
        } else {
            (width, height)
        };
        let bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as _,
                biWidth: w,
                biHeight: -2 * h,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let dc = CreateCompatibleDC(null_mut());
        if dc.is_null() {
            return None;
        }
        let mut bits = null_mut();
        let bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        let old = SelectObject(dc, bmp);
        let mut result = None;
        if !old.is_null() && !bits.is_null() {
            let n = (w * h) as usize;
            std::ptr::write_bytes(bits.cast::<u32>(), 0, n);
            std::slice::from_raw_parts_mut(bits.cast::<u32>().add(n), n).fill(0xffffff);
            if DrawIconEx(dc, 0, 0, cursor, w, h, 0, null_mut(), DI_NORMAL) != 0
                && DrawIconEx(dc, 0, h, cursor, w, h, 0, null_mut(), DI_NORMAL) != 0
                && GdiFlush() != 0
            {
                let scale = |x: u32, a: i32, b: i32| {
                    ((x as i64 * a as i64 + b as i64 / 2) / b as i64) as usize
                };
                result = classify(
                    std::slice::from_raw_parts_mut(bits.cast(), 2 * n),
                    w as _,
                    h as _,
                    scale(info.xHotspot, w, width),
                    scale(info.yHotspot, h, height),
                );
            }
            SelectObject(dc, old);
        }
        DeleteObject(bmp);
        DeleteDC(dc);
        result
    }
}
#[test]
fn standard_cursors_are_not_grabs() {
    unsafe {
        for id in [
            IDC_ARROW,
            IDC_HAND,
            IDC_CROSS,
            IDC_IBEAM,
            IDC_SIZEALL,
            IDC_WAIT,
            IDC_NO,
            IDC_HELP,
            IDC_UPARROW,
            IDC_SIZEWE,
            IDC_SIZENS,
            IDC_APPSTARTING,
        ] {
            let h = LoadCursorW(null_mut(), id);
            assert!(!h.is_null());
            assert_eq!(detect(h), None);
        }
    }
}
#[test]
fn pan_hands() {
    use windows_sys::{
        Win32::{Foundation::FreeLibrary, System::LibraryLoader::*},
        w,
    };
    unsafe {
        let dll = LoadLibraryExW(
            w!("ieframe.dll"),
            null_mut(),
            LOAD_LIBRARY_AS_DATAFILE
                | LOAD_LIBRARY_AS_IMAGE_RESOURCE
                | LOAD_LIBRARY_SEARCH_SYSTEM32,
        );
        if dll.is_null() {
            return;
        }
        for size in [16, 18, 20, 22, 24, 25, 26, 32, 40, 48, 64, 96] {
            for (id, expected) in [(104usize, Shape::Grab), (105, Shape::Grabbing)] {
                let hand = LoadImageW(dll, id as _, IMAGE_CURSOR, size, size, 0);
                assert!(!hand.is_null());
                let shape = detect(hand);
                DestroyCursor(hand);
                assert_eq!(shape, Some(expected), "size {size}");
            }
        }
        FreeLibrary(dll);
    }
}
