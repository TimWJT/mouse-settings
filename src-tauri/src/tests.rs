//! End-to-end tests against the simulated mouse.

use crate::device::{Mode, Mouse, Slot};
use crate::error::Error;
use crate::hidpp::{build_request, Hidpp, Transport};
use crate::mock::MockMouse;
use crate::profile::{tests::sample, Binding, Lighting, ProfileImage};

fn mouse() -> Mouse<MockMouse> {
    Mouse::new(MockMouse::new())
}

fn no_backup(_: &ProfileImage) -> Result<String, Error> {
    Ok("backup.bin".into())
}

fn sim(m: &mut Mouse<MockMouse>) -> &mut MockMouse {
    m.hidpp.transport_mut()
}

#[test]
fn request_frame_layout() {
    let r = build_request(0x03, 0x05, &[0x00, 0x01, 0x00, 0xF0]);
    assert_eq!(&r[..9], &[0x11, 0xFF, 0x03, 0x5E, 0x00, 0x01, 0x00, 0xF0, 0x00]);
}

#[test]
fn info_reads_everything() {
    let mut m = mouse();
    let info = m.info().unwrap();
    assert_eq!(info.name, "G502 HERO");
    assert_eq!(info.firmware.as_deref(), Some("U1 27.03.B0016"));
    assert_eq!(info.protocol, "4.2");
    assert_eq!(info.mode, Mode::Onboard);
    assert_eq!(info.description.button_count, 11);
    assert_eq!(info.current_profile, 1);
    assert_eq!(
        info.slots,
        vec![
            Slot { address: 1, enabled: true, writable: true },
            Slot { address: 2, enabled: false, writable: true },
            Slot { address: 0x0101, enabled: true, writable: false },
        ]
    );
}

#[test]
fn feature_indexes_are_cached() {
    let mut h = Hidpp::new(MockMouse::new());
    assert_eq!(h.feature_index(0x8100).unwrap(), 3);
    h.transport_mut().unplugged = true;
    assert_eq!(h.feature_index(0x8100).unwrap(), 3, "served from cache, no I/O");
    assert!(matches!(h.feature_index(0x1234), Err(Error::Connection(_))));
}

#[test]
fn unsupported_feature_is_reported() {
    let mut h = Hidpp::new(MockMouse::new());
    assert_eq!(h.feature_index(0x1234), Err(Error::Unsupported(0x1234)));
}

#[test]
fn device_errors_are_decoded() {
    let mut m = mouse();
    // Sector 9 doesn't exist on the simulated mouse.
    let err = m.read_sector(9, 256).unwrap_err();
    assert!(matches!(err, Error::Device { feature: 0x8100, function: 5, code: 0x02 }), "{err:?}");
}

#[test]
fn read_profile_returns_the_stored_bytes() {
    let mut m = mouse();
    assert_eq!(m.read_profile(1).unwrap(), sample());
}

#[test]
fn partial_last_chunk_is_read_at_the_sector_end() {
    let mut m = mouse();
    let bytes = m.read_sector(1, 250).unwrap();
    assert_eq!(bytes, sample().bytes()[..250].to_vec());
}

#[test]
fn save_writes_only_the_target_sector_and_reloads_it() {
    let mut m = mouse();
    let current = m.read_profile(1).unwrap();
    let mut s = current.settings();
    s.dpi_stages = vec![800, 1600];
    s.default_stage = 0;
    s.shift_stage = 0;
    s.buttons[5] = Binding::Media { usage: 0x00CD };
    s.lighting[1] = Lighting::Off;
    let wanted = current.with_settings(&s).unwrap();

    let mut backed_up = None;
    let report = m
        .write_profile(1, &wanted, |old| {
            backed_up = Some(*old);
            Ok("profile-1-1.bin".into())
        })
        .unwrap();
    assert_eq!(backed_up, Some(sample()), "old profile is backed up before writing");
    assert_eq!(report.backup_file.as_deref(), Some("profile-1-1.bin"));
    assert!(report.reloaded);
    assert_eq!(sim(&mut m).writes_started, vec![1]);
    assert_eq!(sim(&mut m).reloads, 1);
    assert_eq!(m.read_profile(1).unwrap().settings(), s);
}

#[test]
fn saving_identical_settings_writes_nothing() {
    let mut m = mouse();
    let report = m.write_profile(1, &sample(), no_backup).unwrap();
    assert_eq!(report.bytes_changed, 0);
    assert!(sim(&mut m).writes_started.is_empty());
}

fn edited() -> ProfileImage {
    let mut s = sample().settings();
    s.report_rate_hz = Some(1000);
    sample().with_settings(&s).unwrap()
}

#[test]
fn refuses_disabled_missing_and_factory_profiles() {
    for (address, needle) in [(2, "switched off"), (3, "isn't set up"), (0x0101, "factory")] {
        let mut m = mouse();
        let err = m.write_profile(address, &edited(), no_backup).unwrap_err().to_string();
        assert!(err.contains(needle), "{address}: {err}");
        assert!(sim(&mut m).writes_started.is_empty());
    }
}

#[test]
fn refuses_unexpected_sector_size() {
    let mut m = mouse();
    sim(&mut m).sector_size = 255;
    let err = m.write_profile(1, &edited(), no_backup).unwrap_err().to_string();
    assert!(err.contains("255-byte"), "{err}");
    assert!(sim(&mut m).writes_started.is_empty());
}

#[test]
fn failed_backup_stops_the_write() {
    let mut m = mouse();
    let err = m
        .write_profile(1, &edited(), |_| Err(Error::Refused("disk full".into())))
        .unwrap_err();
    assert!(err.to_string().contains("disk full"));
    assert!(sim(&mut m).writes_started.is_empty());
}

#[test]
fn readback_mismatch_is_reported_with_the_backup_name() {
    let mut m = mouse();
    sim(&mut m).corrupt_next_write = true;
    let err = m.write_profile(1, &edited(), |_| Ok("profile-1-9.bin".into())).unwrap_err();
    assert!(err.to_string().contains("profile-1-9.bin"), "{err}");
}

#[test]
fn non_current_profile_is_written_without_switching_to_it() {
    let mut m = mouse();
    sim(&mut m).current = 0x0101;
    let report = m.write_profile(1, &edited(), no_backup).unwrap();
    assert!(!report.reloaded);
    assert_eq!(sim(&mut m).current, 0x0101);
}

#[test]
fn mode_switch() {
    let mut m = mouse();
    m.set_mode(false).unwrap();
    assert_eq!(m.mode().unwrap(), Mode::Host);
    m.set_mode(true).unwrap();
    assert_eq!(m.mode().unwrap(), Mode::Onboard);
}

#[test]
fn transport_errors_drop_the_connection_device_errors_do_not() {
    assert!(Error::Connection("x".into()).drops_connection());
    assert!(Error::Timeout { feature: 0, function: 0 }.drops_connection());
    assert!(!Error::Device { feature: 0, function: 0, code: 2 }.drops_connection());
    assert!(!Error::Refused("x".into()).drops_connection());
}

#[test]
fn timeout_when_the_mouse_never_answers() {
    struct Silent;
    impl Transport for Silent {
        fn write(&mut self, _: &crate::hidpp::Report) -> Result<(), Error> {
            Ok(())
        }
        fn read(&mut self, timeout_ms: i32) -> Result<Option<crate::hidpp::Report>, Error> {
            std::thread::sleep(std::time::Duration::from_millis(timeout_ms.min(50) as u64));
            Ok(None)
        }
    }
    let mut h = Hidpp::new(Silent);
    assert!(matches!(h.feature_index(0x8100), Err(Error::Timeout { .. })));
}

#[test]
fn refuses_a_profile_list_with_a_bad_checksum() {
    let mut m = mouse();
    sim(&mut m).sectors.get_mut(&0).unwrap()[3] ^= 0x01;
    let err = m.write_profile(1, &edited(), no_backup).unwrap_err().to_string();
    assert!(err.contains("profile list"), "{err}");
    assert!(sim(&mut m).writes_started.is_empty());
}

#[test]
fn save_settings_refuses_when_the_mouse_changed_since_loading() {
    let mut m = mouse();
    let base = m.read_profile(1).unwrap().settings();
    let mut wanted = base.clone();
    wanted.dpi_stages[0] = 400;
    // Something else changes the polling rate on the mouse after the page loaded.
    let mut stale = base.clone();
    stale.report_rate_hz = Some(1000);
    let changed = sample().with_settings(&stale).unwrap();
    sim(&mut m).sectors.insert(1, changed.bytes().to_vec());
    let err = m.save_settings(1, &base, &wanted, no_backup).unwrap_err().to_string();
    assert!(err.contains("changed since it was loaded"), "{err}");
    assert!(sim(&mut m).writes_started.is_empty());
}

#[test]
fn save_settings_applies_only_the_edits() {
    let mut m = mouse();
    let base = m.read_profile(1).unwrap().settings();
    let mut wanted = base.clone();
    wanted.dpi_stages[0] = 400;
    let report = m.save_settings(1, &base, &wanted, no_backup).unwrap();
    assert_eq!(report.bytes_changed, 3, "one DPI byte and the two CRC bytes");
    assert_eq!(m.read_profile(1).unwrap().settings(), wanted);
}

#[test]
fn a_failure_mid_write_names_the_backup() {
    let mut m = mouse();
    sim(&mut m).fail_write_end = true;
    let err = m.write_profile(1, &edited(), |_| Ok("profile-1-7.bin".into())).unwrap_err();
    assert!(matches!(err, Error::AfterWrite { .. }), "{err:?}");
    assert!(err.to_string().contains("profile-1-7.bin"), "{err}");
}

#[test]
fn short_error_reports_are_decoded_without_timing_out() {
    struct ShortErr(Option<crate::hidpp::Report>);
    impl Transport for ShortErr {
        fn write(&mut self, req: &crate::hidpp::Report) -> Result<(), Error> {
            let mut r = [0u8; crate::hidpp::REPORT_LEN];
            r[0] = crate::hidpp::REPORT_ID_SHORT;
            r[1] = crate::hidpp::DEVICE_WIRED;
            r[2] = 0xFF;
            r[3] = req[2];
            r[4] = req[3];
            r[5] = 0x08; // busy
            self.0 = Some(r);
            Ok(())
        }
        fn read(&mut self, _timeout_ms: i32) -> Result<Option<crate::hidpp::Report>, Error> {
            Ok(self.0.take())
        }
    }
    let mut h = Hidpp::new(ShortErr(None));
    let err = h.feature_index(0x8100).unwrap_err();
    assert_eq!(err, Error::Device { feature: 0x0000, function: 0, code: 0x08 });
}

#[test]
fn parse_directory_excludes_trailing_crc_bytes() {
    use crate::device::parse_directory;
    // 256-byte directory with no 0xFFFF terminator: 63 full 4-byte entries (252 bytes),
    // 2 padding bytes (252..254), and 2 CRC bytes (254..256) that must not form a 64th slot.
    let mut dir = vec![0x00u8; 256];
    for i in 0..63 {
        let addr = (i as u16) + 1;
        dir[i * 4..i * 4 + 2].copy_from_slice(&addr.to_be_bytes());
        dir[i * 4 + 2] = 1;
    }
    dir[252..256].copy_from_slice(&[0x00, 0x99, 0xAB, 0xCD]);
    let slots = parse_directory(&dir);
    assert_eq!(slots.len(), 63);
    assert_eq!(slots.last().unwrap().address, 63);
}

#[test]
fn worker_reconnects_once_when_stale_handle_fails_during_drain() {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use crate::worker::Worker;

    static OPENS: AtomicUsize = AtomicUsize::new(0);
    static FAIL_DRAIN_ON_FIRST: AtomicBool = AtomicBool::new(false);

    struct StaleOnSecondJob {
        first_handle: bool,
        inner: MockMouse,
    }
    impl Transport for StaleOnSecondJob {
        fn write(&mut self, r: &crate::hidpp::Report) -> Result<(), Error> {
            self.inner.write(r)
        }
        fn read(&mut self, timeout_ms: i32) -> Result<Option<crate::hidpp::Report>, Error> {
            if self.first_handle && timeout_ms == 0 && FAIL_DRAIN_ON_FIRST.load(Ordering::SeqCst) {
                return Err(Error::Connection("stale handle".into()));
            }
            self.inner.read(timeout_ms)
        }
    }

    fn open() -> Result<Box<dyn Transport>, Error> {
        let n = OPENS.fetch_add(1, Ordering::SeqCst);
        Ok(Box::new(StaleOnSecondJob { first_handle: n == 0, inner: MockMouse::new() }))
    }

    let worker = Worker::spawn(open, None, None, None);
    tauri::async_runtime::block_on(async {
        assert_eq!(worker.run_with(|m, _| m.protocol_version()).await.unwrap(), "4.2");
        assert_eq!(OPENS.load(Ordering::SeqCst), 1);

        // Simulate USB replug: existing handle fails during drain(), worker reconnects transparently.
        FAIL_DRAIN_ON_FIRST.store(true, Ordering::SeqCst);
        assert_eq!(worker.run_with(|m, _| m.protocol_version()).await.unwrap(), "4.2");
        assert_eq!(OPENS.load(Ordering::SeqCst), 2);
    });
}

// ---- Onboard macros ----

use crate::macros::{self, tests::ctrl_c, Macro, MacroMode, Step, CODE_AT};

type SectorBackups = Vec<(u16, Vec<u8>)>;

fn keep<'a>(log: &'a mut SectorBackups) -> impl FnOnce(u16, &[u8]) -> Result<String, Error> + 'a {
    move |s, b| {
        log.push((s, b.to_vec()));
        Ok(format!("macro-{s}-1.bin"))
    }
}

fn no_macro_backup(_: u16, _: &[u8]) -> Result<String, Error> {
    Ok("macro.bin".into())
}

#[test]
fn a_new_macro_goes_to_the_first_empty_sector_after_a_backup() {
    let mut m = mouse();
    let mut log = Vec::new();
    let saved = m.save_macro(&ctrl_c(), keep(&mut log)).unwrap();
    assert_eq!(saved.id, Some(6));
    assert_eq!(saved.offset, CODE_AT);
    assert_eq!(log, vec![(6, vec![0xFF; 256])], "old bytes backed up first");
    assert_eq!(sim(&mut m).writes_started, vec![6]);
    assert_eq!(m.list_macros().unwrap(), vec![saved.clone()]);

    let second = m.save_macro(&Macro { name: "Two".into(), ..ctrl_c() }, no_macro_backup).unwrap();
    assert_eq!(second.id, Some(7));
    assert_eq!(m.list_macros().unwrap().len(), 2);
}

#[test]
fn saving_with_an_id_overwrites_that_macro_only() {
    let mut m = mouse();
    let first = m.save_macro(&ctrl_c(), no_macro_backup).unwrap();
    let mut edited = first.clone();
    edited.mode = MacroMode::Hold;
    edited.steps.insert(1, Step::Delay { ms: 500 });
    let saved = m.save_macro(&edited, no_macro_backup).unwrap();
    assert_eq!(saved, edited);
    assert_eq!(sim(&mut m).writes_started, vec![6, 6]);
    // Saving the same thing again writes nothing.
    m.save_macro(&edited, |_, _| panic!("no backup when nothing changes")).unwrap();
    assert_eq!(sim(&mut m).writes_started.len(), 2);
}

#[test]
fn foreign_data_profiles_and_unknown_sectors_are_never_written() {
    let mut m = mouse();
    sim(&mut m).sectors.insert(6, vec![0x12; 256]); // e.g. a G Hub macro
    for id in [6, 1, 2, 0, 9, 0x0101] {
        let err = m.save_macro(&Macro { id: Some(id), ..ctrl_c() }, no_macro_backup).unwrap_err();
        assert!(matches!(err, Error::Refused(_)), "{id}: {err:?}");
        assert!(matches!(m.delete_macro(id, no_macro_backup), Err(Error::Refused(_))), "{id}");
    }
    assert!(sim(&mut m).writes_started.is_empty());
    // A new macro skips the foreign sector.
    assert_eq!(m.save_macro(&ctrl_c(), no_macro_backup).unwrap().id, Some(7));
    assert_eq!(sim(&mut m).sectors[&6], vec![0x12; 256]);
}

#[test]
fn factory_blank_zero_sectors_take_macros() {
    // The real G502 HERO's unused sectors read as all zeros, not 0xFF.
    let mut m = mouse();
    for s in [6u16, 7, 8] {
        sim(&mut m).sectors.insert(s, vec![0x00; 256]);
    }
    let saved = m.save_macro(&ctrl_c(), no_macro_backup).unwrap();
    assert_eq!(saved.id, Some(6));
    assert_eq!(m.list_macros().unwrap().len(), 1);
}

#[test]
fn full_memory_is_refused() {
    let mut m = mouse();
    for _ in 0..3 {
        m.save_macro(&ctrl_c(), no_macro_backup).unwrap();
    }
    let err = m.save_macro(&ctrl_c(), no_macro_backup).unwrap_err().to_string();
    assert!(err.contains("no free space"), "{err}");
}

#[test]
fn invalid_macros_are_refused_before_any_io() {
    let mut m = mouse();
    sim(&mut m).unplugged = true;
    let bad = Macro { steps: vec![Step::KeyDown { code: 4, modifiers: 0 }], ..ctrl_c() };
    assert!(matches!(m.save_macro(&bad, no_macro_backup), Err(Error::Invalid(_))));
}

#[test]
fn macro_write_is_verified_and_names_the_backup() {
    let mut m = mouse();
    sim(&mut m).corrupt_next_write = true;
    let err = m.save_macro(&ctrl_c(), |_, _| Ok("macro-6-9.bin".into())).unwrap_err();
    assert!(matches!(err, Error::MacroAfterWrite { .. }), "{err:?}");
    assert!(err.to_string().contains("macro-6-9.bin"), "{err}");

    let mut m = mouse();
    sim(&mut m).fail_write_end = true;
    let err = m.save_macro(&ctrl_c(), no_macro_backup).unwrap_err();
    assert!(matches!(err, Error::MacroAfterWrite { .. }), "{err:?}");
}

#[test]
fn failed_macro_backup_stops_the_write() {
    let mut m = mouse();
    let err = m.save_macro(&ctrl_c(), |_, _| Err(Error::Refused("disk full".into()))).unwrap_err();
    assert!(err.to_string().contains("disk full"));
    assert!(sim(&mut m).writes_started.is_empty());
}

#[test]
fn unknown_macro_format_or_bad_directory_is_refused() {
    let mut m = mouse();
    sim(&mut m).sectors.get_mut(&0).unwrap()[3] ^= 0x01;
    assert!(m.save_macro(&ctrl_c(), no_macro_backup).unwrap_err().to_string().contains("profile list"));
    let mut m = mouse();
    sim(&mut m).sector_size = 255;
    assert!(m.list_macros().unwrap_err().to_string().contains("255-byte"));
    assert!(sim(&mut m).writes_started.is_empty());
}

fn bind_button_6_to(m: &mut Mouse<MockMouse>, sector: u16) -> Result<crate::device::WriteReport, Error> {
    let base = m.read_profile(1).unwrap().settings();
    let mut wanted = base.clone();
    wanted.buttons[5] = Binding::Macro { sector, offset: CODE_AT };
    m.save_settings(1, &base, &wanted, no_backup)
}

#[test]
fn binding_a_button_to_a_macro_and_deleting_it() {
    let mut m = mouse();
    let saved = m.save_macro(&ctrl_c(), no_macro_backup).unwrap();
    let id = saved.id.unwrap();
    bind_button_6_to(&mut m, id).unwrap();
    assert_eq!(&sim(&mut m).sectors[&1][32 + 5 * 4..32 + 6 * 4], &[0x00, 0x06, 0x00, 0x30]);
    assert_eq!(m.read_profile(1).unwrap().settings().buttons[5], Binding::Macro { sector: 6, offset: 0x30 });

    // Editing a macro the current profile uses reloads that profile.
    let reloads = sim(&mut m).reloads;
    m.save_macro(&Macro { name: "Renamed".into(), ..saved }, no_macro_backup).unwrap();
    assert_eq!(sim(&mut m).reloads, reloads + 1);

    let err = m.delete_macro(id, no_macro_backup).unwrap_err().to_string();
    assert!(err.contains("button 6 still runs"), "{err}");

    let base = m.read_profile(1).unwrap().settings();
    let mut wanted = base.clone();
    wanted.buttons[5] = Binding::Mouse { button: 6 };
    m.save_settings(1, &base, &wanted, no_backup).unwrap();
    let mut log = Vec::new();
    let file = m.delete_macro(id, keep(&mut log)).unwrap();
    assert!(file.is_some(), "delete returns its backup file");
    assert_eq!(log[0].0, 6);
    assert!(macros::decode_sector(6, &log[0].1).is_some(), "backup holds the macro");
    assert_eq!(sim(&mut m).sectors[&6], vec![0xFF; 256]);
    assert!(m.list_macros().unwrap().is_empty());
}

#[test]
fn binding_to_a_missing_macro_is_refused() {
    for sector in [7, 1, 9] {
        let mut m = mouse();
        let err = bind_button_6_to(&mut m, sector).unwrap_err().to_string();
        assert!(err.contains("no macro"), "{sector}: {err}");
        assert!(sim(&mut m).writes_started.is_empty());
    }
    let mut m = mouse();
    m.save_macro(&ctrl_c(), no_macro_backup).unwrap();
    let base = m.read_profile(1).unwrap().settings();
    let mut wanted = base.clone();
    wanted.buttons[5] = Binding::Macro { sector: 6, offset: 0x31 };
    assert!(m.save_settings(1, &base, &wanted, no_backup).unwrap_err().to_string().contains("offset 49"));
}

#[test]
fn a_macro_backup_restores_only_into_an_empty_or_our_sector() {
    let mut m = mouse();
    let saved = m.save_macro(&ctrl_c(), no_macro_backup).unwrap();
    let id = saved.id.unwrap();
    let old = sim(&mut m).sectors[&id].clone();
    m.save_macro(&Macro { name: "Renamed".into(), ..saved }, no_macro_backup).unwrap();

    // Restoring the older copy brings the old name back, after a backup.
    let mut log = Vec::new();
    m.restore_macro(id, &old, keep(&mut log)).unwrap();
    assert_eq!(log.len(), 1);
    assert_eq!(m.list_macros().unwrap()[0].name, "Copy");

    // Never into foreign data, never foreign bytes, never a profile sector.
    sim(&mut m).sectors.insert(7, vec![0x12; 256]);
    assert!(matches!(m.restore_macro(7, &old, no_macro_backup), Err(Error::Refused(_))));
    assert!(matches!(m.restore_macro(8, &[0x12; 256], no_macro_backup), Err(Error::Refused(_))));
    assert!(matches!(m.restore_macro(1, &old, no_macro_backup), Err(Error::Refused(_))));
    assert!(m.restore_macro(8, &[0xFF; 10], no_macro_backup).is_err());

    // Restoring an empty sector erases the macro, so not while a button runs it.
    bind_button_6_to(&mut m, id).unwrap();
    let err = m.restore_macro(id, &[0xFF; 256], no_macro_backup).unwrap_err().to_string();
    assert!(err.contains("still runs"), "{err}");
}

#[test]
fn a_sector_0_binding_is_not_a_macro() {
    assert!(matches!(Binding::decode([0x00, 0x00, 0x00, 0x30]), Binding::Raw { .. }));
    assert_eq!(Binding::decode([0x00, 0x06, 0x00, 0x30]), Binding::Macro { sector: 6, offset: 0x30 });
}

// ---- Page changes are tied to the mode they were made in ----

#[test]
fn a_change_made_before_a_mode_switch_is_refused_not_redirected() {
    use crate::software::{Soft, Store};
    use crate::worker::Worker;
    fn open() -> Result<Box<dyn Transport>, Error> {
        Ok(Box::new(MockMouse::new()))
    }
    let dir = std::env::temp_dir().join(format!("ms-session-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let soft = || {
        Soft::new(
            dir.join("software.json"),
            dir.join("backups"),
            Store::default(),
            std::sync::Arc::new(crate::input::NoInput),
            std::sync::Arc::new(|_: &str, _| {}),
        )
    };
    let first = soft();
    let run = first.session;
    assert_ne!(run, 0);
    let worker = Worker::spawn(open, Some(first), None, None);
    tauri::async_runtime::block_on(async {
        let route = |session: u64| worker.soft_or_mouse_in(session, |_, _| Ok("soft"), |_| Ok("mouse"));
        assert_eq!(route(run).await.unwrap(), "soft");
        assert!(route(0).await.is_err(), "an onboard edit never lands in software mode");

        worker.session(|s| s.stop_software()).await.unwrap();
        assert!(route(run).await.is_err(), "a software edit never lands onboard");
        let onboard = worker.session(|s| Ok(s.token())).await.unwrap();
        assert_eq!(route(onboard).await.unwrap(), "mouse");

        // Off and on again is a new run: the old run's edit is still refused.
        let second = soft();
        let next = second.session;
        worker.session(move |s| Ok(s.soft = Some(second))).await.unwrap();
        assert!(route(run).await.is_err());
        assert_eq!(route(next).await.unwrap(), "soft");
        worker.session(|s| s.stop_software()).await.unwrap();
        assert!(route(onboard).await.is_err(), "onboard token expired across a round trip");
    });
}

#[test]
fn restoring_a_backup_leaves_buttons_it_would_point_at_a_macro() {
    let mut m = mouse();
    let mut s = sample().settings();
    let before = s.buttons[5];
    s.buttons[5] = Binding::Macro { sector: 7, offset: CODE_AT };
    s.dpi_stages[0] = 400;
    // Macro numbers get reused, so "sector 7" in an old backup may be a different macro now.
    let report = m.restore_profile(1, &sample().with_settings(&s).unwrap(), no_backup).unwrap();
    assert_eq!(report.kept_macro_buttons, 1);
    let now = m.read_profile(1).unwrap().settings();
    assert_eq!(now.buttons[5], before, "kept its current setting");
    assert_eq!(now.dpi_stages[0], 400, "the rest is restored");
}

#[test]
fn unknown_active_profile_never_forces_a_profile_switch() {
    let mut m = mouse();
    m.hidpp.transport_mut().current = 2;
    m.hidpp.transport_mut().fail_active_read = true;
    let mut s = sample().settings();
    s.dpi_stages[0] = 400;
    let report = m.restore_profile(1, &sample().with_settings(&s).unwrap(), no_backup).unwrap();
    assert!(report.reload_failed && !report.reloaded);
    assert_eq!(m.hidpp.transport_mut().current, 2);
}
