
use super::*;

#[test]
fn windows_lay_out_the_viewer() {
    use windows::{Dock, Shown, WindowId};
    let base = Layout::new(1920, 1080);
    let all = Shown {
        scene: false,
        controls: true,
        panel: true,
        wide: false,
    };
    // The default: the controls docked below, the panel on the right, the viewport between.
    let l = base.with_windows(&ViewerLayout::default(), all);
    let (panel, controls) = (
        l.window(WindowId::Panel).unwrap(),
        l.window(WindowId::Controls).unwrap(),
    );
    assert_eq!((l.panel, l.captions), (panel.body, controls.body));
    assert_eq!(l.viewport.max.x, panel.frame.min.x - windows::GAP);
    assert_eq!(l.viewport.max.y, controls.frame.min.y - windows::GAP);
    assert!(
        l.panel_shown
            && l.content.contains_rect(panel.frame)
            && !l.content.intersects(controls.frame)
    );
    // Without the panel (nothing to show), the viewport takes its room; a floating panel takes none.
    let hidden = l.for_panel(false);
    assert!(
        !hidden.panel_shown
            && hidden.window(WindowId::Panel).is_none()
            && hidden.viewport.max.x == l.area.max.x
    );
    let mut user = ViewerLayout::default();
    user.window_mut(WindowId::Panel).dock = Dock::Float;
    let floating = base.with_windows(&user, all);
    assert_eq!(floating.viewport.max.x, floating.area.max.x);
    assert!(
        floating
            .viewport
            .contains_rect(floating.window(WindowId::Panel).unwrap().frame)
    );
    // A playing timeline: no controls; the captions keep their band, as in a recording.
    let playing = base.with_windows(
        &ViewerLayout::default(),
        Shown {
            controls: false,
            ..all
        },
    );
    assert_eq!(playing.captions, base.captions);
    assert!(playing.viewport.max.y <= base.captions.min.y);
}
