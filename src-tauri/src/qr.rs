use crate::accounts::Reply;
use image::{GrayImage, ImageFormat, ImageReader, Limits};
use std::io::{Cursor, Read};
use zeroize::{Zeroize, Zeroizing};

fn decode(gray: GrayImage) -> Reply<Zeroizing<String>> {
    let mut prepared = rqrr::PreparedImage::prepare(gray);
    let grids = prepared.detect_grids();
    if grids.len() != 1 {
        return Err("Use one clear QR code per image");
    }
    let (_, text) = grids[0].decode().map_err(|_| "Could not read QR code")?;
    Ok(Zeroizing::new(text))
}

pub fn file(parent: &tauri::Window) -> Reply<Zeroizing<String>> {
    let path = rfd::FileDialog::new()
        .set_parent(parent)
        .add_filter("QR image", &["png", "jpg", "jpeg"])
        .pick_file()
        .ok_or("No file selected")?;
    if path.to_string_lossy().starts_with(r"\\") {
        return Err("Choose a local file");
    }
    let mut bytes = Zeroizing::new(Vec::new());
    std::fs::File::open(path)
        .and_then(|f| f.take(10485761).read_to_end(&mut bytes))
        .map_err(|_| "Image unavailable")?;
    read(&bytes)
}
pub(crate) fn read(bytes: &[u8]) -> Reply<Zeroizing<String>> {
    if bytes.len() > 10485760 {
        return Err("Maximum image size is 10 MiB");
    }
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| "Invalid image")?;
    if !matches!(reader.format(), Some(ImageFormat::Png | ImageFormat::Jpeg)) {
        return Err("Choose PNG or JPEG");
    }
    let mut limits = Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(96 * 1024 * 1024);
    reader.limits(limits);
    decode(
        reader
            .decode()
            .map_err(|_| "Invalid image or dimensions over 4096 px")?
            .into_luma8(),
    )
}
pub fn clipboard() -> Reply<Zeroizing<String>> {
    let mut clip = arboard::Clipboard::new().map_err(|_| "Clipboard busy")?;
    if let Ok(img) = clip.get_image() {
        if img.width > 4096 || img.height > 4096 {
            return Err("Maximum dimensions are 4096 px");
        }
        let mut pixels =
            image::RgbaImage::from_raw(img.width as u32, img.height as u32, img.bytes.into_owned())
                .ok_or("Invalid image")?;
        let gray = image::imageops::grayscale(&pixels);
        pixels.as_mut().zeroize();
        return decode(gray);
    }
    clip.get_text()
        .map(Zeroizing::new)
        .map_err(|_| "Copy a QR image or authenticator URI first")
}
#[test]
fn qr_png() {
    let text = "otpauth://totp/demo?secret=JBSWY3DPEHPK3PXP";
    let img = qrcode::QrCode::new(text)
        .unwrap()
        .render::<image::Luma<u8>>()
        .build();
    let mut png = Cursor::new(Vec::new());
    img.write_to(&mut png, ImageFormat::Png).unwrap();
    assert_eq!(read(png.get_ref()).unwrap().as_str(), text);
    assert!(read(b"not png").is_err());
}
