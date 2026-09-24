use noriba_config::crash_report::*;
use noriba_gui::crash::action_history::ActionHistoryRing;

#[test]
fn push_disabled_does_not_grow_buffer() {
    let ring = ActionHistoryRing::new();
    // enabled defaults to false
    for _ in 0..50 {
        ring.push(ActionKind::KeyDown { vk: 65 });
    }
    let snap = ring.drain_snapshot();
    assert!(snap.is_empty());
}

#[test]
fn push_enabled_grows_up_to_cap() {
    let ring = ActionHistoryRing::new();
    ring.set_enabled(true);
    for i in 0..200 {
        ring.push(ActionKind::KeyDown { vk: i as u32 });
    }
    let snap = ring.drain_snapshot();
    assert_eq!(snap.len(), 100); // cap
    // Newest 100 kept (vk 100..200)
    assert_eq!(snap[0].kind, ActionKind::KeyDown { vk: 100 });
    assert_eq!(snap[99].kind, ActionKind::KeyDown { vk: 199 });
}

#[test]
fn timestamp_offset_is_monotonically_increasing() {
    let ring = ActionHistoryRing::new();
    ring.set_enabled(true);
    ring.push(ActionKind::KeyDown { vk: 1 });
    std::thread::sleep(std::time::Duration::from_millis(10));
    ring.push(ActionKind::KeyDown { vk: 2 });
    let snap = ring.drain_snapshot();
    assert!(snap[1].timestamp_offset_ms > snap[0].timestamp_offset_ms);
}

#[test]
fn all_action_kinds_serializable() {
    // Verify each ActionKind variant we push at runtime is Serialize/Deserialize
    let kinds = vec![
        ActionKind::KeyDown { vk: 65 },
        ActionKind::Click {
            widget_id: "mouse:Left@(10,20)".into(),
        },
        ActionKind::ModalOpen {
            modal_kind: "NewProject".into(),
        },
        ActionKind::ModalClose,
        ActionKind::TerminalSwitch {
            tid: "tid-1".into(),
        },
        ActionKind::ProjectSwitch {
            pid: "pid-1".into(),
        },
        ActionKind::Dispatch {
            action_variant: "NewTerminal".into(),
        },
    ];
    for k in kinds {
        let json = serde_json::to_string(&k).unwrap();
        let _: ActionKind = serde_json::from_str(&json).unwrap();
    }
}
