//! In-process smoke for the core desktop view.
//!
//! This is the cheap middle layer of the pyramid: a real `TvApp` window, real
//! GPUI layout and paint, and a real pointer click on the shell rail. It does
//! not open an OS window, launch a helper, or contact a TV.

use crate::{TvApp, studio, theme};
use gpui::{TestAppContext, VisualTestContext, px, size};

#[gpui::test]
fn desktop_home_paints_and_opens_settings(cx: &mut TestAppContext) {
    cx.update(theme::install);
    let window = cx.add_window(|window, cx| {
        TvApp::with_access(window, cx, crate::runtime::DeviceAccess::Offline)
    });
    let view = window.root(cx).unwrap();
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    cx.simulate_resize(size(px(1280.), px(800.)));
    cx.run_until_parked();

    // Skip onboarding: this smoke is about the steady-state shell and Home.
    cx.update(|_, cx| {
        view.update(cx, |v, cx| {
            v.onboarded = true;
            v.onboarding_forced = false;
            v.studio.page = studio::Page::Home;
            cx.notify();
        });
    });
    cx.run_until_parked();

    assert!(
        cx.debug_bounds("home-overview").is_some(),
        "the Home overview must be mounted and laid out"
    );
    let quads = cx.update(|window, cx| {
        window.draw(cx).clear(cx);
        window.painted_quads().len()
    });
    assert!(
        quads >= 10,
        "the desktop shell must paint real UI, got {quads} quads"
    );

    let settings = cx
        .debug_bounds("nav-Settings")
        .expect("the shell rail must expose Settings");
    cx.simulate_click(settings.center(), Default::default());
    cx.run_until_parked();

    assert!(
        cx.update(|_, cx| view.read(cx).settings),
        "clicking the rail must open Settings"
    );
    assert!(
        cx.debug_bounds("settings-page").is_some(),
        "the Settings page must paint"
    );

    // The standalone Appearance switch must keep a usable target and be
    // reachable through the same focus traversal that Tab uses. Do not toggle
    // it: this smoke must not persist window preferences.
    #[cfg(target_os = "windows")]
    {
        let bar = cx
            .debug_bounds("appearance-blur-control")
            .expect("Appearance blur switch");
        assert!(bar.size.width >= px(24.) && bar.size.height >= px(24.));
        let mut reached_switch = false;
        for _ in 0..80 {
            cx.simulate_keystrokes("tab");
            cx.run_until_parked();
            cx.update(|window, cx| window.draw(cx).clear(cx));
            let bar = cx
                .debug_bounds("appearance-blur-control")
                .expect("mounted Appearance switch");
            reached_switch = cx.update(|window, _cx| {
                let scale = window.scale_factor();
                let expected: gpui::Hsla = gpui::rgb(theme::pal().focus).into();
                let scene = window.painted_scene();
                // Settings is rendered into a GPUI scroll layer, not the root scene.
                scene
                    .quads
                    .iter()
                    .chain(
                        scene
                            .layers
                            .frames
                            .iter()
                            .filter_map(|layer| layer.content.scene())
                            .flat_map(|layer| layer.quads.iter()),
                    )
                    .any(|quad| {
                        let ink = quad.border_color;
                        quad.bounds.contains(&bar.center().scale(scale))
                            && quad.bounds.size.width <= (bar.size.width + px(8.)).scale(scale)
                            && quad.bounds.size.height <= (bar.size.height + px(8.)).scale(scale)
                            && quad.border_widths.top > px(0.).scale(scale)
                            && (ink.h - expected.h).abs() < 0.001
                            && (ink.s - expected.s).abs() < 0.001
                            && (ink.l - expected.l).abs() < 0.001
                            && ink.a > 0.
                    })
            });
            if reached_switch {
                break;
            }
        }
        assert!(
            reached_switch,
            "Tab traversal must visibly focus the Appearance switch"
        );
    }
}
