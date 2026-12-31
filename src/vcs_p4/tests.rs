use super::*;

mod tests {
    use super::*;

    #[test]
    fn read_only_blocks_all_write_commands() {
        let cfg = P4Config::default();
        assert!(p4_edit(&cfg, false, "a.cpp").is_err());
        assert!(p4_add(&cfg, false, "a.cpp").is_err());
        assert!(p4_delete(&cfg, false, "a.cpp").is_err());
        assert!(p4_revert(&cfg, false, "a.cpp", false).is_err());
        assert!(p4_sync(&cfg, false, "...").is_err());
        assert!(p4_reopen(&cfg, false, "default", "a.cpp").is_err());
        assert!(p4_new_changelist(&cfg, false, "desc").is_err());
        assert!(p4_unshelve(&cfg, false, "123").is_err());
        assert!(p4_resolve(&cfg, false, "-am", "...").is_err());
        assert!(p4_submit(&cfg, false, "msg", &[]).is_err());
    }

    #[test]
    fn upload_guard_blocks_forbidden_artifacts_and_warns_large_files() {
        assert_eq!(
            evaluate_upload_guard("//UE5/Main/Package/MyGame.ipa", 1000).0,
            UploadGuardLevel::HardBlock
        );
        assert_eq!(
            evaluate_upload_guard("//UE5/Main/Saved/Logs/test.log", 100).0,
            UploadGuardLevel::HardBlock
        );
        assert_eq!(
            evaluate_upload_guard("//UE5/Main/Intermediate/Build/foo.obj", 100).0,
            UploadGuardLevel::HardBlock
        );
        assert_eq!(
            evaluate_upload_guard("//UE5/Main/MyGame/Content/Big.uasset", 15_000_000).0,
            UploadGuardLevel::WarnLarge
        );
        assert_eq!(
            evaluate_upload_guard("//UE5/Main/MyGame/Config/DefaultEngine.ini", 24_000).0,
            UploadGuardLevel::Safe
        );
    }

    #[test]
    fn parsers_handle_fstat_filelog_and_opened_all() {
        let fstat = "... depotFile //UE5/Main/main.cpp\n... headAction edit\n... headRev 7\n... haveRev 5\n... headChange 1234\n... otherOpen0 alice@alice_ws\n... otherLock0 alice@alice_ws\n";
        let m = parse_fstat(fstat);
        assert_eq!(m.depot_path, "//UE5/Main/main.cpp");
        assert_eq!(m.head_rev, 7);
        assert_eq!(m.have_rev, 5);
        assert_eq!(m.other_open, vec!["alice@alice_ws"]);
        assert_eq!(m.other_lock, vec!["alice@alice_ws"]);

        let flog = "//UE5/Main/main.cpp\n... #7 change 1234 edit on 2026/12/20 by alice@alice_ws (text)\n\n\tFix crash\n";
        let logs = parse_filelog(flog);
        assert_eq!(logs.len(), 1);
        assert_eq!(logs[0].rev, 7);
        assert_eq!(logs[0].change, "1234");
        assert_eq!(logs[0].user_client, "alice@alice_ws");
        assert_eq!(logs[0].description, "Fix crash");

        let oa = "//UE5/Main/main.cpp#7 - edit default change (text) *locked* by bob@bob_ws\n";
        let team = parse_opened_all(oa);
        assert_eq!(team.len(), 1);
        assert!(team[0].locked);
        assert_eq!(team[0].user_client, "bob@bob_ws");
    }

    #[test]
    fn plan_upload_batches_splits_by_count_and_bytes() {
        let mk = |name: &str, size: u64| UploadGuardItem {
            depot_path: format!("//depot/main/{name}"),
            action: "edit".into(),
            local_path: None,
            size_bytes: size,
            level: UploadGuardLevel::Safe,
            reason: String::new(),
        };
        let a = mk("a.cpp", 40);
        let b = mk("b.cpp", 40);
        let c = mk("c.cpp", 40);
        let big = mk("big.uasset", 200);
        let refs = [&a, &b, &c, &big];

        let by_bytes = plan_upload_batches(&refs, 10, 100);
        assert_eq!(by_bytes.len(), 3);
        assert_eq!(by_bytes[0].files.len(), 2);
        assert_eq!(by_bytes[0].index, 1);
        assert_eq!(by_bytes[0].total, 3);
        assert_eq!(by_bytes[1].files.len(), 1);
        assert_eq!(by_bytes[2].files.len(), 1);
        assert_eq!(by_bytes[2].total_bytes, 200);

        let by_count = plan_upload_batches(&refs, 2, 1000);
        assert_eq!(by_count.len(), 2);
        assert_eq!(by_count[0].files.len(), 2);
        assert_eq!(by_count[1].files.len(), 2);
    }

    #[test]
    fn plan_upload_phases_groups_by_folder_and_counts_actions() {
        let mk = |path: &str, act: &str, size: u64| UploadGuardItem {
            depot_path: path.to_string(),
            action: act.to_string(),
            local_path: None,
            size_bytes: size,
            level: if size > LARGE_FILE_WARN_BYTES {
                UploadGuardLevel::WarnLarge
            } else {
                UploadGuardLevel::Safe
            },
            reason: String::new(),
        };
        let r1 = mk("//depot/main/README.md", "edit", 10);
        let s1 = mk("//depot/main/Engine/Source/a.cpp", "add", 100);
        let c1 = mk("//depot/main/Engine/Content/x.uasset", "delete", 12_000_000);
        let refs = [&c1, &s1, &r1];
        let phases = plan_upload_phases(&refs, 10, 50_000_000);
        assert_eq!(phases.len(), 3);
        assert_eq!(phases[0].label, "Root");
        assert_eq!(phases[0].edit_count, 1);
        assert_eq!(phases[1].label, "Engine/Source");
        assert_eq!(phases[1].add_count, 1);
        assert_eq!(phases[2].label, "Engine/Content");
        assert_eq!(phases[2].delete_count, 1);
        assert_eq!(phases[2].warn_count, 1);
    }

    #[test]
    fn estimate_upload_secs_includes_transfer_and_overhead() {
        assert_eq!(estimate_upload_secs(0, 0, 0, 15.0), 0.0);
        let tiny = estimate_upload_secs(1, 100, 1, 15.0);
        assert!(tiny > 1.5);
        let big = estimate_upload_secs(100, 100 * 1024 * 1024, 2, 10.0);
        assert!(big > 13.0);
    }

    #[test]
    fn format_eta_hm_shows_hours_and_minutes() {
        assert_eq!(format_eta_hm(2.0), "0h 00m 02s");
        assert_eq!(format_eta_hm(125.0), "0h 02m 05s");
        assert_eq!(format_eta_hm(3720.0), "1h 02m");
        assert!(format_eta_avg_range(3600.0).contains("1h"));
    }

    #[test]
    fn format_eta_human_renders_hours_and_minutes() {
        assert_eq!(format_eta_human(0.5), "< 1 second");
        assert_eq!(format_eta_human(1.0), "1 second");
        assert_eq!(format_eta_human(125.0), "2 minutes 5s");
        assert_eq!(format_eta_human(3600.0), "1 hour");
        assert_eq!(format_eta_human(8100.0), "2 hours 15 minutes");
    }

    #[test]
    fn evaluate_upload_guard_with_ignore_follows_p4ignore_rules() {
        let mut ig = crate::p4ignore::IgnoreRules::default();
        ig.parse_str("/Package/*\nIntermediate/\n*.ipa\n");
        let ws = Path::new("D:/ws");
        assert_eq!(
            evaluate_upload_guard_with_ignore(ws, &ig, "D:/ws/Package/build.txt", 10).0,
            UploadGuardLevel::HardBlock
        );
        assert_eq!(
            evaluate_upload_guard_with_ignore(ws, &ig, "D:/ws/Engine/Source/ThirdParty/pkg/package/foo.h", 10).0,
            UploadGuardLevel::Safe
        );
        assert_eq!(
            evaluate_upload_guard_with_ignore(ws, &ig, "D:/ws/Engine/Content/Meshes/Cube.obj", 10).0,
            UploadGuardLevel::Safe
        );
    }

    #[test]
    fn generate_upload_description_groups_files_cleanly() {
        let a = UploadGuardItem {
            depot_path: "//depot/main/Engine/Source/Foo.cpp".into(),
            action: "edit".into(),
            local_path: None,
            size_bytes: 1024,
            level: UploadGuardLevel::Safe,
            reason: String::new(),
        };
        let b = UploadGuardItem {
            depot_path: "//depot/main/Engine/Source/Bar.h".into(),
            action: "add".into(),
            local_path: None,
            size_bytes: 2048,
            level: UploadGuardLevel::Safe,
            reason: String::new(),
        };
        let desc = generate_upload_description(&[&a, &b], &[]);
        assert!(desc.contains("Engine/Source"));
        assert!(desc.contains("Foo.cpp"));
        assert!(desc.contains("+1 added"));
    }
}
