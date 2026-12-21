//! Development-only native captures of the Designer: the gallery and every
//! built-in design on both surfaces, written as PNGs for review. No TV I/O.
use super::*;
use std::path::PathBuf;

/// (file name, design id or "", surface, selected widget, inspector tab, scroll offset)
fn frames() -> Vec<(
    String,
    String,
    &'static str,
    Option<&'static str>,
    designer::Tab,
    f32,
)> {
    let mut out = vec![(
        "gallery".to_string(),
        String::new(),
        "home",
        None,
        designer::Tab::Widget,
        0.,
    )];
    let picks = [
        ("broadsheet", "masthead", designer::Tab::Type),
        ("departures", "board", designer::Tab::Widget),
        ("bauhaus", "wordclock", designer::Tab::Colors),
        ("ma", "time", designer::Tab::Motion),
        ("terminal", "clock", designer::Tab::Type),
        ("sunroom", "window", designer::Tab::Scene),
        ("marquee", "posters", designer::Tab::Widget),
    ];
    for (id, widget, tab) in picks {
        out.push((
            format!("{id}-home"),
            id.into(),
            "home",
            Some(widget),
            tab,
            0.,
        ));
        out.push((
            format!("{id}-screensaver"),
            id.into(),
            "screensaver",
            None,
            designer::Tab::Layers,
            0.,
        ));
    }
    out.push((
        "departures-props".into(),
        "departures".into(),
        "home",
        Some("cities"),
        designer::Tab::Widget,
        -1100.,
    ));
    // The controls added by the Designer usability pass.
    out.push((
        "ma-dock-picker".into(),
        "ma".into(),
        "home",
        Some("line"),
        designer::Tab::Widget,
        0.,
    ));
    out.push((
        "departures-applist".into(),
        "departures".into(),
        "home",
        Some("board"),
        designer::Tab::Widget,
        0.,
    ));
    out.push((
        "ma-weather-props".into(),
        "ma".into(),
        "home",
        Some("air"),
        designer::Tab::Widget,
        -900.,
    ));
    out.push((
        "ma-location".into(),
        "ma".into(),
        "home",
        None,
        designer::Tab::Design,
        -150.,
    ));
    out.push((
        "ma-motif-cards".into(),
        "ma".into(),
        "home",
        None,
        designer::Tab::Design,
        -1500.,
    ));
    out
}

pub fn start(handle: WindowHandle<TvApp>, directory: PathBuf, cx: &mut App) {
    cx.spawn(async move |cx| {
        std::fs::create_dir_all(&directory).expect("designer capture directory");
        cx.background_executor()
            .timer(Duration::from_millis(200))
            .await;
        cx.update_window(handle.into(), |_, window, cx| {
            if let Some(size) = dev_capture::logical_viewport() {
                window.resize(size);
            }
            window.dispatch_action(Box::new(DemoFound), cx);
            window.draw(cx).clear(cx);
        })
        .expect("capture window");
        handle
            .update(cx, |_, _, _| {
                println!(
                    "Designer font families: {:?}",
                    designer_canvas::registered_families()
                )
            })
            .unwrap();
        for (name, design, surface, widget, tab, scroll) in frames() {
            cx.update_window(handle.into(), |_, window, cx| {
                window.dispatch_action(
                    Box::new(designer::DesignerOpen {
                        design: design.clone(),
                    }),
                    cx,
                );
            })
            .unwrap();
            handle
                .update(cx, |view, _, cx| {
                    if let Some(editor) = view.designer.editor.as_mut() {
                        editor.set_surface(surface);
                        editor.select(widget.map(String::from));
                        if name == "ma-location" {
                            // Screenshot-only: show a filled location and its resolved place.
                            editor.set_location_place(
                                "New York",
                                40.7128,
                                -74.006,
                                "fahrenheit",
                            );
                        }
                    }
                    view.designer.tab = tab;
                    view.inspector_scroll
                        .set_offset(point(px(0.), px(scroll)));
                    view.designer.guides = true;
                    cx.notify();
                })
                .unwrap();
            for _ in 0..12 {
                cx.background_executor()
                    .timer(Duration::from_millis(16))
                    .await;
                cx.update_window(handle.into(), |_, window, cx| window.draw(cx).clear(cx))
                    .unwrap();
            }
            cx.update_window(handle.into(), |_, window, cx| {
                window.draw(cx).clear(cx);
                let image = window.render_to_image().expect("native readback");
                let path = directory.join(format!("designer-{name}.png"));
                image.save(&path).expect("save designer frame");
                println!(
                    "Designer capture: {} · {}x{}",
                    path.display(),
                    image.width(),
                    image.height()
                );
            })
            .unwrap();
        }
        // The Motif card editor lives on the Home screen, so capture that page too.
        cx.update_window(handle.into(), |_, window, cx| {
            window.dispatch_action(
                Box::new(Navigate {
                    page: studio::Page::HomeScreen,
                }),
                cx,
            );
            window.draw(cx).clear(cx);
        })
        .unwrap();
        for _ in 0..16 {
            cx.background_executor()
                .timer(Duration::from_millis(16))
                .await;
            cx.update_window(handle.into(), |_, window, cx| window.draw(cx).clear(cx))
                .unwrap();
        }
        cx.update_window(handle.into(), |_, window, cx| {
            window.draw(cx).clear(cx);
            let image = window.render_to_image().expect("native readback");
            let path = directory.join("designer-motif-cards-home.png");
            image.save(&path).expect("save designer frame");
            println!(
                "Designer capture: {} · {}x{}",
                path.display(),
                image.width(),
                image.height()
            );
        })
        .unwrap();
        cx.update(|cx| cx.quit());
    })
    .detach();
}
