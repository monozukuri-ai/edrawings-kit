use edrawings_core::*;
use flate2::{Compression, write::ZlibEncoder};
use std::io::Write;

// Invented wire bytes with embedded ']' decoys. No dependency on the profile's
// cursor, length calculator, or research Python implementation.
fn block(revision: u32, include: &[u8], delta: u32) -> Vec<u8> {
    block_with_blob_2(revision, include, delta, 24)
}
/// The Creo 11 publisher writes a 16-byte second blob where SOLIDWORKS writes 24.
fn block_with_blob_2(revision: u32, include: &[u8], delta: u32, blob_2: usize) -> Vec<u8> {
    let tail = match revision {
        22 => 4,
        26 => 12,
        _ => 48,
    };
    block_with_blobs(revision, include, delta, 16, blob_2, tail)
}
/// Every size that differs between writers: the first and third opaque blobs
/// and the bytes after the third.
fn block_with_blobs(
    revision: u32,
    include: &[u8],
    delta: u32,
    blob_0: usize,
    blob_2: usize,
    tail: usize,
) -> Vec<u8> {
    fn blob(out: &mut Vec<u8>, b: &[u8]) {
        out.push(b.len() as u8);
        out.extend(b);
    }
    let mut p = vec![0xbe];
    for s in [b"]h\0".as_slice(), b"writer", b"", b"\xff"] {
        blob(&mut p, s);
    }
    p.push(1);
    p.extend([0; 64]);
    p.extend(revision.to_le_bytes());
    p.push(0);
    p.extend([b']'; 16]);
    blob(&mut p, include);
    blob(&mut p, &vec![0; blob_0]);
    blob(&mut p, &[0; 16]);
    blob(&mut p, b"config");
    p.extend([0, 1]);
    blob(&mut p, format!("{revision};").as_bytes());
    p.push(0);
    blob(&mut p, &vec![b']'; blob_2]);
    p.extend(vec![0; tail]);
    let mut out = vec![b'['];
    out.extend((p.len() as u32 - delta).to_le_bytes());
    out.extend(p);
    out.push(b']');
    out
}
fn file(version: &str, body: &[u8], prefix: &[u8]) -> Vec<u8> {
    let mut out = format!(";; HSF V{version} \n").into_bytes();
    out.extend(prefix);
    out.push(b'Z');
    let mut z = ZlibEncoder::new(Vec::new(), Compression::default());
    z.write_all(body).unwrap();
    out.extend(z.finish().unwrap());
    out.push(0);
    out
}
fn root() -> Vec<u8> {
    let mut p = b"I\x04\0\0\0B\0".to_vec();
    for f in [-1f32, -1., -1., 1., 1., 1.] {
        p.extend(f.to_le_bytes());
    }
    p
}
/// HSF 20.90 writes a zero byte after the bounding opcode.
fn root_2090() -> Vec<u8> {
    let mut p = b"I\x04\x80\0\0B\0\0".to_vec();
    for f in [-1f32, -1., -1., 1., 1., 1.] {
        p.extend(f.to_le_bytes());
    }
    p
}
fn doc(data: &[u8]) -> Document {
    read_bytes(data, &ReadOptions::default()).unwrap()
}
fn parse(d: &Document) -> HsfDocument {
    d.parse_hsf_with_user_data(None, HsfMode::Partial, UserDataPolicy::EdrawingsFirstBeV2)
        .unwrap()
}
#[test]
fn profiles_preserve_fields_and_continue_only_from_computed_end() {
    for (version, revision) in [
        ("8.05", 22),
        ("14.50", 39),
        ("16.10", 41),
        ("17.85", 43),
        ("18.00", 44),
        ("19.10", 45),
        ("19.10", 46),
        ("19.10", 47),
        ("19.10", 48),
        ("19.10", 49),
        ("19.10", 50),
        ("19.10", 51),
    ] {
        for include in [b"".as_slice(), b"/include/test"] {
            let delta = 1 + u32::from(include.is_empty());
            let header = block(revision, include, delta);
            let mut body = header.clone();
            body.extend(b"U\x03\0x=yz");
            let d = doc(&file(version, &body, &root()));
            let p = parse(&d);
            let s = p.summary();
            assert_eq!(s.stages.hsf_syntax, Status::Partial);
            assert!(s.unparsed.is_empty()); // Coverage does not erase inference.
            assert_eq!(s.diagnostics.len(), 1);
            assert_eq!(s.diagnostics[0].code, "hsf.experimental_user_data");
            let r = &s.records[3];
            assert_eq!(p.source_bytes(&r.source).unwrap(), header);
            let u = r.user_data.as_ref().unwrap();
            assert_eq!(u.computed_payload_length - u.declared_length, delta);
            assert!(!u.native_reader_verified);
            let mut at = 0;
            for f in &u.fields {
                assert_eq!(f.source.offset, at);
                assert_eq!(f.source.domain_id, r.source.domain_id);
                at += f.source.length;
                assert_eq!(
                    p.source_bytes(&f.source).unwrap().len() as u64,
                    f.source.length
                );
            }
            assert_eq!(at, header.len() as u64);
            assert_eq!(s.records[4].source.offset, at);
            assert_eq!(s.records[4].kind, "user_options");
            assert_eq!(
                d.parse_hsf(None, HsfMode::Partial)
                    .unwrap()
                    .summary()
                    .domains[1]
                    .parsed_bytes,
                0
            );
            let e = d
                .parse_hsf_with_user_data(None, HsfMode::Strict, UserDataPolicy::EdrawingsFirstBeV2)
                .unwrap_err();
            assert!(e.to_string().contains("hsf.experimental_user_data"));
            let scene = d
                .read_scene_with_user_data(
                    None,
                    HsfMode::Partial,
                    UserDataPolicy::EdrawingsFirstBeV2,
                )
                .unwrap();
            assert!(scene.summary().instances.is_empty());
            assert!(
                scene
                    .summary()
                    .diagnostics
                    .iter()
                    .any(|d| d.code == "hsf.user_data_semantics")
            );
        }
    }
}
#[test]
fn twenty_ninety_headers_keep_the_nineteen_ten_fields() {
    // SOLIDWORKS 2025 and 2026 write revisions 49 to 51 under HSF 20.90 with an
    // empty include path; the fields, tail and accounting are those of 19.10.
    for revision in [49, 50, 51] {
        for include in [b"".as_slice(), b"/include/test"] {
            let delta = 1 + u32::from(include.is_empty());
            let header = block(revision, include, delta);
            let mut body = header.clone();
            body.extend(b"U\x03\0x=yz");
            let p = parse(&doc(&file("20.90", &body, &root_2090())));
            let s = p.summary();
            assert!(s.unparsed.is_empty());
            let r = &s.records[3];
            assert_eq!(p.source_bytes(&r.source).unwrap(), header);
            assert_eq!(
                r.user_data.as_ref().unwrap().profile,
                format!("edrawings-first-be-v2-hsf-20.90-revision-{revision}")
            );
            assert_eq!(s.records[4].kind, "user_options");
        }
    }
    // Revisions outside 49..=51 stay unverified for 20.90.
    let body = [block(48, b"", 2), b"U\x03\0x=yz".to_vec()].concat();
    let p = parse(&doc(&file("20.90", &body, &root_2090())));
    assert_eq!(
        p.summary().diagnostics[0].code,
        "edrawings.user_data_profile_mismatch"
    );
}
#[test]
fn creo_header_has_a_shorter_second_blob() {
    // The Creo 11 publisher writes HSF 21.15 (framed as 20.90) with revision 51
    // and a 16-byte second blob; the other fields are those of SOLIDWORKS.
    for include in [b"".as_slice(), b"/include/test"] {
        let delta = 1 + u32::from(include.is_empty());
        let header = block_with_blob_2(51, include, delta, 16);
        let body = [header.clone(), b"U\x03\0x=yz".to_vec()].concat();
        let p = parse(&doc(&file("21.15", &body, &root_2090())));
        let s = p.summary();
        assert!(s.unparsed.is_empty());
        let r = &s.records[3];
        assert_eq!(p.source_bytes(&r.source).unwrap(), header);
        assert_eq!(
            r.user_data.as_ref().unwrap().profile,
            "edrawings-first-be-v2-hsf-21.15-revision-51"
        );
        assert_eq!(s.records[4].kind, "user_options");
    }
    // The SOLIDWORKS width under 21.15, another revision, and the Creo width
    // under 20.90 stay unverified.
    for (version, header) in [
        ("21.15", block(51, b"", 2)),
        ("21.15", block_with_blob_2(50, b"", 2, 16)),
        ("20.90", block_with_blob_2(51, b"", 2, 16)),
    ] {
        let body = [header, b"U\x03\0x=yz".to_vec()].concat();
        let p = parse(&doc(&file(version, &body, &root_2090())));
        assert_eq!(
            p.summary().diagnostics[0].code,
            "edrawings.user_data_profile_mismatch"
        );
    }
}
#[test]
fn headers_between_8_05_and_14_50_have_their_own_tails() {
    // Revision 26 (HSF 10.02) ends with twelve bytes after the third blob;
    // revisions 33 (12.00) and 35 (13.05) with the 48 bytes of the later ones.
    for (version, revision) in [("10.02", 26), ("12.00", 33), ("13.05", 35)] {
        for include in [b"".as_slice(), b"/include/test"] {
            let delta = 1 + u32::from(include.is_empty());
            let header = block(revision, include, delta);
            let body = [header.clone(), b"U\x03\0x=yz".to_vec()].concat();
            let p = parse(&doc(&file(version, &body, &root())));
            let s = p.summary();
            assert!(s.unparsed.is_empty(), "{version}");
            let r = &s.records[3];
            assert_eq!(p.source_bytes(&r.source).unwrap(), header);
            assert_eq!(
                r.user_data.as_ref().unwrap().profile,
                format!("edrawings-first-be-v2-hsf-{version}-revision-{revision}")
            );
            assert_eq!(s.records[4].kind, "user_options");
        }
    }
    // Another version's tail, and another version's revision, do not fit.
    for (version, header) in [
        ("10.02", block_with_blobs(26, b"", 2, 16, 24, 4)),
        ("10.02", block_with_blobs(26, b"", 2, 16, 24, 48)),
        ("12.00", block_with_blobs(33, b"", 2, 16, 24, 12)),
        ("13.05", block_with_blobs(35, b"", 2, 16, 24, 12)),
        ("10.02", block(33, b"", 2)),
        ("12.00", block(35, b"", 2)),
        ("13.05", block(26, b"", 2)),
        ("12.15", block(33, b"", 2)),
    ] {
        let body = [header, b"U\x03\0x=yz".to_vec()].concat();
        let p = parse(&doc(&file(version, &body, &root())));
        assert_eq!(
            p.summary().diagnostics[0].code,
            "edrawings.user_data_profile_mismatch",
            "{version}"
        );
        assert_eq!(p.summary().records.len(), 3);
    }
}
#[test]
fn assembly_header_with_the_two_blob_sizes_exchanged() {
    // An 8.05 assembly stores 24 bytes in the first opaque blob and 16 in the
    // third; the pair survives a save at 19.10.
    for (version, revision, tail) in [("8.05", 22, 4), ("19.10", 46, 48), ("19.10", 51, 48)] {
        for include in [b"".as_slice(), b"/include/test"] {
            let delta = 1 + u32::from(include.is_empty());
            let header = block_with_blobs(revision, include, delta, 24, 16, tail);
            let body = [header.clone(), b"U\x03\0x=yz".to_vec()].concat();
            let p = parse(&doc(&file(version, &body, &root())));
            let s = p.summary();
            assert!(s.unparsed.is_empty(), "{version}");
            assert_eq!(p.source_bytes(&s.records[3].source).unwrap(), header);
            assert_eq!(s.records[4].kind, "user_options");
        }
    }
    // Both blobs long, the pair at another version, and another first size.
    for (version, header) in [
        ("8.05", block_with_blobs(22, b"", 2, 24, 24, 4)),
        ("19.10", block_with_blobs(46, b"", 2, 24, 24, 48)),
        ("14.50", block_with_blobs(39, b"", 2, 24, 16, 48)),
        ("20.90", block_with_blobs(51, b"", 2, 24, 16, 48)),
        ("8.05", block_with_blobs(22, b"", 2, 20, 16, 4)),
    ] {
        let body = [header, b"U\x03\0x=yz".to_vec()].concat();
        let p = parse(&doc(&file(version, &body, &root_for(version))));
        assert_eq!(
            p.summary().diagnostics[0].code,
            "edrawings.user_data_profile_mismatch",
            "{version}"
        );
    }
}
fn root_for(version: &str) -> Vec<u8> {
    if version == "20.90" {
        root_2090()
    } else {
        root()
    }
}
#[test]
fn all_truncations_and_false_boundaries_stop_without_resync() {
    let b = block(46, b"", 2);
    for n in 0..b.len() {
        let d = doc(&file("19.10", &b[..n], &root()));
        match d.parse_hsf_with_user_data(None, HsfMode::Partial, UserDataPolicy::EdrawingsFirstBeV2)
        {
            Ok(p) => {
                assert_eq!(p.summary().domains[1].parsed_bytes, 0);
                assert_eq!(p.summary().records.len(), 3);
            }
            Err(e) => assert!(n == 0 && e.to_string().contains("missing_terminator")),
        }
    }
    let mut wrong_stop = b.clone();
    *wrong_stop.last_mut().unwrap() = b'!';
    for mut bad in [
        wrong_stop,
        block(46, b"", 1),
        block(46, b"x", 2),
        block(52, b"", 2),
    ] {
        bad.extend(b"]U\x03\0x=yz");
        let p = parse(&doc(&file("19.10", &bad, &root())));
        assert_eq!(p.summary().domains[1].parsed_bytes, 0);
        assert_eq!(
            p.summary().diagnostics[0].code,
            "edrawings.user_data_profile_mismatch"
        );
    }
}
#[test]
fn profile_never_leaks_into_other_contexts_and_limits_remain_fatal() {
    let mut b = block(46, b"", 2);
    b.push(b'z');
    for (version, prefix) in [("19.10", vec![]), ("8.05", root()), ("18.00", root())] {
        let p = parse(&doc(&file(version, &b, &prefix)));
        assert!(p.summary().records.iter().all(|r| r.user_data.is_none()));
    }
    let raw = [b";; HSF V19.10 \n".as_slice(), &b].concat();
    assert_eq!(parse(&doc(&raw)).summary().records.len(), 0);
    let mut later = b"U\x03\0x=y".to_vec();
    later.extend(b.clone());
    assert_eq!(
        parse(&doc(&file("19.10", &later, &root())))
            .summary()
            .records
            .len(),
        4
    );
    let data = file("19.10", &b, &root());
    for limits in [
        Limits {
            max_hsf_string_bytes: 2,
            ..Default::default()
        },
        Limits {
            max_hsf_records: 3,
            ..Default::default()
        },
    ] {
        let d = read_bytes(
            &data,
            &ReadOptions {
                limits,
                ..Default::default()
            },
        )
        .unwrap();
        let e = d
            .parse_hsf_with_user_data(None, HsfMode::Partial, UserDataPolicy::EdrawingsFirstBeV2)
            .unwrap_err();
        let Error::Format(d) = e else {
            panic!("expected format diagnostic")
        };
        assert_eq!(d.classification, Status::LimitExceeded);
    }
}

#[test]
fn adjacent_handedness_authorizes_inventory_but_not_placements() {
    let header = block(46, b"", 2);
    let mut geometry = vec![b'l'];
    for f in [1f32, 2., 3., 4., 5., 6.] {
        geometry.extend(f.to_le_bytes());
    }
    for (anchor, allowed) in [
        (b"h\x00".as_slice(), true),
        (b"h\x01", true),
        (b"U\x03\0x=y", false),
        (b"h\x02", false),
    ] {
        let bytes = file(
            "19.10",
            &[header.as_slice(), anchor, &geometry, b"z"].concat(),
            &root(),
        );
        let s = doc(&bytes)
            .read_scene_with_user_data(None, HsfMode::Partial, UserDataPolicy::EdrawingsFirstBeV2)
            .unwrap();
        let summary = s.summary();
        assert_eq!(summary.status, Status::Partial);
        assert_eq!(summary.placement_status, Status::Unsupported);
        assert_eq!(summary.opaque_user_data.len(), usize::from(allowed));
        assert!(summary.instances.is_empty() && summary.primitive_instances.is_empty());
        if allowed {
            assert_eq!(summary.processed_records, summary.hsf.records.len() as u64);
            assert_eq!(summary.primitives.len(), 1);
            assert_eq!(
                s.primitive_points(&summary.primitives[0].id).unwrap(),
                &[[1., 2., 3.], [4., 5., 6.]]
            );
            assert_eq!(
                s.source_bytes(&summary.opaque_user_data[0].source).unwrap(),
                header
            );
        } else {
            assert_eq!(summary.processed_records, 3);
            assert!(summary.primitives.is_empty());
        }
    }
}
#[test]
fn creo_marker_size_after_the_header_authorizes_inventory() {
    // The Creo 11 publisher follows the header with a marker size (`+`) where
    // SOLIDWORKS writes handedness or a view; other writers' `+` does not count.
    let mut geometry = b"l\0".to_vec();
    for f in [1f32, 2., 3., 4., 5., 6.] {
        geometry.extend(f.to_le_bytes());
    }
    let size = [b"+".as_slice(), &1f32.to_le_bytes()].concat();
    for (version, header, allowed) in [
        ("21.15", block_with_blob_2(51, b"", 2, 16), true),
        ("20.90", block(51, b"", 2), false),
    ] {
        let bytes = file(
            version,
            &[header.as_slice(), &size, &geometry, b"z"].concat(),
            &root_2090(),
        );
        let s = doc(&bytes)
            .read_scene_with_user_data(None, HsfMode::Partial, UserDataPolicy::EdrawingsFirstBeV2)
            .unwrap();
        let summary = s.summary();
        assert_eq!(summary.placement_status, Status::Unsupported);
        assert_eq!(summary.opaque_user_data.len(), usize::from(allowed));
        if allowed {
            assert_eq!(summary.processed_records, summary.hsf.records.len() as u64);
            assert_eq!(
                s.primitive_points(&summary.primitives[0].id).unwrap(),
                &[[1., 2., 3.], [4., 5., 6.]]
            );
        } else {
            assert_eq!(summary.processed_records, 3);
            assert!(summary.primitives.is_empty());
        }
    }
}

#[test]
fn publisher_and_reader_headers_keep_the_fields() {
    // The DXF/DWG reader's 18.00 drawings at revision 43, the CATIA V5
    // publisher's 19.00 (45), and PTC's publishers with a 16-byte second blob:
    // Creo 10 at 21.00 (50) and Pro/ENGINEER Wildfire 4 at 19.10 (48).
    for (version, revision, blob_2, prefix) in [
        ("18.00", 43, 24, root()),
        ("19.00", 45, 24, root()),
        ("21.00", 50, 16, root_2090()),
        ("19.10", 48, 16, root()),
    ] {
        for include in [b"".as_slice(), b"/include/test"] {
            let delta = 1 + u32::from(include.is_empty());
            let header = block_with_blob_2(revision, include, delta, blob_2);
            let body = [header.clone(), b"U\x03\0x=yz".to_vec()].concat();
            let p = parse(&doc(&file(version, &body, &prefix)));
            let s = p.summary();
            assert!(s.unparsed.is_empty(), "{version}/{revision}");
            let r = &s.records[3];
            assert_eq!(p.source_bytes(&r.source).unwrap(), header);
            assert_eq!(
                r.user_data.as_ref().unwrap().profile,
                format!("edrawings-first-be-v2-hsf-{version}-revision-{revision}")
            );
            assert_eq!(s.records[4].kind, "user_options");
        }
    }
    // Other revisions, the SOLIDWORKS width under 21.00 and unobserved widths
    // stay unverified.
    for (version, header, prefix) in [
        ("18.00", block(42, b"", 2), root()),
        ("19.00", block(46, b"", 2), root()),
        ("21.00", block_with_blob_2(51, b"", 2, 16), root_2090()),
        ("21.00", block(50, b"", 2), root_2090()),
        ("19.10", block_with_blob_2(48, b"", 2, 20), root()),
    ] {
        let body = [header, b"U\x03\0x=yz".to_vec()].concat();
        let p = parse(&doc(&file(version, &body, &prefix)));
        assert_eq!(
            p.summary().diagnostics[0].code,
            "edrawings.user_data_profile_mismatch",
            "{version}"
        );
    }
}
#[test]
fn publisher_records_after_the_header_authorize_inventory() {
    // The CATIA V5 (19.00) and Creo Elements/Direct (19.10) publishers open a
    // root segment right after the header; Creo 10 (21.00) writes a marker
    // size there, like Creo 11. Elsewhere neither counts.
    let line = |precision: bool| {
        let mut b = vec![b'l'];
        if precision {
            b.push(0);
        }
        for f in [1f32, 2., 3., 4., 5., 6.] {
            b.extend(f.to_le_bytes());
        }
        b
    };
    let segment = |precision| [b"(\x01a".as_slice(), &line(precision), b")"].concat();
    let size = |precision| [b"+".as_slice(), &1f32.to_le_bytes(), &line(precision)].concat();
    for (version, header, prefix, records, allowed) in [
        ("19.00", block(45, b"", 2), root(), segment(false), true),
        ("19.10", block(45, b"", 2), root(), segment(false), true),
        ("18.00", block(44, b"", 2), root(), segment(false), false),
        (
            "20.90",
            block(51, b"", 2),
            root_2090(),
            segment(true),
            false,
        ),
        (
            "21.00",
            block_with_blob_2(50, b"", 2, 16),
            root_2090(),
            size(true),
            true,
        ),
        ("19.10", block(45, b"", 2), root(), size(false), false),
    ] {
        let bytes = file(
            version,
            &[header.as_slice(), &records, b"z"].concat(),
            &prefix,
        );
        let s = doc(&bytes)
            .read_scene_with_user_data(None, HsfMode::Partial, UserDataPolicy::EdrawingsFirstBeV2)
            .unwrap();
        let summary = s.summary();
        assert_eq!(summary.placement_status, Status::Unsupported);
        assert_eq!(
            summary.opaque_user_data.len(),
            usize::from(allowed),
            "{version}"
        );
        if allowed {
            assert_eq!(summary.processed_records, summary.hsf.records.len() as u64);
            assert_eq!(
                s.primitive_points(&summary.primitives[0].id).unwrap(),
                &[[1., 2., 3.], [4., 5., 6.]]
            );
        } else {
            assert_eq!(summary.processed_records, 3);
            assert!(summary.primitives.is_empty());
        }
    }
}

#[test]
fn callback_after_an_8_05_header_authorizes_inventory() {
    // An 8.05 assembly sets its callbacks (opcode 7: a 16-bit length and the
    // settings string) right after the header. Elsewhere the record does not
    // count.
    let callback = b"\x07\x03\0a=b";
    let mut line = vec![b'l'];
    for f in [1f32, 2., 3., 4., 5., 6.] {
        line.extend(f.to_le_bytes());
    }
    for (version, header, allowed) in [
        ("8.05", block(22, b"", 2), true),
        ("8.05", block_with_blobs(22, b"", 2, 24, 16, 4), true),
        ("10.02", block(26, b"", 2), false),
        ("14.50", block(39, b"", 2), false),
        ("19.10", block(46, b"", 2), false),
    ] {
        let bytes = file(
            version,
            &[header.as_slice(), callback, &line, b"z"].concat(),
            &root(),
        );
        let s = doc(&bytes)
            .read_scene_with_user_data(None, HsfMode::Partial, UserDataPolicy::EdrawingsFirstBeV2)
            .unwrap();
        let summary = s.summary();
        assert_eq!(summary.placement_status, Status::Unsupported);
        assert_eq!(
            summary.opaque_user_data.len(),
            usize::from(allowed),
            "{version}"
        );
        if allowed {
            assert_eq!(summary.processed_records, summary.hsf.records.len() as u64);
            assert_eq!(
                s.primitive_points(&summary.primitives[0].id).unwrap(),
                &[[1., 2., 3.], [4., 5., 6.]]
            );
        } else {
            assert_eq!(summary.processed_records, 3);
            assert!(summary.primitives.is_empty());
        }
    }
}
#[test]
fn terminal_envelopes_between_8_05_and_14_50() {
    // Eight zero bytes up to revision 26 (10.02), twelve from 33 (12.00). The
    // envelope follows a root-level Pause (opcode 1).
    let mut line = vec![b'l'];
    for f in [1f32, 2., 3., 4., 5., 6.] {
        line.extend(f.to_le_bytes());
    }
    let segment = [b"(\x01a".as_slice(), &line, b")\x01"].concat();
    for (version, revision, zeros) in [("10.02", 26, 8), ("12.00", 33, 12), ("13.05", 35, 12)] {
        for (count, closed) in [(zeros, true), (20 - zeros, false)] {
            let bytes = file(
                version,
                &[
                    block(revision, b"", 2).as_slice(),
                    b"h\0",
                    &segment,
                    &terminal(revision, count),
                    b"z",
                ]
                .concat(),
                &root(),
            );
            let p = doc(&bytes)
                .parse_hsf_with_user_data(
                    None,
                    HsfMode::Partial,
                    UserDataPolicy::EdrawingsBeEnvelopeV1,
                )
                .unwrap();
            let s = p.summary();
            assert_eq!(s.unparsed.is_empty(), closed, "{version}/{count}");
            if closed {
                let last = s.records[s.records.len() - 3].user_data.as_ref().unwrap();
                assert_eq!(
                    last.profile,
                    format!("edrawings-terminal-be-v1-hsf-{version}-revision-{revision}")
                );
            }
        }
        // The envelope must carry the revision of the first header.
        let bytes = file(
            version,
            &[
                block(revision, b"", 2).as_slice(),
                b"h\0",
                &segment,
                &terminal(revision + 1, zeros),
                b"z",
            ]
            .concat(),
            &root(),
        );
        let p = doc(&bytes)
            .parse_hsf_with_user_data(
                None,
                HsfMode::Partial,
                UserDataPolicy::EdrawingsBeEnvelopeV1,
            )
            .unwrap();
        assert!(!p.summary().unparsed.is_empty(), "{version}");
    }
}

/// The header of the 7.00 writers ends with its revision string, and its
/// declared length is the whole payload.
fn short_block(revision: u32, include: &[u8], delta: i32) -> Vec<u8> {
    fn blob(out: &mut Vec<u8>, b: &[u8]) {
        out.push(b.len() as u8);
        out.extend(b);
    }
    let mut p = vec![0xbe];
    for s in [b"]h\0".as_slice(), b"writer", b"", b""] {
        blob(&mut p, s);
    }
    p.push(1);
    p.extend([0; 64]);
    p.extend(revision.to_le_bytes());
    p.push(0);
    p.extend([b']'; 16]);
    blob(&mut p, include);
    blob(&mut p, &[0; 16]);
    blob(&mut p, &[0; 16]);
    blob(&mut p, b"config");
    p.extend([1, 0]);
    blob(&mut p, format!("{revision};").as_bytes());
    let mut out = vec![b'['];
    out.extend((p.len() as i32 - delta).to_le_bytes());
    out.extend(p);
    out.push(b']');
    out
}
fn terminal(revision: u32, zeros: usize) -> Vec<u8> {
    let mut out = vec![b'['];
    out.extend(9u32.to_le_bytes());
    out.push(0xbe);
    out.extend(revision.to_le_bytes());
    out.extend(vec![0; zeros]);
    out.push(b']');
    out
}
#[test]
fn seven_zero_header_ends_with_its_revision_string() {
    let include = b"/include library/model_1_include";
    let header = short_block(17, include, 0);
    let body = [header.as_slice(), b"U\x03\0x=yz"].concat();
    let d = doc(&file("7.00", &body, &root()));
    let p = parse(&d);
    let s = p.summary();
    assert_eq!(s.stages.hsf_syntax, Status::Partial);
    assert!(s.unparsed.is_empty());
    assert_eq!(s.diagnostics.len(), 1);
    assert_eq!(s.diagnostics[0].code, "hsf.experimental_user_data");
    let r = &s.records[3];
    assert_eq!(p.source_bytes(&r.source).unwrap(), header);
    let u = r.user_data.as_ref().unwrap();
    assert_eq!(u.profile, "edrawings-first-be-v2-hsf-7.00-revision-17");
    assert_eq!(u.computed_payload_length, u.declared_length);
    let labels: Vec<_> = u.fields.iter().map(|f| f.label.as_str()).collect();
    assert_eq!(labels.last(), Some(&"stop"));
    assert!(labels.contains(&"revision_string_candidate"));
    for absent in ["opaque_flag", "opaque_blob_2", "revision_tail"] {
        assert!(!labels.contains(&absent), "{absent}");
    }
    let mut at = 0;
    for f in &u.fields {
        assert_eq!(f.source.offset, at);
        at += f.source.length;
    }
    assert_eq!(at, header.len() as u64);
    assert_eq!(s.records[4].kind, "user_options");
    // The later layouts' accounting, their fields and other revisions do not fit.
    for bytes in [
        short_block(17, include, 1),
        short_block(17, include, -1),
        short_block(16, include, 0),
        short_block(22, include, 0),
        block(17, include, 1),
    ] {
        let body = [bytes.as_slice(), b"U\x03\0x=yz"].concat();
        let p = parse(&doc(&file("7.00", &body, &root())));
        assert_eq!(
            p.summary().diagnostics[0].code,
            "edrawings.user_data_profile_mismatch"
        );
        assert_eq!(p.summary().records.len(), 3);
    }
    // With an empty include path the declared length is one byte short.
    let empty = short_block(17, b"", 1);
    let p = parse(&doc(&file(
        "7.00",
        &[empty.as_slice(), b"U\x03\0x=yz"].concat(),
        &root(),
    )));
    let s = p.summary();
    assert!(s.unparsed.is_empty());
    assert_eq!(p.source_bytes(&s.records[3].source).unwrap(), empty);
    assert_eq!(s.records[4].kind, "user_options");
    for bytes in [short_block(17, b"", 0), short_block(17, b"", 2)] {
        let p = parse(&doc(&file(
            "7.00",
            &[bytes.as_slice(), b"U\x03\0x=yz"].concat(),
            &root(),
        )));
        assert_eq!(
            p.summary().diagnostics[0].code,
            "edrawings.user_data_profile_mismatch"
        );
    }
    // The short header belongs to 7.00 only.
    let p = parse(&doc(&file("8.05", &body, &root())));
    assert_eq!(
        p.summary().diagnostics[0].code,
        "edrawings.user_data_profile_mismatch"
    );
    for end in 1..header.len() {
        let p = parse(&doc(&file("7.00", &header[..end], &root())));
        assert_eq!(p.summary().records.len(), 3, "end={end}");
    }
}
#[test]
fn seven_zero_root_segment_and_terminal_envelope_authorize_inventory() {
    let mut line = vec![b'l'];
    for f in [1f32, 2., 3., 4., 5., 6.] {
        line.extend(f.to_le_bytes());
    }
    let header = short_block(17, b"/include library/model_1_include", 0);
    let segment = [b"(\x01a".as_slice(), &line, b")"].concat();
    let bytes = file(
        "7.00",
        &[header.as_slice(), &segment, &terminal(17, 8), b"z"].concat(),
        &root(),
    );
    let d = doc(&bytes);
    let p = d
        .parse_hsf_with_user_data(
            None,
            HsfMode::Partial,
            UserDataPolicy::EdrawingsBeEnvelopeV1,
        )
        .unwrap();
    let s = p.summary();
    assert!(s.unparsed.is_empty());
    let last = s.records[s.records.len() - 3].user_data.as_ref().unwrap();
    assert_eq!(
        last.profile,
        "edrawings-terminal-be-v1-hsf-7.00-revision-17"
    );
    let scene = d
        .read_scene_with_user_data(
            None,
            HsfMode::Partial,
            UserDataPolicy::EdrawingsBeEnvelopeV1,
        )
        .unwrap();
    let summary = scene.summary();
    assert_eq!(summary.placement_status, Status::Unsupported);
    assert_eq!(summary.opaque_user_data.len(), 2);
    assert_eq!(summary.processed_records, summary.hsf.records.len() as u64);
    assert_eq!(
        scene.primitive_points(&summary.primitives[0].id).unwrap(),
        &[[1., 2., 3.], [4., 5., 6.]]
    );
    // The later envelope's twelve zero bytes do not close a 7.00 stream.
    let bytes = file(
        "7.00",
        &[header.as_slice(), &segment, &terminal(17, 12), b"z"].concat(),
        &root(),
    );
    let p = doc(&bytes)
        .parse_hsf_with_user_data(
            None,
            HsfMode::Partial,
            UserDataPolicy::EdrawingsBeEnvelopeV1,
        )
        .unwrap();
    assert!(!p.summary().unparsed.is_empty());
}

/// A later header whose first flag, fourth opaque word and include path are
/// chosen, with the declared length `delta` short of the payload.
fn block_with_flag_and_word(flag: u8, fourth_word: u32, path: &[u8], delta: u32) -> Vec<u8> {
    fn blob(out: &mut Vec<u8>, b: &[u8]) {
        out.push(b.len() as u8);
        out.extend(b);
    }
    let mut p = vec![0xbe];
    for s in [b"<none>".as_slice(), b"writer", b"<none>", b"<none>"] {
        blob(&mut p, s);
    }
    p.push(flag);
    p.extend([0; 64]);
    p.extend(45u32.to_le_bytes());
    p.push(0);
    p.extend([0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0]);
    p.extend(fourth_word.to_le_bytes());
    blob(&mut p, path);
    blob(&mut p, &[0; 16]);
    blob(&mut p, &[0; 16]);
    blob(&mut p, b"<none>");
    p.extend([0, 0]);
    blob(&mut p, b"<none>45;");
    p.push(0);
    blob(&mut p, &[b']'; 24]);
    p.extend([0; 48]);
    let mut out = vec![b'['];
    out.extend((p.len() as u32 - delta).to_le_bytes());
    out.extend(p);
    out.push(b']');
    out
}
#[test]
fn flagged_header_with_a_stored_path_may_fall_three_bytes_shorter() {
    const PATH: &[u8] = b"/include library/model_1_include";
    let accepted = |header: Vec<u8>| {
        let body = [header, b"U\x03\0x=yz".to_vec()].concat();
        let p = parse(&doc(&file("19.10", &body, &root())));
        let s = p.summary();
        s.records.get(3).is_some_and(|r| r.user_data.is_some())
            && s.records.get(4).is_some_and(|r| r.kind == "user_options")
    };
    // The usual one byte, or two without a path, whatever the flag and the
    // fourth word hold.
    for (flag, word) in [(0, 0), (1, 0), (0, 3), (1, 3)] {
        assert!(accepted(block_with_flag_and_word(flag, word, PATH, 1)));
        assert!(accepted(block_with_flag_and_word(flag, word, b"", 2)));
    }
    // Three bytes on top of the one, with the flag and the path only. The
    // fourth word has no part in it.
    for word in [0, 2, 3] {
        let header = block_with_flag_and_word(1, word, PATH, 4);
        let body = [header.as_slice(), b"U\x03\0x=yz"].concat();
        let p = parse(&doc(&file("19.10", &body, &root())));
        let s = p.summary();
        let u = s.records[3].user_data.as_ref().unwrap();
        assert_eq!(u.computed_payload_length - u.declared_length, 4);
        assert_eq!(p.source_bytes(&s.records[3].source).unwrap(), header);
        assert_eq!(s.records[4].kind, "user_options");
    }
    for (flag, word, path, delta) in [
        (0, 0, PATH, 4),
        (0, 3, PATH, 4),
        (1, 0, PATH, 2),
        (1, 0, PATH, 3),
        (1, 3, PATH, 5),
        (1, 3, PATH, 0),
        (1, 0, b"".as_slice(), 4),
        (1, 0, b"".as_slice(), 5),
        (0, 0, b"".as_slice(), 5),
    ] {
        assert!(
            !accepted(block_with_flag_and_word(flag, word, path, delta)),
            "{flag} {word} {} {delta}",
            path.len()
        );
    }
}

fn block_with_revision_string(revision: u32, text: &[u8]) -> Vec<u8> {
    fn blob(out: &mut Vec<u8>, b: &[u8]) {
        out.push(b.len() as u8);
        out.extend(b);
    }
    let mut p = vec![0xbe];
    for s in [
        b"2018-01.00".as_slice(),
        b"SWeModels-26.0.1.0001-2017284",
        b"",
        b"",
    ] {
        blob(&mut p, s);
    }
    p.push(0);
    p.extend([0; 64]);
    p.extend(revision.to_le_bytes());
    p.push(1);
    p.extend([0; 16]);
    blob(&mut p, b"");
    blob(&mut p, &[0; 16]);
    blob(&mut p, &[0; 16]);
    blob(&mut p, b"Config-12");
    p.extend([1, 0]);
    blob(&mut p, text);
    p.push(0);
    blob(&mut p, &[0; 24]);
    p.extend([0; 48]);
    let mut out = vec![b'['];
    out.extend((p.len() as u32 - 2).to_le_bytes());
    out.extend(p);
    out.push(b']');
    out
}
#[test]
fn revision_history_strings_must_end_with_the_current_revision() {
    for (text, ok) in [
        (b"51;".as_slice(), true),
        (b"<none>51;", true),
        (b"47;51;", true),
        (b"15;17;51;", true),
        (b"51;47;", false),
        (b"47;", false),
        (b"51", false),
        (b";51;", false),
        (b"<none>", false),
        (b"51;;", false),
    ] {
        let body = [block_with_revision_string(51, text), b"z".to_vec()].concat();
        let d = doc(&file("19.10", &body, &root()));
        let p = parse(&d);
        let s = p.summary();
        let accepted = s.records.len() > 3 && s.records[3].user_data.is_some();
        assert_eq!(accepted, ok, "{text:?}");
        if !ok {
            assert!(
                s.diagnostics
                    .iter()
                    .any(|d| d.code == "edrawings.user_data_profile_mismatch")
            );
        }
    }
}
