use super::*;
const URI:&str="otpauth://totp/Banua%3Aalice?issuer=Banua&secret=JBSWY3DPEHPK3PXP&algorithm=SHA256&digits=8&period=45";
#[test]
fn uri() {
    let m = parse(URI).unwrap();
    let a = &m.entries[0];
    assert_eq!(
        (&a.name[..], &a.issuer[..], a.digits, a.algorithm, a.period),
        ("alice", "Banua", 2, 2, 45)
    );
    for bad in ["&secret=ABC", "&period=10", "&counter=1"] {
        assert!(parse(&format!("{URI}{bad}")).is_err())
    }
    assert!(parse(&URI.replace("SHA256", "MD5")).is_err());
    assert!(parse(&URI.replace("totp", "hotp")).is_err());
    assert!(parse("otpauth-migration://offline?data=AAAA").is_err());
}
#[test]
fn otpauth_round_trip() {
    for uri in [
        URI,
        "otpauth://hotp/Example%3Abob%20smith?issuer=Example&secret=GEZDGNBVGY3TQOJQ&counter=7",
        "otpauth://totp/plain?secret=JBSWY3DPEHPK3PXP&algorithm=SHA512",
    ] {
        let a = &parse(uri).unwrap().entries[0];
        let b = &parse(&otpauth(a)).unwrap().entries[0];
        assert_eq!(
            (
                &a.secret,
                &a.name,
                &a.issuer,
                a.algorithm,
                a.digits,
                a.kind,
                a.counter,
                a.period
            ),
            (
                &b.secret,
                &b.name,
                &b.issuer,
                b.algorithm,
                b.digits,
                b.kind,
                b.counter,
                b.period
            )
        );
    }
}
#[test]
fn migration_image_round_trip() {
    let payload = part(0, 12);
    let uri = format!(
        "otpauth-migration://offline?data={}",
        BASE64.encode(&payload.encode_to_vec())
    );
    let image = qrcode::QrCode::new(uri.as_bytes())
        .unwrap()
        .render::<image::Luma<u8>>()
        .build();
    for format in [image::ImageFormat::Png, image::ImageFormat::Jpeg] {
        let mut bytes = std::io::Cursor::new(Vec::new());
        image.write_to(&mut bytes, format).unwrap();
        let decoded = crate::qr::read(bytes.get_ref()).unwrap();
        let result = parse(&decoded).unwrap();
        assert_eq!(result.entries[0].name, "alice");
        assert_eq!(result.id, 12);
    }
}
fn part(index: i32, id: i32) -> Migration {
    let mut a = parse(URI).unwrap().entries.remove(0);
    a.secret[0] = index as u8;
    let m = Migration {
        version: 1,
        entries: vec![a],
        size: 2,
        index,
        id,
    };
    let data = BASE64.encode(&m.encode_to_vec());
    parse(&format!(
        "otpauth-migration://offline?data={}",
        percent_encoding::utf8_percent_encode(&data, percent_encoding::NON_ALPHANUMERIC)
    ))
    .unwrap()
}
#[test]
fn multipart_atomic_duplicate_detection() {
    let mut db = Connection::open_in_memory().unwrap();
    crate::database::migrate(&mut db).unwrap();
    let key = Key::new(Box::new([42; 32]));
    let mut b = Batch::empty(&part(1, -7));
    b.add(part(1, -7)).unwrap();
    let stale = b.token.clone();
    assert!(b.save(&mut db, &key, &stale).is_err());
    assert!(b.add(part(1, -7)).is_err());
    assert!(b.add(part(0, 5)).is_err());
    assert!(accounts::all(&db, &key).unwrap().is_empty());
    b.add(part(0, -7)).unwrap();
    assert!(b.save(&mut db, &key, &stale).is_err());
    b.preview(&[]);
    assert_eq!(b.save(&mut db, &key, &b.token).unwrap(), 2);
    assert!(b.save(&mut db, &key, &b.token).is_err());
    let rows = accounts::all(&db, &key).unwrap();
    assert!(b.preview(&rows).rows.iter().all(|r| r.duplicate));
    assert_eq!(b.save(&mut db, &key, &b.token).unwrap(), 0);
    assert_eq!(rows[0].1.period, 30);
    assert_eq!(rows[0].1.secret[0], 0);
}

#[test]
fn google_export_with_account_ids() {
    // One entry carrying the string field 8 that newer Google exports add.
    let mut entry = vec![0x0a, 10];
    entry.extend_from_slice(b"1234567890");
    entry.extend_from_slice(&[0x12, 4]);
    entry.extend_from_slice(b"demo");
    entry.extend_from_slice(&[0x20, 1, 0x28, 1, 0x30, 2, 0x42, 3]);
    entry.extend_from_slice(b"abc");
    let mut bytes = vec![0x0a, entry.len() as u8];
    bytes.extend_from_slice(&entry);
    bytes.extend_from_slice(&[0x10, 2, 0x18, 1]);
    let mut url = Url::parse("otpauth-migration://offline").unwrap();
    url.query_pairs_mut()
        .append_pair("data", &BASE64.encode(&bytes));
    let m = parse(url.as_str()).unwrap();
    assert_eq!((m.entries.len(), m.entries[0].period), (1, 30));
    assert_eq!(m.entries[0].name, "demo");
}
