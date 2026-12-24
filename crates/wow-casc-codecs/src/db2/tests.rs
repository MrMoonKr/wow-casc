use super::*;
use serde_json::{Value, json};

const DBD: &str = "COLUMNS\nstring Name\nint ID\nint Score\nint Flags\nint Parent\n\nLAYOUT ABCD1234\nName\n$id$ID<32>\nScore<16>\nFlags<32>[3]\n$noninline,relation$Parent<32>\n";

fn set32(b: &mut [u8], at: usize, n: u32) {
    b[at..at + 4].copy_from_slice(&n.to_le_bytes());
}
fn set16(b: &mut [u8], at: usize, n: u16) {
    b[at..at + 2].copy_from_slice(&n.to_le_bytes());
}

fn normal(wdc5: bool) -> Vec<u8> {
    let base = if wdc5 { 136 } else { 4 };
    let section = base + 68;
    let structures = section + 40;
    let info = structures + 16;
    let common = info + 96;
    let data = common + 8;
    let strings = b"alpha\0beta\0";
    let mut b = vec![0; data + 40 + strings.len() + 8 + 28];
    b[..4].copy_from_slice(if wdc5 { b"WDC5" } else { b"WDC4" });
    if wdc5 {
        set32(&mut b, 4, 5);
    }
    for (delta, value) in [
        (0, 3),
        (4, 4),
        (8, 20),
        (12, strings.len() as u32),
        (20, 0xabcd1234),
        (32, 1),
        (40, 4),
        (52, 96),
        (56, 8),
        (64, 1),
    ] {
        set32(&mut b, base + delta, value);
    }
    set16(&mut b, base + 38, 1);
    for (delta, value) in [
        (8, data as u32),
        (12, 2),
        (16, strings.len() as u32),
        (28, 28),
        (36, 1),
    ] {
        set32(&mut b, section + delta, value);
    }
    for (i, (offset, width, kind, extra, default)) in [
        (0, 32, 0, 0, 0),
        (32, 32, 0, 0, 0),
        (0, 32, 2, 8, 5),
        (64, 96, 0, 0, 0),
    ]
    .into_iter()
    .enumerate()
    {
        let at = info + i * 24;
        set16(&mut b, at, offset);
        set16(&mut b, at + 2, width);
        set32(&mut b, at + 4, extra);
        set32(&mut b, at + 8, kind);
        set32(&mut b, at + 12, default);
    }
    set32(&mut b, common, 1);
    set32(&mut b, common + 4, 0xfffe);
    for (i, (id, name_offset)) in [(1, 40), (2, 26)].into_iter().enumerate() {
        set32(&mut b, data + i * 20, name_offset);
        set32(&mut b, data + i * 20 + 4, id);
        for j in 0..3 {
            set32(&mut b, data + i * 20 + 8 + j * 4, (i * 10 + j) as u32);
        }
    }
    b[data + 40..data + 40 + strings.len()].copy_from_slice(strings);
    let copy = data + 40 + strings.len();
    set32(&mut b, copy, 3);
    set32(&mut b, copy + 4, 1);
    let relation = copy + 8;
    set32(&mut b, relation, 2);
    set32(&mut b, relation + 12, 99);
    set32(&mut b, relation + 16, 0);
    set32(&mut b, relation + 20, 77);
    set32(&mut b, relation + 24, 1);
    b
}

fn decode(b: &[u8], filters: &[&str], limit: Option<usize>) -> crate::Result<Value> {
    let h = binary::Header::parse(b)?;
    let schema = schema::select_schema(DBD, None, h.layout)
        .ok_or_else(|| binary::invalid("synthetic layout unavailable"))?;
    let options = Db2DecodeOptions {
        table_name: "Synthetic".into(),
        offline: true,
        filter: filters.iter().map(|s| s.to_string()).collect(),
        limit,
        ..Default::default()
    };
    records::decode(b, &options, &h, &schema.fields)
}

#[test]
fn wdc4_and_wdc5_named_arrays_common_relations_and_copies() {
    for wdc5 in [false, true] {
        let v = decode(&normal(wdc5), &[], None).unwrap();
        assert_eq!(v["readableRecords"], 3);
        assert_eq!(v["incomplete"], false);
        assert_eq!(v["rows"][0]["Name"], "alpha");
        assert_eq!(v["rows"][0]["Score"], -2);
        assert_eq!(v["rows"][1]["Score"], 5);
        assert_eq!(v["rows"][0]["Flags"], json!([0, 1, 2]));
        assert_eq!(v["rows"][1]["Flags"], json!([10, 11, 12]));
        assert_eq!(v["rows"][2]["ID"], 3);
        assert_eq!(v["rows"][2]["Parent"], 99);
    }
}

#[test]
fn complete_json_response_preserves_rows_metadata_and_order() {
    let expected = json!({
        "table": "Synthetic", "format": "WDC5", "layoutHash": "ABCD1234",
        "locale": null, "localeMask": 1, "declaredRecords": 3,
        "readableRecords": 3, "matchedRecords": 3, "returnedRecords": 3,
        "incomplete": false, "warnings": [],
        "columns": ["Name", "ID", "Score", "Flags", "Parent"],
        "rows": [
            {"Name":"alpha", "ID":1, "Score":-2, "Flags":[0,1,2], "Parent":99},
            {"Name":"beta", "ID":2, "Score":5, "Flags":[10,11,12], "Parent":77},
            {"Name":"alpha", "ID":3, "Score":-2, "Flags":[0,1,2], "Parent":99}
        ]
    });
    let actual = decode(&normal(true), &[], None).unwrap();
    assert_eq!(actual, expected);
    assert_eq!(
        serde_json::to_vec(&actual).unwrap(),
        serde_json::to_vec(&expected).unwrap()
    );
}

#[test]
fn repeated_filters_are_and_then_limit_is_applied() {
    let b = normal(true);
    let v = decode(&b, &["Name=alpha", "Parent=99"], Some(1)).unwrap();
    assert_eq!(v["matchedRecords"], 2);
    assert_eq!(v["returnedRecords"], 1);
    assert_eq!(
        decode(&b, &["Name=alpha", "Parent=77"], None).unwrap()["matchedRecords"],
        0
    );
    assert_eq!(decode(&b, &[], Some(0)).unwrap()["returnedRecords"], 0);
    assert!(decode(&b, &["oops"], None).is_err());
    assert!(decode(&b, &["Unknown=1"], None).is_err());
}

#[test]
fn incomplete_section_is_explicit_and_never_returns_fabricated_rows() {
    let mut b = normal(true);
    b.truncate(b.len() - 1);
    let v = decode(&b, &[], None).unwrap();
    assert_eq!(v["incomplete"], true);
    assert_eq!(v["readableRecords"], 0);
    assert!(!v["warnings"].as_array().unwrap().is_empty());
}

#[test]
fn every_prefix_and_mutated_header_avoids_panics() {
    let b = normal(true);
    for len in 0..b.len() {
        let _ = decode(&b[..len], &[], None);
    }
    for at in 136..b.len() {
        for value in [0, 0x7f, 0xff] {
            let mut mutated = b.clone();
            mutated[at] = value;
            let _ = decode(&mutated, &[], None);
        }
    }
}

#[test]
fn bit_reader_supports_unaligned_64_bit_values() {
    assert_eq!(binary::bits(&[255; 9], 7, 64).unwrap(), u64::MAX);
    assert!(binary::bits(&[255; 8], 7, 64).is_err());
    assert!(binary::bits(&[0; 9], 0, 65).is_err());
}

#[test]
fn sparse_strings_arrays_ids_and_relationship_order() {
    for flags in [1, 3] {
        let data = 204 + 40 + 16;
        let mut record = "汉\0".as_bytes().to_vec();
        record.extend_from_slice(&42u32.to_le_bytes());
        record.extend_from_slice(&(-2i16).to_le_bytes());
        for n in [7u32, 8, 9] {
            record.extend_from_slice(&n.to_le_bytes());
        }
        let end = data + record.len();
        let mut b = vec![0; end + 6 + 4 + 20];
        b[..4].copy_from_slice(b"WDC5");
        set32(&mut b, 4, 5);
        for (offset, value) in [
            (136, 1),
            (140, 4),
            (144, record.len() as u32),
            (156, 0xabcd1234),
            (200, 1),
            (212, data as u32),
            (216, 1),
            (224, end as u32),
            (232, 20),
            (236, 1),
        ] {
            set32(&mut b, offset, value);
        }
        set16(&mut b, 172, flags);
        set16(&mut b, 174, 1);
        set16(&mut b, 244 + 8, 16);
        b[data..end].copy_from_slice(&record);
        set32(&mut b, end, data as u32);
        set16(&mut b, end + 4, record.len() as u16);
        let relation = if flags == 3 { end + 10 } else { end + 6 };
        let ids = if flags == 3 { end + 6 } else { end + 26 };
        set32(&mut b, ids, 42);
        set32(&mut b, relation, 1);
        set32(&mut b, relation + 12, 99);
        let v = decode(&b, &[], None).unwrap();
        assert_eq!(v["rows"][0]["Name"], "汉");
        assert_eq!(v["rows"][0]["ID"], 42);
        assert_eq!(v["rows"][0]["Score"], -2);
        assert_eq!(v["rows"][0]["Flags"], json!([7, 8, 9]));
        assert_eq!(v["rows"][0]["Parent"], 99);
    }
}

#[test]
fn indexed_signed_and_indexed_array_storage() {
    let dbd = "COLUMNS\nint ID\nint A\nint B\nint C\nint D\n\nLAYOUT ABCD1234\n$noninline,id$ID<32>\nA<16>\nB<16>\nC<32>\nD<32>[3]\n";
    let info = 204 + 40 + 16;
    let pallet = info + 96;
    let data = pallet + 32;
    let mut b = vec![0; data + 2 + 4];
    b[..4].copy_from_slice(b"WDC5");
    set32(&mut b, 4, 5);
    for (offset, value) in [
        (136, 1),
        (140, 4),
        (144, 2),
        (156, 0xabcd1234),
        (188, 96),
        (196, 32),
        (200, 1),
        (212, data as u32),
        (216, 1),
        (228, 4),
    ] {
        set32(&mut b, offset, value);
    }
    for (i, (offset, width, kind, extra, count)) in [
        (0, 5, 1, 0, 0),
        (5, 5, 5, 0, 0),
        (10, 2, 3, 8, 0),
        (12, 1, 4, 24, 3),
    ]
    .into_iter()
    .enumerate()
    {
        let at = info + i * 24;
        set16(&mut b, at, offset);
        set16(&mut b, at + 2, width);
        set32(&mut b, at + 4, extra);
        set32(&mut b, at + 8, kind);
        set32(&mut b, at + 20, count);
    }
    for (i, n) in [10, 20, 0, 1, 2, 10, 11, 12].into_iter().enumerate() {
        set32(&mut b, pallet + i * 4, n);
    }
    set16(&mut b, data, 31 | (31 << 5) | (1 << 10) | (1 << 12));
    set32(&mut b, data + 2, 42);
    let h = binary::Header::parse(&b).unwrap();
    let selected = schema::select_schema(dbd, None, h.layout).unwrap();
    let v = records::decode(&b, &Db2DecodeOptions::default(), &h, &selected.fields).unwrap();
    assert_eq!(
        v["rows"][0],
        json!({"ID":42,"A":31,"B":-1,"C":20,"D":[10,11,12]})
    );
    let raw = decode_db2(
        &b,
        &Db2DecodeOptions {
            offline: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(
        raw["rows"][0],
        json!({"ID":42,"field_0":31,"field_1":-1,"field_2":20,"field_3":[10,11,12]})
    );
    assert_eq!(raw["schemaAvailable"], false);
}

#[test]
fn copy_destinations_cannot_overwrite_existing_records() {
    let mut b = normal(true);
    let data = binary::u32_at(&b, 212).unwrap() as usize;
    set32(&mut b, data + 40 + b"alpha\0beta\0".len(), 1);
    assert!(
        decode(&b, &[], None)
            .unwrap_err()
            .to_string()
            .contains("duplicate copy destination")
    );
}

#[test]
fn copied_strings_are_charged_before_cloning() {
    let original = normal(true);
    let data = binary::u32_at(&original, 212).unwrap() as usize;
    let text_len = 1024 * 1024;
    let mut b = original[..data + 20].to_vec();
    set32(&mut b, 136, 66);
    set32(&mut b, 216, 1);
    set32(&mut b, 220, (text_len + 1) as u32);
    set32(&mut b, 232, 0);
    set32(&mut b, 240, 65);
    set32(&mut b, data, 20);
    b.resize(b.len() + text_len, b'a');
    b.push(0);
    for destination in 2u32..=66 {
        b.extend_from_slice(&destination.to_le_bytes());
        b.extend_from_slice(&1u32.to_le_bytes());
    }
    let error = decode(&b, &[], Some(1)).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("decoded output exceeds safety limit")
    );
}

#[test]
fn generic_offline_fallback_keeps_raw_fields_and_row_completeness_separate() {
    for wdc5 in [false, true] {
        let options = Db2DecodeOptions {
            offline: true,
            ..Default::default()
        };
        let mut b = normal(wdc5);
        let value = decode_db2(&b, &options).unwrap();
        assert_eq!(value["schemaSource"], "generic");
        assert_eq!(value["schemaAvailable"], false);
        assert_eq!(value["incomplete"], false);
        assert_eq!(value["readableRecords"], 3);
        assert_eq!(value["fieldStorage"][3]["bitWidth"], 96);
        assert_eq!(
            value["rows"][0],
            json!({"ID":1,"field_0":40,"field_1":1,"field_2":65534,"field_3":[0,1,2],"relation_id":99})
        );
        assert_eq!(value["rows"][2]["field_1"], 3);
        assert_eq!(value["warnings"].as_array().unwrap().len(), 1);
        b.pop();
        let partial = decode_db2(&b, &options).unwrap();
        assert_eq!(partial["incomplete"], true);
        assert_eq!(partial["readableRecords"], 0);
        assert_eq!(partial["warnings"].as_array().unwrap().len(), 2);
    }
}

#[test]
fn generic_fallback_filters_and_limit_and_invalid_names() {
    let mut options = Db2DecodeOptions {
        offline: true,
        filter: vec!["field_2=65534".into(), "relation_id=99".into()],
        limit: Some(1),
        ..Default::default()
    };
    let b = normal(true);
    let value = decode_db2(&b, &options).unwrap();
    assert_eq!(value["matchedRecords"], 2);
    assert_eq!(value["returnedRecords"], 1);
    options.filter = vec!["Missing=1".into()];
    assert!(decode_db2(&b, &options).is_err());
    options.filter = vec!["badfilter".into()];
    assert!(decode_db2(&b, &options).is_err());
    options.filter.clear();
    options.table_name = "../Map".into();
    assert!(
        decode_db2(&b, &options)
            .unwrap_err()
            .to_string()
            .contains("invalid table name")
    );
}

#[test]
fn generic_fallback_rejects_sparse_and_malformed_storage() {
    let options = Db2DecodeOptions {
        offline: true,
        ..Default::default()
    };
    let mut b = normal(true);
    set16(&mut b, 172, 1);
    assert!(
        decode_db2(&b, &options)
            .unwrap_err()
            .to_string()
            .contains("sparse records require DBD")
    );
    set16(&mut b, 172, 0);
    let info = binary::Header::parse(&b).unwrap().info_offset;
    set32(&mut b, info + 8, 6);
    assert!(decode_db2(&b, &options).is_err());
    set32(&mut b, info + 8, 0);
    set16(&mut b, info + 2, 65);
    assert!(decode_db2(&b, &options).is_err());
    for len in 0..b.len() {
        let _ = decode_db2(&b[..len], &options);
    }
}

#[test]
fn offline_cache_miss_falls_back_but_cache_hit_keeps_named_fields() {
    let base = std::env::var_os("WOW_CASC_TEST_SCRATCH")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let cache = base.join(format!("generic-cache-test-{}-{nonce}", std::process::id()));
    std::fs::create_dir_all(&cache).unwrap();
    let options = Db2DecodeOptions {
        table_name: "Synthetic".into(),
        offline: true,
        dbd_cache_dir: Some(cache.clone()),
        ..Default::default()
    };
    let b = normal(true);
    let generic = decode_db2(&b, &options).unwrap();
    assert_eq!(generic["schemaAvailable"], false);
    assert_eq!(generic["incomplete"], false);
    std::fs::write(cache.join("Synthetic.dbd"), DBD).unwrap();
    let named = decode_db2(&b, &options).unwrap();
    assert_eq!(named["schemaAvailable"], true);
    assert_eq!(named["schemaSource"], "dbd");
    assert_eq!(named["rows"][0]["Name"], "alpha");
    assert_eq!(named["incomplete"], false);
    let unnamed_online = decode_db2(&b, &Db2DecodeOptions::default()).unwrap();
    assert_eq!(unnamed_online["schemaSource"], "generic");
}
