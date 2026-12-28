//! Font files added while the app runs (`Fonts::add`): WOFF and WOFF2 as well as TrueType, each
//! face once, and the library `Fonts::get` answers with grows. The packed files are made here
//! from the in-memory test font, following the WOFF 1.0 and WOFF 2.0 specifications.

use super::*;
use std::io::Write as _;

fn be16(out: &mut Vec<u8>, v: u16) {
    out.extend(v.to_be_bytes());
}

fn be32(out: &mut Vec<u8>, v: u32) {
    out.extend(v.to_be_bytes());
}

fn pad4(n: usize) -> usize {
    n.div_ceil(4) * 4
}

/// The tables of a TrueType file: each one's tag, checksum and bytes, in directory order.
fn tables(sfnt: &[u8]) -> Vec<([u8; 4], u32, &[u8])> {
    let n = u16::from_be_bytes([sfnt[4], sfnt[5]]) as usize;
    (0..n)
        .map(|i| {
            let r = &sfnt[12 + 16 * i..28 + 16 * i];
            let word = |at: usize| u32::from_be_bytes([r[at], r[at + 1], r[at + 2], r[at + 3]]);
            let (offset, length) = (word(8) as usize, word(12) as usize);
            ([r[0], r[1], r[2], r[3]], word(4), &sfnt[offset..offset + length])
        })
        .collect()
}

fn sfnt_size(tables: &[([u8; 4], u32, &[u8])]) -> u32 {
    (12 + 16 * tables.len() + tables.iter().map(|t| pad4(t.2.len())).sum::<usize>()) as u32
}

/// `sfnt` as a WOFF file, every table compressed with zlib.
fn woff(sfnt: &[u8]) -> Vec<u8> {
    let tables = tables(sfnt);
    let packed: Vec<Vec<u8>> = tables
        .iter()
        .map(|(_, _, data)| {
            let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
            z.write_all(data).unwrap();
            let z = z.finish().unwrap();
            if z.len() < data.len() { z } else { data.to_vec() }
        })
        .collect();
    let mut offset = 44 + 20 * tables.len();
    let mut dir = Vec::new();
    let mut body = Vec::new();
    for ((tag, sum, data), packed) in tables.iter().zip(&packed) {
        dir.extend(tag);
        be32(&mut dir, offset as u32);
        be32(&mut dir, packed.len() as u32);
        be32(&mut dir, data.len() as u32);
        be32(&mut dir, *sum);
        body.extend(packed);
        body.resize(pad4(body.len()), 0);
        offset = 44 + 20 * tables.len() + body.len();
    }
    let mut out = b"wOFF".to_vec();
    out.extend(&sfnt[..4]);
    be32(&mut out, (44 + dir.len() + body.len()) as u32);
    be16(&mut out, tables.len() as u16);
    be16(&mut out, 0);
    be32(&mut out, sfnt_size(&tables));
    be16(&mut out, 1);
    be16(&mut out, 0);
    out.extend([0u8; 20]);
    out.extend(dir);
    out.extend(body);
    out
}

fn base128(out: &mut Vec<u8>, mut v: u32) {
    let mut bytes = vec![(v & 0x7f) as u8];
    v >>= 7;
    while v > 0 {
        bytes.push((v & 0x7f) as u8 | 0x80);
        v >>= 7;
    }
    out.extend(bytes.iter().rev());
}

/// `sfnt` as a WOFF2 file: every table kept as it is (the null transform; for `glyf` and `loca`
/// that is transform version 3), all in one Brotli stream.
fn woff2(sfnt: &[u8]) -> Vec<u8> {
    let tables = tables(sfnt);
    let mut dir = Vec::new();
    let mut stream = Vec::new();
    for (tag, _, data) in &tables {
        let version = if matches!(tag, b"glyf" | b"loca") { 3 } else { 0 };
        dir.push(63 | (version << 6));
        dir.extend(tag);
        base128(&mut dir, data.len() as u32);
        stream.extend(*data);
    }
    let mut packed = Vec::new();
    let params = brotli::enc::BrotliEncoderParams::default();
    brotli::BrotliCompress(&mut stream.as_slice(), &mut packed, &params).unwrap();
    let length = pad4(48 + dir.len() + packed.len());
    let mut out = b"wOF2".to_vec();
    out.extend(&sfnt[..4]);
    be32(&mut out, length as u32);
    be16(&mut out, tables.len() as u16);
    be16(&mut out, 0);
    be32(&mut out, sfnt_size(&tables));
    be32(&mut out, packed.len() as u32);
    be16(&mut out, 1);
    be16(&mut out, 0);
    out.extend([0u8; 20]);
    out.extend(dir);
    out.extend(packed);
    out.resize(length, 0);
    out
}

fn drawn_in(fonts: &Fonts, family: &str) -> String {
    fonts.layout("Ab", &Style { family: family.into(), size: 20.0, ..Style::default() }).unwrap().family
}

#[test]
fn woff_and_woff2_files_are_fonts_like_truetype_ones() {
    let ttf = testfont::font("Packed Face", "Ab", 600);
    for (magic, file) in [(&[0, 1, 0, 0], ttf.clone()), (b"wOFF", woff(&ttf)), (b"wOF2", woff2(&ttf))] {
        let kind = String::from_utf8_lossy(magic).into_owned();
        assert_eq!(&file[..4], magic);
        let (grown, families) = Fonts::from_faces([]).with_files([file]);
        assert_eq!(families, ["Packed Face"], "{kind}");
        let fonts = grown.unwrap_or_else(|| panic!("{kind}: a new library"));
        assert!(fonts.has_family("packed face") && fonts.has_family("PackedFace"), "{kind}");
        assert_eq!(drawn_in(&fonts, "Packed Face"), "Packed Face", "{kind}: text is drawn in it");
    }
}

#[test]
fn files_that_are_no_font_add_nothing() {
    let ttf = testfont::font("Packed Face", "Ab", 600);
    let mut cut = woff2(&ttf);
    cut.truncate(cut.len() / 2);
    let mut garbled = woff(&ttf);
    for b in garbled.iter_mut().skip(64) {
        *b = !*b;
    }
    let (grown, families) = Fonts::from_faces([]).with_files([cut, garbled, b"not a font".to_vec(), Vec::new()]);
    assert!(grown.is_none() && families.is_empty(), "{families:?}");
}

#[test]
fn a_face_is_added_once() {
    let base = Fonts::from_faces([testfont::font("Base Face", "Ab", 600)]);
    let (same, families) = base.with_files([woff2(&testfont::font("Base Face", "Ab", 600))]);
    assert!(same.is_none(), "a face the library has is not added again");
    assert_eq!(families, ["Base Face"], "but its family is still the file's");
    let (grown, families) = base.with_files([testfont::font("Second Face", "Ab", 600), testfont::font("Second Face", "Ab", 600), testfont::font("Base Face", "Ab", 600)]);
    let grown = grown.unwrap();
    assert_eq!(families, ["Base Face", "Second Face"]);
    assert_eq!(grown.families(), ["Base Face", "Second Face"]);
    assert_eq!(grown.db.faces().count(), 2, "the second copy in one call is not added either");
    assert_eq!(drawn_in(&base, "Second Face"), "Base Face", "a library taken before keeps its faces");
}

/// Replaces the `name` table in `sfnt` with the given `(name_id, text)` records (and optional
/// format 1 langTagCount = 0 header) so tests can craft faces with typographic/WWS grouping IDs.
fn with_names(sfnt: &[u8], version: u16, records: &[(u16, &str)]) -> Vec<u8> {
    let mut name = Vec::new();
    let mut strings = Vec::new();
    let extra = if version == 1 { 2u16 } else { 0 };
    be16(&mut name, version);
    be16(&mut name, records.len() as u16);
    be16(&mut name, 6 + 12 * records.len() as u16 + extra);
    for (id, s) in records {
        let utf16: Vec<u8> = s.encode_utf16().flat_map(u16::to_be_bytes).collect();
        for v in [3u16, 1, 0x0409, *id, utf16.len() as u16, strings.len() as u16] {
            be16(&mut name, v);
        }
        strings.extend(utf16);
    }
    if version == 1 {
        be16(&mut name, 0);
    }
    name.extend(strings);
    let mut rebuilt: Vec<([u8; 4], Vec<u8>)> = tables(sfnt).into_iter().map(|(tag, _, data)| (tag, if &tag == b"name" { name.clone() } else { data.to_vec() })).collect();
    rebuilt.sort_by_key(|(tag, _)| *tag);
    let mut out = sfnt[..12].to_vec();
    let mut offset = 12 + 16 * rebuilt.len() as u32;
    let mut body = Vec::new();
    for (tag, data) in &rebuilt {
        let mut padded = data.clone();
        padded.resize(pad4(padded.len()), 0);
        let sum = table_checksum(&padded);
        out.extend(tag);
        be32(&mut out, sum);
        be32(&mut out, offset);
        be32(&mut out, data.len() as u32);
        offset += padded.len() as u32;
        body.extend(padded);
    }
    out.extend(body);
    out
}

/// Packs two SFNT faces into one TrueType Collection (`ttcf`), shifting each table's offset from
/// the start of the collection.
fn ttc(faces: &[Vec<u8>]) -> Vec<u8> {
    let header_len = 12 + 4 * faces.len();
    let mut offsets = Vec::with_capacity(faces.len());
    let mut body = Vec::new();
    for face in faces {
        let base = header_len + body.len();
        offsets.push(base as u32);
        let mut copy = face.clone();
        let n = u16::from_be_bytes([copy[4], copy[5]]) as usize;
        for i in 0..n {
            let at = 12 + i * 16 + 8;
            let old = u32::from_be_bytes([copy[at], copy[at + 1], copy[at + 2], copy[at + 3]]);
            copy[at..at + 4].copy_from_slice(&(old + base as u32).to_be_bytes());
        }
        body.extend(copy);
        body.resize(pad4(body.len()), 0);
    }
    let mut out = b"ttcf".to_vec();
    be32(&mut out, 0x0001_0000);
    be32(&mut out, faces.len() as u32);
    for o in offsets {
        be32(&mut out, o);
    }
    out.extend(body);
    out
}

#[test]
fn woff2_and_ttc_weight_faces_keep_their_own_family_names() {
    let base = testfont::font("Tmp", "Ab", 600);
    let extra_light = with_names(
        &base,
        0,
        &[(1, "Inter ExtraLight"), (2, "Regular"), (4, "Inter ExtraLight"), (6, "Inter-ExtraLight"), (16, "Inter"), (17, "ExtraLight"), (21, "Inter"), (22, "ExtraLight")],
    );
    let black = with_names(&base, 0, &[(1, "Inter Black"), (2, "Regular"), (4, "Inter Black"), (6, "Inter-Black"), (16, "Inter"), (17, "Black")]);
    let regular = with_names(&base, 0, &[(1, "Inter"), (2, "Regular"), (4, "Inter Regular"), (6, "Inter-Regular")]);

    // Sanity check: without stripping IDs 16/17/21/22, fontdb folds ExtraLight under "Inter".
    assert_eq!(Fonts::from_faces([extra_light.clone()]).families(), ["Inter"]);

    let (grown, families) = Fonts::from_faces([]).with_files([woff2(&extra_light), regular.clone()]);
    assert_eq!(families, ["Inter", "Inter ExtraLight"]);
    let fonts = grown.unwrap();
    assert_eq!(fonts.families(), ["Inter", "Inter ExtraLight"]);
    assert_eq!(drawn_in(&fonts, "Inter ExtraLight"), "Inter ExtraLight");

    // TrueType collection holding two grouped weight faces keeps both distinct names.
    let (grown, families) = Fonts::from_faces([]).with_files([ttc(&[extra_light.clone(), black])]);
    assert_eq!(families, ["Inter Black", "Inter ExtraLight"]);
    assert_eq!(grown.unwrap().families(), ["Inter Black", "Inter ExtraLight"]);

    // A face that only carries ID 16 (no ID 1) is never stripped down to nothing.
    let only_16 = with_names(&base, 0, &[(2, "Regular"), (6, "OnlySixteen"), (16, "Only Sixteen")]);
    let (_, families) = Fonts::from_faces([]).with_files([only_16]);
    assert_eq!(families, ["Only Sixteen"]);

    // Format 1 `name` tables shift their trailing language-tag header when grouping records drop.
    let mut v1 = with_names(&base, 1, &[(1, "Inter Semibold"), (2, "Regular"), (4, "Inter Semibold"), (6, "Inter-Semibold"), (16, "Inter"), (17, "SemiBold")]);
    drop_grouping_names(&mut v1);
    let parsed = skrifa::FontRef::new(&v1).unwrap();
    use skrifa::MetadataProvider as _;
    let fam: Vec<String> = parsed.localized_strings(skrifa::string::StringId::FAMILY_NAME).map(|s| s.to_string()).collect();
    let typo: Vec<String> = parsed.localized_strings(skrifa::string::StringId::TYPOGRAPHIC_FAMILY_NAME).map(|s| s.to_string()).collect();
    assert_eq!(fam, ["Inter Semibold"]);
    assert!(typo.is_empty(), "grouping id 16 was dropped: {typo:?}");
}

#[test]
fn fonts_added_while_running_are_what_get_answers_with() {
    let family = "Zz Added While Running";
    let file = || testfont::font(family, "\u{E000}\u{E001}", 600);
    assert!(!Fonts::get().has_family(family));
    let before = Fonts::get();
    let gen_before = Fonts::generation();
    assert_eq!(Fonts::add([woff2(&file())]), [family]);
    let after = Fonts::get();
    assert!(after.has_family(family) && !before.has_family(family));
    assert_eq!(after.families().len(), before.families().len() + 1);
    let gen_after = Fonts::generation();
    assert!(gen_after > gen_before);
    assert!(Fonts::families_since(gen_before).iter().any(|f| f == family));
    assert!(Fonts::families_since(gen_after).is_empty());
    assert_eq!(Fonts::add([file()]), [family], "adding it again answers the same");
    assert!(std::ptr::eq(Fonts::get(), after), "and keeps the library");
    assert_eq!(Fonts::generation(), gen_after, "duplicate faces do not bump generation");
    assert!(Fonts::add([b"nothing".to_vec()]).is_empty());
}

#[test]
fn woff1_and_woff2_size_bombs_are_rejected_before_allocation() {
    // 88-byte WOFF1 declaring a single table with origLength = 0x8000_0064 (2.1 GB), which would
    // panic with capacity overflow inside wuff::decompress_woff1 without header pre-validation.
    let make_woff1_bomb = |total_sfnt: u32, orig_len: u32| -> Vec<u8> {
        let mut out = Vec::with_capacity(88);
        out.extend(b"wOFF");
        be32(&mut out, 0x0001_0000); // flavor
        be32(&mut out, 88); // length
        be16(&mut out, 1); // numTables
        be16(&mut out, 0); // reserved
        be32(&mut out, total_sfnt); // totalSfntSize
        be16(&mut out, 1); // majorVersion
        be16(&mut out, 0); // minorVersion
        for _ in 0..5 {
            be32(&mut out, 0); // meta + priv fields
        }
        // Single 20-byte table directory entry pointing to 24 bytes of dummy compressed data.
        out.extend(b"head");
        be32(&mut out, 64); // offset
        be32(&mut out, 24); // compLength
        be32(&mut out, orig_len); // origLength
        be32(&mut out, 0); // origChecksum
        out.extend([0u8; 24]);
        assert_eq!(out.len(), 88);
        out
    };
    assert!(sfnt(make_woff1_bomb(100, 0x8000_0064)).is_none(), "2.1 GB table origLength rejected");
    assert!(sfnt(make_woff1_bomb(0x8000_0064, 0x8000_0064)).is_none(), "2.1 GB totalSfntSize rejected");
    assert!(sfnt(make_woff1_bomb(2 * 1024 * 1024, 2 * 1024 * 1024)).is_none(), "implausible 2 MiB expansion on 88-byte input rejected");
    assert!(Fonts::add([make_woff1_bomb(100, 0x8000_0064)]).is_empty());

    // WOFF2 header declaring totalSfntSize > MAX_FONT_BYTES and a table directory entry whose
    // UIntBase128 origLength exceeds the budget.
    let mut w2 = Vec::new();
    w2.extend(b"wOF2");
    be32(&mut w2, 0x0001_0000);
    be32(&mut w2, 0); // patched with final length below
    be16(&mut w2, 1); // numTables
    be16(&mut w2, 0); // reserved
    be32(&mut w2, (MAX_FONT_BYTES as u32) + 4096); // totalSfntSize > MAX_FONT_BYTES
    be32(&mut w2, 4); // totalCompressedSize
    be16(&mut w2, 1);
    be16(&mut w2, 0);
    for _ in 0..5 {
        be32(&mut w2, 0);
    }
    w2.push(1); // known tag 1 (head), format 0 (untransformed)
    base128(&mut w2, 100);
    w2.extend([0u8; 4]);
    let len = w2.len() as u32;
    w2[8..12].copy_from_slice(&len.to_be_bytes());
    assert!(sfnt(w2).is_none(), "oversized WOFF2 totalSfntSize rejected");

    // WOFF2 with plausible totalSfntSize header but huge table origLength (50 MiB on < 64 bytes).
    let mut w2_table = Vec::new();
    w2_table.extend(b"wOF2");
    be32(&mut w2_table, 0x0001_0000);
    be32(&mut w2_table, 0);
    be16(&mut w2_table, 1);
    be16(&mut w2_table, 0);
    be32(&mut w2_table, 1000); // deceptive small totalSfntSize
    be32(&mut w2_table, 4);
    be16(&mut w2_table, 1);
    be16(&mut w2_table, 0);
    for _ in 0..5 {
        be32(&mut w2_table, 0);
    }
    w2_table.push(1); // known tag 1 (head), untransformed
    base128(&mut w2_table, 50 * 1024 * 1024);
    w2_table.extend([0u8; 4]);
    let len = w2_table.len() as u32;
    w2_table[8..12].copy_from_slice(&len.to_be_bytes());
    assert!(sfnt(w2_table).is_none(), "oversized WOFF2 table origLength rejected");
}
