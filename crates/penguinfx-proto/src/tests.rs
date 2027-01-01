//! Inline unit tests moved out of lib.rs.

#[cfg(test)]
mod basic {
    use crate::*;

    #[test]
    fn private_text_roundtrip_shape() {
        let p = SendParams {
            uin: 3196373166,
            text: "hi".into(),
            client_seq: 1,
            random: 0x1234,
            msg_flag: 1735000000,
        };
        let b = encode_private_text(&p);
        assert_eq!(b[0], 0x0a);
        assert!(!b.is_empty());

        let s = String::from_utf8_lossy(&b).to_string();
        assert!(s.contains("hi"));
    }
}

#[cfg(test)]
mod oidb_tests {
    use crate::*;

    #[test]
    fn wire_name_uses_enum_code() {
        assert_eq!(OidbCmd::GroupDetail.wire_name(0), "OidbSvcTrpcTcp.0x88d_0");
        assert_eq!(OidbCmd::GroupList.wire_name(2), "OidbSvcTrpcTcp.0xfe5_2");
        assert_eq!(OidbCmd::GroupName.wire_name(15), "OidbSvcTrpcTcp.0x89a_15");
    }

    #[test]
    fn group_detail_request_shape() {
        let b = encode_group_detail_request(766643594);
        assert_eq!(&b[..6], &[0x08, 0x8d, 0x11, 0x10, 0x00, 0x22]);
        let e = decode_envelope(&b).unwrap();
        assert_eq!(e.command, 0x88d);
        assert_eq!(e.sub_command, 0);
        assert!(!e.body.is_empty());
    }

    #[test]
    fn group_detail_response_parse() {
        let mut detail = Vec::new();
        string(1, "u_sQwR7rfp2yDuxkbuoo3_0Q", &mut detail);
        uint32(2, 1797135604, &mut detail);
        uint32(5, 200, &mut detail);
        uint32(6, 70, &mut detail);
        uint32(10, 0, &mut detail);
        string(15, "BreezeFlow1群呢", &mut detail);
        let mut info = Vec::new();
        tag(1, 0, &mut info);
        varint(766643594, &mut info);
        bytes(3, &detail, &mut info);
        let mut body = Vec::new();
        bytes(1, &info, &mut body);
        let env = encode_envelope(OidbCmd::GroupDetail, 0, &body);
        let e = decode_envelope(&env).unwrap();
        assert_eq!(e.error_code, 0);
        let g = decode_group_detail(&e.body).unwrap();
        assert_eq!(g.group_uin, 766643594);
        assert_eq!(g.member_count, 70);
        assert_eq!(g.max_member_count, 200);
        assert_eq!(g.name, "BreezeFlow1群呢");
    }

    #[test]
    fn group_detail_parses_last_message_time() {
        let mut detail = Vec::new();
        uint32(6, 7, &mut detail);
        uint32(22, 1234, &mut detail);
        uint32(23, 1797135604, &mut detail);
        uint32(82, 0, &mut detail);
        uint32(83, 1, &mut detail);
        let mut info = Vec::new();
        uint32(1, 766643594, &mut info);
        bytes(3, &detail, &mut info);
        let mut body = Vec::new();
        bytes(1, &info, &mut body);
        let g = decode_group_detail(&body).unwrap();
        assert_eq!(g.last_sequence, 1234);
        assert_eq!(g.last_message_time, 1797135604);
        assert_eq!(g.no_finger_open, 0);
        assert_eq!(g.no_code_finger_open, 1);
    }

    #[test]
    fn user_profile_parses_status_and_custom_status() {
        let mut custom = Vec::new();
        uint32(1, 42, &mut custom);
        string(2, "摸鱼中", &mut custom);

        let mut props = Vec::new();
        for (key, value) in [(27372u32, 0x0a00_0000u64 + 0x0b00), (27406, 0)] {
            let mut item = Vec::new();
            uint32(1, key, &mut item);
            if key == 27406 {
                bytes(2, &custom, &mut item);
                bytes(2, &item, &mut props);
            } else {
                uint64(2, value, &mut item);
                bytes(1, &item, &mut props);
            }
        }

        let mut body = Vec::new();
        string(1, "u_test", &mut body);
        uint32(3, 10001, &mut body);
        bytes(2, &props, &mut body);
        let mut env_body = Vec::new();
        bytes(1, &body, &mut env_body);

        let p = decode_user_profile(&env_body).unwrap();
        assert_eq!(p.uin, 10001);
        assert_eq!(p.custom_status_face, 42);
        assert_eq!(p.custom_status_msg, "摸鱼中");
        assert_eq!(p.status, 10);
        assert_eq!(p.ext_status, 0x0b00);
    }

    #[test]
    fn group_request_parses_names_and_trans_info() {
        let mut target = Vec::new();
        string(1, "u_target", &mut target);
        uint32(1, 20002, &mut target);
        string(2, "目标", &mut target);
        let mut group = Vec::new();
        uint32(1, 1141584193, &mut group);
        string(2, "PFX-测试群", &mut group);
        let mut req = Vec::new();
        uint64(1, 99, &mut req);
        uint32(2, 1, &mut req);
        uint32(3, 1, &mut req);
        bytes(4, &group, &mut req);
        bytes(5, &target, &mut req);
        string(9, "opaque", &mut req);
        string(10, "申请备注", &mut req);
        bytes(14, &[0xde, 0xad], &mut req);
        let mut body = Vec::new();
        bytes(1, &req, &mut body);
        uint64(2, 555, &mut body);
        uint64(3, 777, &mut body);
        let page = decode_group_request_page(&body, false);
        assert_eq!(page.cursor, 555);
        assert_eq!(page.latest_seq, 777);
        let r = &page.requests[0];
        assert_eq!(r.group_name, "PFX-测试群");
        assert_eq!(r.target.name, "目标");
        assert_eq!(r.field9, "opaque");
        assert_eq!(r.operate_trans_info, vec![0xde, 0xad]);
    }

    #[test]
    fn friend_profile_marks_hidden_fields_unknown() {
        let mut props = Vec::new();
        let mut sex = Vec::new();
        uint32(1, 20009, &mut sex);
        uint32(2, 1, &mut sex);
        bytes(1, &sex, &mut props);
        let mut nick = Vec::new();
        uint32(1, 20002, &mut nick);
        string(2, "好友甲", &mut nick);
        bytes(2, &nick, &mut props);

        let mut layer = Vec::new();
        uint32(1, 1, &mut layer);
        bytes(2, &props, &mut layer);
        let mut item = Vec::new();
        string(1, "u_friend", &mut item);
        uint32(2, 7, &mut item);
        uint32(3, 10002, &mut item);
        bytes(10001, &layer, &mut item);
        let mut body = Vec::new();
        bytes(101, &item, &mut body);

        let (friends, _, _) = decode_friend_list(&body);
        let f = &friends[0];
        assert_eq!(f.nickname, "好友甲");
        assert_eq!(f.sex, 1);
        assert!(f.sex_known);
        assert!(!f.age_known);
        assert!(!f.level_known);
    }

    #[test]
    fn member_list_page_parses_top_level_and_extra_fields() {
        let mut level = Vec::new();
        uint32(2, 3, &mut level);
        bytes(1, &[1, 2, 3], &mut level); // packed level infos

        let mut card = Vec::new();
        let mut part1 = Vec::new();
        string(2, "测试", &mut part1);
        bytes(1, &part1, &mut card);
        let mut part2 = Vec::new();
        bytes(1, &[0xff], &mut part2);
        string(2, "不应出现", &mut part2);
        bytes(1, &part2, &mut card);

        let mut member = Vec::new();
        string(10, "昵称", &mut member);
        let mut card_field = Vec::new();
        bytes(2, &card, &mut card_field);
        bytes(11, &card_field, &mut member);
        bytes(12, &level, &mut member);
        uint32(13, 1, &mut member);
        uint32(16, 10315, &mut member);
        uint32(18, 4294967295, &mut member);
        uint32(104, 3, &mut member);
        uint32(105, 4, &mut member);
        uint32(200, 1, &mut member);
        uint32(201, 1, &mut member);

        let mut body = Vec::new();
        uint32(1, 1141584193, &mut body);
        bytes(2, &member, &mut body);
        uint32(3, 5, &mut body);
        uint32(5, 22, &mut body);
        uint32(6, 13, &mut body);

        let page = decode_member_list(&body);
        assert_eq!(page.group_uin, 1141584193);
        assert_eq!(page.field3, 5);
        assert_eq!(page.member_change_seq, 22);
        assert_eq!(page.member_card_change_seq, 13);
        let m = &page.members[0];
        assert_eq!(m.card, "测试");
        assert_eq!(m.level, 3);
        assert_eq!(m.level_infos, vec![1, 2, 3]);
        assert_eq!(m.title_expire_time, 4294967295);
        assert_eq!(m.member_flag, Some(1));
        assert_eq!(m.member_flag_ext, Some(10315));
        assert_eq!(m.member_flag_ext2, Some(3));
        assert_eq!(m.credit_level, Some(4));
        assert_eq!(m.extra_flags, vec![(200, 1), (201, 1)]);
        assert_eq!(
            m.raw_flags,
            vec![(13, 1), (16, 10315), (104, 3), (105, 4), (200, 1), (201, 1)]
        );
    }

    #[test]
    fn custom_face_list_parses_ids() {
        let mut item = Vec::new();
        string(1, "3794617396_0_0_0_ABC_0_0", &mut item);
        string(1, "3794617396_0_0_0_DEF_0_0", &mut item);
        let mut body = Vec::new();
        uint32(1, 0, &mut body);
        string(2, "ok", &mut body);
        bytes(4, &item, &mut body);
        let list = decode_custom_face_list(&body);
        assert_eq!(list.ret_code, 0);
        assert_eq!(list.message, "ok");
        assert_eq!(
            list.face_ids,
            vec![
                "3794617396_0_0_0_ABC_0_0".to_string(),
                "3794617396_0_0_0_DEF_0_0".to_string()
            ]
        );
        let req = encode_custom_face_list_request(3794617396);
        assert!(!req.is_empty());
    }

    #[test]
    fn admin_receive_verify_roundtrip() {
        let req = encode_admin_receive_verify(1141584193, "u_target");
        let env = decode_envelope(&req).unwrap();
        assert_eq!(env.command, 0xfe7);
        assert_eq!(env.sub_command, 4);

        let mut identity = Vec::new();
        string(2, "u_target", &mut identity);
        let mut member = Vec::new();
        bytes(1, &identity, &mut member);
        uint32(104, 64, &mut member);
        let mut body = Vec::new();
        uint64(1, 1141584193, &mut body);
        bytes(2, &member, &mut body);
        assert_eq!(decode_admin_receive_verify(&body, "u_target"), Some(false));

        let mut member2 = Vec::new();
        bytes(1, &identity, &mut member2);
        uint32(104, 0, &mut member2);
        let mut body2 = Vec::new();
        bytes(2, &member2, &mut body2);
        assert_eq!(decode_admin_receive_verify(&body2, "u_target"), Some(true));
        assert_eq!(decode_admin_receive_verify(&body2, "u_other"), None);
    }

    #[test]
    fn rich_group_card_decodes_known_sample() {
        let mut card = Vec::new();
        card.extend_from_slice(&[0x0a, 0x0e, 0x12, 0x0c]);
        card.extend_from_slice("测试昵称".as_bytes());
        card.extend_from_slice(&[
            0x0a, 0x09, 0x0a, 0x07, 0x24, 0xc7, 0xbf, 0xc4, 0x80, 0x1a, 0x10, 0x0a, 0x09, 0x0a,
            0x07, 0x24, 0xc7, 0xbf, 0xc4, 0x80, 0x1a, 0x11, 0x10, 0x00,
        ]);
        let mut member = Vec::new();
        let mut card_field = Vec::new();
        bytes(2, &card, &mut card_field);
        bytes(11, &card_field, &mut member);
        let mut body = Vec::new();
        bytes(2, &member, &mut body);
        let page = decode_member_list(&body);
        assert_eq!(page.members[0].card, "测试昵称");
    }
}

#[cfg(test)]
mod segments {
    use crate::*;

    fn rich_msg_elem(xml: &str, svc: u32) -> Vec<u8> {
        use std::io::Write;
        let mut compressed = vec![0x01u8];
        let mut enc =
            flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
        enc.write_all(xml.as_bytes()).unwrap();
        compressed.extend_from_slice(&enc.finish().unwrap());
        let mut rich = Vec::new();
        bytes(1, &compressed, &mut rich);
        uint32(2, svc, &mut rich);
        let mut elem = Vec::new();
        bytes(12, &rich, &mut elem);
        elem
    }

    #[test]
    fn xml_card_passes_through_untouched() {
        let xml = "<msg serviceID=\"1\"><item><title>t</title><summary>s</summary></item></msg>";
        let elem = rich_msg_elem(xml, 1);
        let mut body = Vec::new();
        bytes(2, &elem, &mut body);
        let segs: serde_json::Value = serde_json::from_str(&segments_json(&body)).unwrap();
        assert_eq!(segs[0]["type"], "xml");
        assert_eq!(segs[0]["data"]["service_id"], 1);
        assert_eq!(segs[0]["data"]["xml_payload"], xml);
    }

    #[test]
    fn forward_card_elem_roundtrip() {
        let json = "{\"app\":\"com.tencent.multimsg\",\"meta\":{\"detail\":{\"resid\":\"R1\",\"source\":\"T\",\"summary\":\"S\",\"news\":[{\"text\":\"a\"}]}}}";
        let elem = elem_light_app(json);
        let mut body = Vec::new();
        bytes(2, &elem, &mut body);
        let segs: serde_json::Value = serde_json::from_str(&segments_json(&body)).unwrap();
        assert_eq!(segs[0]["type"], "forward");
        assert_eq!(segs[0]["data"]["forward_id"], "R1");
        assert_eq!(segs[0]["data"]["title"], "T");
        assert_eq!(segs[0]["data"]["summary"], "S");
    }

    #[test]
    fn forward_xml_fills_title_preview_summary() {
        let xml = "<msg serviceID=\"35\" m_resid=\"abc\"><item><title>A: 1</title><title>A: 2</title><summary>查看2条转发消息</summary></item></msg>";
        let elem = rich_msg_elem(xml, 35);
        let mut body = Vec::new();
        bytes(2, &elem, &mut body);
        let segs: serde_json::Value = serde_json::from_str(&segments_json(&body)).unwrap();
        assert_eq!(segs[0]["type"], "forward");
        assert_eq!(segs[0]["data"]["forward_id"], "abc");
        assert_eq!(segs[0]["data"]["title"], "A: 1");
        assert_eq!(segs[0]["data"]["preview"][0], "A: 2");
        assert_eq!(segs[0]["data"]["summary"], "查看2条转发消息");
    }
}
