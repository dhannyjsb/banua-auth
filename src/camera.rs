//! Webcam frames through Media Foundation, read until an authenticator QR code shows up.
//! Nothing is written to disk.

use crate::{accounts::Reply, import, qr};
use image::GrayImage;
use std::sync::{
    atomic::{AtomicU64, Ordering},
    mpsc::{sync_channel, Receiver},
};
use windows::Win32::{
    Media::MediaFoundation::*,
    System::Com::{CoInitializeEx, CoTaskMemFree, CoUninitialize, COINIT_MULTITHREADED},
};
use zeroize::{Zeroize, Zeroizing};

const STREAM: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
const UNAVAILABLE: &str =
    "Camera unavailable. Check it is connected, not in use, and allowed in Windows privacy settings.";

/// Every start or stop moves on; a running scan quits when it is no longer current.
static CURRENT: AtomicU64 = AtomicU64::new(0);

pub fn begin() -> u64 {
    CURRENT.fetch_add(1, Ordering::SeqCst) + 1
}
pub fn stop() {
    CURRENT.fetch_add(1, Ordering::SeqCst);
}
pub fn current(id: u64) -> bool {
    CURRENT.load(Ordering::SeqCst) == id
}

/// A small RGB picture for the screen.
pub struct Preview {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<u8>,
}

/// Camera rows are BGRX, bottom-up when the stride is negative.
fn row(data: &[u8], stride: i32, height: usize, y: usize) -> &[u8] {
    let step = stride.unsigned_abs() as usize;
    let y = if stride < 0 { height - 1 - y } else { y };
    &data[y * step..][..step]
}

fn gray(data: &[u8], width: usize, height: usize, stride: i32) -> Option<GrayImage> {
    let mut out = Vec::with_capacity(width * height);
    for y in 0..height {
        for p in row(data, stride, height, y)[..width * 4].chunks_exact(4) {
            let (b, g, r) = (u32::from(p[0]), u32::from(p[1]), u32::from(p[2]));
            out.push(((r * 77 + g * 150 + b * 29) >> 8) as u8);
        }
    }
    GrayImage::from_raw(width as u32, height as u32, out)
}

fn preview(data: &[u8], width: usize, height: usize, stride: i32) -> Preview {
    let step = width.div_ceil(640).max(1);
    let (w, h) = (width / step, height / step);
    let mut rgb = Vec::with_capacity(w * h * 3);
    for y in 0..h {
        let line = row(data, stride, height, y * step);
        for x in 0..w {
            let p = &line[x * step * 4..][..3];
            rgb.extend_from_slice(&[p[2], p[1], p[0]]);
        }
    }
    Preview {
        width: w as u32,
        height: h as u32,
        rgb,
    }
}

/// Searches pictures until a code turns up that is not in `skip`.
fn search(
    pictures: Receiver<GrayImage>,
    skip: &[Zeroizing<String>],
) -> Option<Reply<Zeroizing<String>>> {
    for (i, picture) in pictures.into_iter().enumerate() {
        // Half size averages out noise, full size keeps the detail of dense codes.
        let picture = if i % 2 == 1 {
            image::imageops::thumbnail(&picture, picture.width() / 2, picture.height() / 2)
        } else {
            picture
        };
        if let Ok(text) = qr::decode(picture) {
            if !skip.contains(&text) {
                return Some(import::parse(text.trim()).map(|_| text));
            }
        }
    }
    None
}

/// Blocks while scanning `id`. Returns the first code not in `skip`, an error if that
/// code cannot be imported, or nothing once the scan is stopped.
pub fn scan(
    id: u64,
    skip: &[Zeroizing<String>],
    show: impl FnMut(Preview),
) -> Reply<Option<Zeroizing<String>>> {
    // SAFETY: COM and Media Foundation are started and stopped on this thread, and
    // every object made in `capture` is dropped before they are.
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED)
            .ok()
            .map_err(|_| UNAVAILABLE)?;
        let result = match MFStartup(MF_VERSION, MFSTARTUP_FULL) {
            Ok(()) => {
                let result = capture(id, skip, show);
                let _ = MFShutdown();
                result
            }
            Err(_) => Err(UNAVAILABLE),
        };
        CoUninitialize();
        result
    }
}

unsafe fn first_camera() -> Reply<IMFMediaSource> {
    let mut attributes = None;
    MFCreateAttributes(&mut attributes, 1).map_err(|_| UNAVAILABLE)?;
    let attributes = attributes.ok_or(UNAVAILABLE)?;
    attributes
        .SetGUID(
            &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE,
            &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID,
        )
        .map_err(|_| UNAVAILABLE)?;
    let mut list: *mut Option<IMFActivate> = std::ptr::null_mut();
    let mut count = 0;
    MFEnumDeviceSources(&attributes, &mut list, &mut count).map_err(|_| UNAVAILABLE)?;
    if list.is_null() {
        return Err("No camera found");
    }
    // Take ownership of every entry so each one is released.
    let devices: Vec<Option<IMFActivate>> = (0..count as usize)
        .map(|i| std::ptr::read(list.add(i)))
        .collect();
    CoTaskMemFree(Some(list as *const _));
    let device = devices.into_iter().flatten().next();
    device
        .ok_or("No camera found")?
        .ActivateObject()
        .map_err(|_| UNAVAILABLE)
}

/// The camera's own mode closest to 1920x1080, preferring a smooth frame rate.
unsafe fn nearest_to_1080p(reader: &IMFSourceReader) -> Option<IMFMediaType> {
    (0..)
        .map_while(|i| reader.GetNativeMediaType(STREAM, i).ok())
        .min_by_key(|t| {
            let size = t.GetUINT64(&MF_MT_FRAME_SIZE).unwrap_or(0);
            let rate = t.GetUINT64(&MF_MT_FRAME_RATE).unwrap_or(0);
            let pixels = (size >> 32) * (size & 0xffff_ffff);
            let fps = (rate >> 32) / (rate & 0xffff_ffff).max(1);
            (fps < 25, pixels.abs_diff(1920 * 1080), 60_u64.abs_diff(fps))
        })
}

unsafe fn capture(
    id: u64,
    skip: &[Zeroizing<String>],
    mut show: impl FnMut(Preview),
) -> Reply<Option<Zeroizing<String>>> {
    let source = first_camera()?;
    let result = (|| {
        let mut attributes = None;
        MFCreateAttributes(&mut attributes, 1)?;
        let attributes = attributes.ok_or_else(windows::core::Error::empty)?;
        // Lets Windows convert whatever the camera sends (MJPEG, YUY2, NV12) to RGB.
        attributes.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)?;
        let reader = MFCreateSourceReaderFromMediaSource(&source, &attributes)?;
        // The default can be 4K, far too much to convert and search every frame.
        if let Some(native) = nearest_to_1080p(&reader) {
            reader.SetCurrentMediaType(STREAM, None, &native)?;
        }
        let wanted = MFCreateMediaType()?;
        wanted.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        wanted.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
        reader.SetCurrentMediaType(STREAM, None, &wanted)?;
        let actual = reader.GetCurrentMediaType(STREAM)?;
        let size = actual.GetUINT64(&MF_MT_FRAME_SIZE)?;
        let (width, height) = ((size >> 32) as usize, (size & 0xffff_ffff) as usize);
        let stride = actual
            .GetUINT32(&MF_MT_DEFAULT_STRIDE)
            .map_or(width as i32 * 4, |s| s as i32);
        windows::core::Result::Ok((reader, width, height, stride))
    })();
    let (reader, width, height, stride) = match result {
        Ok(v) => v,
        Err(_) => {
            let _ = source.Shutdown();
            return Err(UNAVAILABLE);
        }
    };
    let needed = stride.unsigned_abs() as usize * height;
    let usable = (1..=4096).contains(&width)
        && (1..=4096).contains(&height)
        && stride.unsigned_abs() as usize >= width * 4;

    // Searching is slower than the camera, so it gets its own thread and the newest frame
    // it has time for. The zero-size channel only accepts one while it is waiting.
    let found = std::thread::scope(|scope| {
        let (send, pictures) = sync_channel(0);
        let worker = scope.spawn(move || search(pictures, skip));
        let mut failed = !usable;
        while !failed && current(id) && !worker.is_finished() {
            let mut flags = 0;
            let mut sample = None;
            failed = reader
                .ReadSample(STREAM, 0, None, Some(&mut flags), None, Some(&mut sample))
                .is_err()
                || flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0;
            let Some(buffer) = sample.and_then(|s: IMFSample| s.ConvertToContiguousBuffer().ok())
            else {
                continue;
            };
            let mut pointer = std::ptr::null_mut();
            let mut length = 0;
            if buffer.Lock(&mut pointer, None, Some(&mut length)).is_err() {
                continue;
            }
            if length as usize >= needed {
                let data = std::slice::from_raw_parts(pointer, needed);
                show(preview(data, width, height, stride));
                if let Some(picture) = gray(data, width, height, stride) {
                    let _ = send.try_send(picture);
                }
            }
            let _ = buffer.Unlock();
        }
        drop(send);
        match worker.join() {
            Ok(Some(code)) => code.map(Some),
            _ if failed => Err(UNAVAILABLE),
            _ => Ok(None),
        }
    });
    let _ = source.Shutdown();
    found
}

impl Drop for Preview {
    fn drop(&mut self) {
        self.rgb.zeroize();
    }
}

#[test]
fn frames_become_upright_gray_and_preview() {
    // 2x2 BGRX stored bottom-up: the last stored row is the top one.
    let data = [
        0, 0, 0, 0, 0, 0, 0, 0, // bottom: black, black
        0, 0, 255, 0, 255, 255, 255, 0, // top: red, white
    ];
    let g = gray(&data, 2, 2, -8).unwrap();
    assert_eq!(g.into_raw(), [76, 255, 0, 0]);
    let p = preview(&data, 2, 2, -8);
    assert_eq!(p.rgb[..6], [255, 0, 0, 255, 255, 255]);
}

#[test]
fn search_skips_known_codes_and_reports_foreign_ones() {
    let picture = |text: &str| {
        qrcode::QrCode::new(text)
            .unwrap()
            .render::<image::Luma<u8>>()
            .build()
    };
    let run = |texts: [&str; 2], skip: &str| {
        let (send, pictures) = std::sync::mpsc::sync_channel(4);
        for text in texts {
            send.send(picture(text)).unwrap();
        }
        drop(send);
        search(pictures, &[Zeroizing::new(skip.to_owned())])
    };
    let (a, b) = (
        "otpauth://totp/a?secret=JBSWY3DPEHPK3PXP",
        "otpauth://totp/b?secret=JBSWY3DPEHPK3PXP",
    );
    assert_eq!(run([a, b], a).unwrap().unwrap().as_str(), b);
    assert!(run([a, a], a).is_none());
    assert!(run(["https://example.com", a], "").unwrap().is_err());
}
