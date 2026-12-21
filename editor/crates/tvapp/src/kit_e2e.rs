//! Bounded loopback-only control smoke support; no system input or TV operations.
use super::*;
use std::cell::RefCell;
thread_local! {
    static BOUNDS: RefCell<std::collections::BTreeMap<String, [f32; 4]>> = RefCell::default();
    static INPUTS: RefCell<std::collections::BTreeMap<String, serde_json::Value>> = RefCell::default();
}
pub fn input_probe(id: &str, value: &str, focused: bool, event: Option<String>) {
    if !crate::e2e::enabled() {
        return;
    }
    INPUTS.with_borrow_mut(|items| {
        let prior = items.get(id).and_then(|v| v.get("event")).cloned();
        items.insert(id.into(), serde_json::json!({"value":value,"focused":focused,"event":event.map(serde_json::Value::String).or(prior)}));
    });
}
pub fn bounds_probe(id: SharedString) -> impl IntoElement {
    canvas(
        move |bounds, _, _| {
            BOUNDS.with_borrow_mut(|items| {
                items.insert(
                    id.to_string(),
                    [
                        bounds.left().into(),
                        bounds.top().into(),
                        bounds.size.width.into(),
                        bounds.size.height.into(),
                    ],
                );
            });
        },
        |_, _, _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}
impl TvApp {
    pub(super) fn kit_command(
        &mut self,
        verb: &str,
        rest: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> String {
        match verb {
            // Fixture setup only: preserve the production Save/data path while
            // subsequent picker changes use simulated TV data. Startup discovery
            // may still be finishing, so never replace a busy runtime.
            "kit-demo" => {
                if self.runtime.state().busy {
                    return "fixture-waiting-for-idle".into();
                }
                self.runtime.set_demo(true);
                if !self.runtime.state().demo {
                    return "fixture-waiting-for-idle".into();
                }
                self.runtime.demo_stage(Phase::Found);
                self.poll_preview();
                self.onboarded = true;
                self.studio.page = studio::Page::Home;
                cx.notify();
                "demo-fixture-ready".into()
            }
            "kit-state" => serde_json::json!({
                "popup": gpui_base::GlobalState::is_in_deferred_context(cx),
                "demo": self.runtime.state().demo,
                "section": self.designer.tab.label(),
                "picker": self.designer.picker,
                "selected": self.designer.editor.as_ref().and_then(|e| e.selected.as_deref()),
                "cleanup_run": self.studio.run.is_some(),
                "document": self.designer.editor.as_ref().map(|e| e.doc()),
                "bounds": BOUNDS.with_borrow(|v| v.clone()),
                "inputs": INPUTS.with_borrow(|v| v.clone()),
                "focus_context": format!("{:?}", window.context_stack()),
                "app_scroll": {
                    "offset": f32::from(self.designer.app_scroll.offset().y),
                    "max": f32::from(self.designer.app_scroll.max_offset().y),
                    "inspector_offset": f32::from(self.inspector_scroll.offset().y),
                    "bounds": [
                        f32::from(self.designer.app_scroll.bounds().left()),
                        f32::from(self.designer.app_scroll.bounds().top()),
                        f32::from(self.designer.app_scroll.bounds().size.width),
                        f32::from(self.designer.app_scroll.bounds().size.height),
                    ],
                },
            })
            .to_string(),
            // Clear historical geometry, then require newly painted probes before
            // sending window-targeted input after a responsive layout transition.
            "kit-layout" => {
                BOUNDS.with_borrow_mut(|v| v.clear());
                cx.notify();
                "layout-requested".into()
            }
            "kit-show" => {
                let parts = rest.split_whitespace().collect::<Vec<_>>();
                if parts.len() != 3 {
                    return "kit-show design widget-or-none tab".into();
                }
                if self.designer.dirty() {
                    return "save or undo existing edits before kit-show".into();
                }
                let Some(tab) = designer::Tab::ALL
                    .into_iter()
                    .find(|t| t.label().eq_ignore_ascii_case(parts[2]))
                else {
                    return "unknown tab".into();
                };
                if !self.designer.open_built_in(parts[0]) {
                    return "unknown built-in design".into();
                }
                self.designer
                    .editor
                    .as_mut()
                    .unwrap()
                    .select((parts[1] != "none").then(|| parts[1].to_string()));
                self.focus.focus(window, cx);
                self.designer.tab = tab;
                self.studio.page = studio::Page::Designer;
                self.inspector_scroll.set_offset(point(px(0.), px(0.)));
                BOUNDS.with_borrow_mut(|v| v.clear());
                cx.notify();
                "shown".into()
            }
            "kit-scroll" | "kit-wheel" => {
                let values = rest
                    .split_whitespace()
                    .filter_map(|s| s.parse::<f32>().ok())
                    .collect::<Vec<_>>();
                let expected = if verb == "kit-wheel" { 4 } else { 3 };
                if values.len() != expected || values.iter().any(|v| !v.is_finite()) {
                    return "kit-scroll x y delta_y; kit-wheel x y delta_x delta_y".into();
                }
                let position = point(px(values[0]), px(values[1]));
                let delta = if verb == "kit-wheel" {
                    point(px(values[2].clamp(-2000., 2000.)), px(values[3].clamp(-2000., 2000.)))
                } else {
                    point(px(0.), px(values[2].clamp(-2000., 2000.)))
                };
                window.defer(cx, move |window, cx| {
                    window.dispatch_event(
                        PlatformInput::Scroll(ScrollEvent {
                            position,
                            delta: ScrollDelta::Pixels(delta),
                            modifiers: Modifiers::none(),
                            touch_phase: TouchPhase::Moved,
                            source: Default::default(),
                        }),
                        cx,
                    );
                });
                "scrolled".into()
            }
            "kit-key" => {
                let Ok(keystroke) = Keystroke::parse_with_os(rest, cx.platform_info().os) else {
                    return "bad key".into();
                };
                window.defer(cx, move |window, cx| {
                    window.dispatch_event(
                        PlatformInput::KeyDown(KeyDownEvent {
                            keystroke: keystroke.clone(),
                            is_held: false,
                            prefer_character_input: false,
                        }),
                        cx,
                    );
                    window.dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke }), cx);
                });
                "key-dispatched".into()
            }
            _ => "unknown Kit smoke command".into(),
        }
    }
}
