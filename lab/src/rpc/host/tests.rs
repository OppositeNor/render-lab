use super::*;
use crate::rpc::image::Format;

fn read(target: &str) -> ReadRequest {
    ReadRequest {
        name: target.into(),
        target: Target::parse(target).unwrap(),
        format: Format::Png,
        max_side: None,
    }
}

#[test]
fn on_the_homepage_what_needs_a_viewer_is_not_open() {
    let mut state = Waits::default();
    let mut host = Context::clock(None, &mut state);
    assert!(host.investigation().is_none());
    for answer in [host.step(1), host.read(read("frame"))] {
        let error = answer.err().expect("refused");
        assert_eq!(error.code, code::APP_NOT_OPEN);
    }
    assert!(host.complete_open(0).is_none());
    assert!(state.home_message().is_none());
}

#[test]
fn the_window_refuses_a_second_gpu_process_and_reload() {
    let mut state = Waits::default();
    let host = Context::clock(None, &mut state);
    for method in ["experiment", "selftest", "reload"] {
        assert!(host.unavailable(method).is_some(), "{method}");
    }
    for method in ["open", "step", "read", "values.set", "graph"] {
        assert!(host.unavailable(method).is_none(), "{method}");
    }
}

#[test]
fn leaving_the_viewer_answers_its_waiting_reads_and_steps_moved_on() {
    let mut state = Waits::default();

    let asked = Asked {
        frame: 900,
        instance: 7,
        viewer: state.viewer,
    };
    state.reads = 2;
    state.drawn = Some(Drawn {
        rgba: vec![0; 4],
        size: [1, 1],
        frame: 901,
    });
    state.left_viewer(None);
    assert!(state.drawn.is_none());
    let mut host = Context::clock(None, &mut state);
    // One client left. The others get their refusals on the homepage.
    host.finish_read();
    for answer in [
        host.complete_read(asked, &read("frame")),
        host.complete_step(asked, 2, &json!({})),
    ] {
        let error = answer.unwrap().unwrap_err();
        assert_eq!(error.data.unwrap()["kind"], "moved-on");
    }
    assert_eq!(state.reads, 0);
}

#[test]
fn frames_count_from_the_call_and_keep_the_answer() {
    let asked = Asked {
        frame: 9,
        instance: 7,
        viewer: 1,
    };
    let result = json!({"rendered":2});
    assert!(asked.step(10, 2, &result).is_none());
    assert_eq!(
        asked.step(11, 2, &result),
        Some(json!({"rendered":2,"frame":11}))
    );
}

fn request_open(state: &mut Waits) -> u64 {
    let mut host = Context::clock(None, state);
    let reply = host
        .open(OpenRequest {
            investigation: crate::values::tests::test_investigation(),
            demo: None,
            width: 320,
            height: 180,
            ui_scale: 1.,
            source: crate::viewer::Source::Agent(None),
        })
        .unwrap();
    let Reply::Later(Pending::Open { generation }) = reply else {
        panic!("navigation should wait")
    };
    generation
}

#[test]
fn an_open_left_behind_by_the_window_is_refused_but_navigation_still_waits() {
    let mut state = Waits::default();
    let first = request_open(&mut state);
    let next = request_open(&mut state);
    let mut host = Context::clock(None, &mut state);
    let error = host.complete_open(first).unwrap().unwrap_err();
    assert_eq!(error.data.unwrap()["kind"], "moved-on");
    host.forget_open(first);
    assert!(host.complete_open(next).is_none());
    assert!(state.home_message().is_some());
    let error = Context::clock(None, &mut state)
        .complete_open(next)
        .unwrap()
        .unwrap_err();
    assert_eq!(error.data.unwrap()["kind"], "moved-on");
}

#[test]
fn a_failed_open_reports_the_load_error() {
    let mut state = Waits::default();
    let generation = request_open(&mut state);
    state.home_message();
    state.left_viewer(Some("test failure"));
    let error = Context::clock(None, &mut state)
        .complete_open(generation)
        .unwrap()
        .unwrap_err();
    assert_eq!(error.code, code::APP_LOAD_FAILED);
    assert!(error.message.contains("test failure"));
}

#[test]
fn stepped_frames_have_to_be_requested() {
    let mut runtime = Runtime::default();
    let mut host = Context::stepped(&mut runtime);
    let error = host.wait_frames(1, json!({})).err().unwrap();
    assert_eq!(error.code, code::APP_UNAVAILABLE);
    assert!(host.unavailable("reload").is_none());
}

#[test]
fn a_local_viewer_failure_does_not_belong_to_the_displaced_request() {
    let mut state = Waits::default();
    let displaced = request_open(&mut state);
    assert!(state.choose_navigation(true).is_none());
    state.left_viewer(Some("local viewer failed"));
    let error = Context::clock(None, &mut state)
        .complete_open(displaced)
        .unwrap()
        .unwrap_err();
    assert_eq!(error.data.unwrap()["kind"], "moved-on");
    assert!(!error.message.contains("local viewer failed"));
    let next = request_open(&mut state);
    assert!(state.choose_navigation(false).is_some());
    state.left_viewer(Some("agent viewer failed"));
    let error = Context::clock(None, &mut state)
        .complete_open(next)
        .unwrap()
        .unwrap_err();
    assert_eq!(error.code, code::APP_LOAD_FAILED);
}

#[test]
fn waiting_clients_share_the_next_frame_until_the_last_read_finishes() {
    crate::investigation::scoped(crate::values::tests::test_investigation(), || {
        let mut app = Viewer::for_clock_test();
        let mut state = Waits::default();
        let asked = Asked::now(&app, state.viewer);
        state.reads = 2;
        let request = read("frame");
        state.drawn = Some(Drawn {
            rgba: vec![0; 4],
            size: [1, 1],
            frame: asked.frame,
        });
        for _ in 0..2 {
            assert!(
                Context::clock(Some(&mut app), &mut state)
                    .complete_read(asked, &request)
                    .is_none()
            );
        }
        assert_eq!(state.reads, 2);
        state.drawn.as_mut().unwrap().frame += 1;
        for remaining in [1, 0] {
            let result = Context::clock(Some(&mut app), &mut state)
                .complete_read(asked, &request)
                .unwrap()
                .unwrap();
            assert_eq!(result["frame"], asked.frame + 1);
            assert_eq!(result["width"], 1);
            assert_eq!(state.reads, remaining);
            assert_eq!(state.drawn.is_some(), remaining != 0);
        }
    });
}
