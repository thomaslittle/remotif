//! Radar widget settings. The launcher reads `mode`, `overlays`, `basemap` and
//! `timelineSeconds`; location, attribution and freshness are fixed and stated here
//! instead of offering controls that would write props nothing reads.
use super::*;
use tvadb::design::{
    RADAR_BASEMAPS, RADAR_DEFAULT_BASEMAP, RADAR_DEFAULT_OVERLAYS, RADAR_DEFAULT_TIMELINE_SECONDS,
    RADAR_OVERLAYS, RADAR_SCAN_STALE_MS, RADAR_TIMELINE_MAX_SECONDS, RADAR_TIMELINE_MIN_SECONDS,
};

const RADAR_ATTRIBUTION: &str = "Radar: LibreWXR (CC BY 4.0; Italy DPC data CC BY-SA 4.0) | Map: OpenFreeMap © OpenMapTiles, data from OpenStreetMap | Lightning: NOAA GOES-R GLM";

/// The overlays a radar widget actually draws: an explicit list when present, otherwise the
/// schema defaults. Unknown entries are ignored so a malformed document cannot desync the UI.
fn overlays_of(widget: &Value) -> Vec<String> {
    match widget["props"]["overlays"].as_array() {
        Some(items) => RADAR_OVERLAYS
            .iter()
            .filter(|overlay| items.iter().any(|item| item.as_str() == Some(*overlay)))
            .map(|overlay| (*overlay).to_string())
            .collect(),
        None => RADAR_DEFAULT_OVERLAYS
            .iter()
            .map(|overlay| (*overlay).to_string())
            .collect(),
    }
}

fn has_overlay(overlays: &[String], overlay: &str) -> bool {
    overlays.iter().any(|value| value == overlay)
}

/// Toggling rebuilds the list in schema order so the written JSON is stable.
fn toggle_overlay(current: &[String], overlay: &str, on: bool) -> Vec<String> {
    RADAR_OVERLAYS
        .iter()
        .filter(|candidate| {
            if *candidate == &overlay {
                on
            } else {
                has_overlay(current, candidate)
            }
        })
        .map(|candidate| (*candidate).to_string())
        .collect()
}

fn basemap_of(widget: &Value) -> String {
    widget["props"]["basemap"]
        .as_str()
        .filter(|value| RADAR_BASEMAPS.contains(value))
        .unwrap_or(RADAR_DEFAULT_BASEMAP)
        .to_string()
}

fn timeline_of(widget: &Value) -> u64 {
    widget["props"]["timelineSeconds"]
        .as_u64()
        .filter(|value| (RADAR_TIMELINE_MIN_SECONDS..=RADAR_TIMELINE_MAX_SECONDS).contains(value))
        .unwrap_or(RADAR_DEFAULT_TIMELINE_SECONDS)
}

fn product_note(mode: &str) -> &'static str {
    if mode == "velocity" {
        "Measured IEM single-station N0S storm-relative radial velocity: motion toward or away from the nearest NEXRAD station, not a full wind field. The overlay layers below are reflectivity-only."
    } else {
        "LibreWXR observed radar raster tiles rendered by MapLibre Native in dBZ, with a dark or light OpenFreeMap basemap. The compact card rests on the newest observation; Detail Up/Down also switches product."
    }
}

fn source_note(mode: &str) -> &'static str {
    if mode == "velocity" {
        "Velocity stays on the measured IEM N0S path. Storm-cell arrows use optical flow between reflectivity frames: they are motion estimates, not Doppler velocity, and are not shown in velocity mode."
    } else {
        "Storm-cell motion comes from optical flow between successive reflectivity frames, not Doppler radar; cells are detected on the latest observation only. Lightning marks approximate GOES GLM optical flash centroids from about the past five minutes, not precise ground strikes."
    }
}

pub(crate) fn radar_section(
    app: &mut TvApp,
    widget: &Value,
    cx: &mut Context<TvApp>,
) -> AnyElement {
    let id = widget["id"].as_str().unwrap_or_default().to_string();
    let mode = widget["props"]["mode"]
        .as_str()
        .unwrap_or("reflectivity")
        .to_string();
    let setting = id.clone();
    let product = app.designer_choice(
        &format!("radar:{id}:mode"),
        &mode,
        vec![
            ("reflectivity".to_string(), "Reflectivity".to_string()),
            ("velocity".to_string(), "Velocity".to_string()),
        ],
        cx,
        pick(move |this, value, cx| {
            let id = setting.clone();
            this.designer_edit(cx, |editor| {
                editor.set_prop(
                    &id,
                    "mode",
                    Some(json!(value)),
                    Some(&format!("prop:{id}:mode")),
                );
            });
        }),
    );

    let overlays = overlays_of(widget);
    let basemap = basemap_of(widget);
    let basemap_id = id.clone();
    let basemap_choice = app.designer_choice(
        &format!("radar:{id}:basemap"),
        &basemap,
        vec![
            ("dark".to_string(), "Dark".to_string()),
            ("positron".to_string(), "Positron".to_string()),
        ],
        cx,
        pick(move |this, value, cx| {
            let id = basemap_id.clone();
            this.designer_edit(cx, |editor| {
                editor.set_prop(
                    &id,
                    "basemap",
                    Some(json!(value)),
                    Some(&format!("prop:{id}:basemap")),
                );
            });
        }),
    );

    let timeline = timeline_of(widget);
    let timeline_id = id.clone();
    let timeline_choice = app.designer_choice(
        &format!("radar:{id}:timeline"),
        &timeline.to_string(),
        vec![
            ("1".to_string(), "1 s".to_string()),
            ("2".to_string(), "2 s".to_string()),
            ("3".to_string(), "3 s".to_string()),
        ],
        cx,
        pick(move |this, value, cx| {
            let Ok(seconds) = value.parse::<u64>() else {
                return;
            };
            let id = timeline_id.clone();
            this.designer_edit(cx, |editor| {
                editor.set_prop(
                    &id,
                    "timelineSeconds",
                    Some(json!(seconds)),
                    Some(&format!("prop:{id}:timelineSeconds")),
                );
            });
        }),
    );

    let location = match app.tv_weather() {
        Some((place, latitude, longitude, _, true)) => {
            let place = if place.is_empty() {
                "this TV".to_string()
            } else {
                place
            };
            format!("{place} ({latitude:.3}, {longitude:.3}) from this TV's weather location.")
        }
        Some((place, latitude, longitude, _, false)) => {
            let place = if place.is_empty() {
                "this TV".to_string()
            } else {
                place
            };
            format!(
                "{place} ({latitude:.3}, {longitude:.3}) is stored on this TV, but weather is off, so the card shows \"Set a location to view radar\"."
            )
        }
        None => "No TV weather location is stored. Set it for this TV; radar has no per-widget latitude/longitude prop and shows \"Set a location to view radar\" without one.".to_string(),
    };

    let mut sec = section("Radar")
        .child(ui::meta(
            "LibreWXR reflectivity rendered by MapLibre Native with a measured IEM velocity path. Network-backed; native review is required before applying.",
        ))
        .child(label_row("Product", product))
        .child(ui::meta(product_note(&mode)))
        .child(ui::divider())
        .child(label_row("Basemap", basemap_choice));

    let entity = cx.entity().downgrade();
    let overlay_labels = [
        ("cells", "Storm cells"),
        ("lightning", "Lightning (approximate)"),
        ("alerts", "NWS alerts"),
    ];
    for (overlay, label) in overlay_labels {
        let on = has_overlay(&overlays, overlay);
        let next = toggle_overlay(&overlays, overlay, !on);
        let widget_id = id.clone();
        let entity = entity.clone();
        sec = sec.child(
            c::toggle(
                SharedString::from(format!("radar:{id}:overlay:{overlay}")),
                label,
                on,
                true,
                move |_, _, cx| {
                    let _ = entity.update(cx, |this, cx| {
                        let id = widget_id.clone();
                        this.designer_edit(cx, |editor| {
                            editor.set_prop(
                                &id,
                                "overlays",
                                Some(json!(next.clone())),
                                Some(&format!("prop:{id}:overlays")),
                            );
                        });
                        cx.notify();
                    });
                },
            )
            .into_any_element(),
        );
    }
    sec = sec
        .child(ui::meta(
            "Overlays apply to reflectivity only. Storm-cell arrows are optical-flow motion, not Doppler velocity. Empty means no overlays.",
        ))
        .child(label_row("Timeline speed", timeline_choice));
    for (key, label, on) in [
        ("fullBleed", "Full-bleed map", widget["props"]["fullBleed"].as_bool().unwrap_or(false)),
        ("showHeader", "Built-in header", widget["props"]["showHeader"].as_bool().unwrap_or(true)),
        ("showLegend", "dBZ legend", widget["props"]["showLegend"].as_bool().unwrap_or(true)),
    ] {
        let widget_id = id.clone();
        sec = sec.child(label_row(
            label,
            app.designer_switch(
                format!("radar:{id}:{key}"),
                label,
                on,
                cx,
                move |this, cx| {
                    let id = widget_id.clone();
                    this.designer_edit(cx, |editor| {
                        editor.set_prop(
                            &id,
                            key,
                            Some(json!(!on)),
                            Some(&format!("prop:{id}:{key}")),
                        );
                    });
                },
            ),
        ));
    }
    sec = sec
        .child(ui::meta(
            "Full-bleed draws the map under the overlay for the whole card; turn off the built-in header when the design already carries its own label.",
        ))
        .child(ui::meta(format!(
            "Playback advances one observed frame per {timeline} second{}. The card itself rests on the newest observation.",
            if timeline == 1 { "" } else { "s" }
        )))
        .child(ui::divider())
        .child(ui::meta(format!("Location: {location}")))
        .child(ui::meta(source_note(&mode)))
        .child(ui::meta(format!(
            "Freshness: timestamps are source observation times, never fetch times. A latest observation at or older than {} minutes is labelled STALE; a failed refresh keeps the last good frames and marks them stale.",
            RADAR_SCAN_STALE_MS / 60_000
        )))
        .child(ui::meta(
            "The map viewport follows the TV location; there is no zoom prop. In detail, Left/Right scrubs observed frames and OK pauses or plays.",
        ))
        .child(ui::meta(format!("Attribution (required): {RADAR_ATTRIBUTION}")));
    sec.into_any_element()
}

#[cfg(test)]
mod tests {
    use super::{
        basemap_of, overlays_of, product_note, source_note, timeline_of, toggle_overlay,
        RADAR_ATTRIBUTION,
    };
    use serde_json::{json, Value};

    fn radar(props: Value) -> Value {
        json!({"id": "wx", "type": "radar", "props": props})
    }

    #[test]
    fn overlays_default_explicit_empty_and_stable_order() {
        assert_eq!(overlays_of(&radar(json!({}))), vec!["cells", "lightning"]);
        assert!(overlays_of(&radar(json!({"overlays": []}))).is_empty());
        assert_eq!(
            overlays_of(&radar(json!({"overlays": ["alerts", "cells"]}))),
            vec!["cells", "alerts"]
        );
        assert_eq!(
            toggle_overlay(
                &["cells".to_string(), "alerts".to_string()],
                "lightning",
                true
            ),
            vec!["cells", "lightning", "alerts"]
        );
        assert_eq!(
            toggle_overlay(
                &["cells".to_string(), "lightning".to_string()],
                "cells",
                false
            ),
            vec!["lightning"]
        );
    }

    #[test]
    fn basemap_and_timeline_fall_back_to_schema_defaults() {
        assert_eq!(basemap_of(&radar(json!({}))), "dark");
        assert_eq!(
            basemap_of(&radar(json!({"basemap": "positron"}))),
            "positron"
        );
        assert_eq!(basemap_of(&radar(json!({"basemap": "sepia"}))), "dark");
        assert_eq!(timeline_of(&radar(json!({}))), 1);
        assert_eq!(timeline_of(&radar(json!({"timelineSeconds": 3}))), 3);
        assert_eq!(timeline_of(&radar(json!({"timelineSeconds": 9}))), 1);
    }

    #[test]
    fn copy_never_calls_optical_flow_doppler() {
        for mode in ["reflectivity", "velocity"] {
            for text in [product_note(mode), source_note(mode), RADAR_ATTRIBUTION] {
                let lower = text.to_lowercase();
                if lower.contains("doppler") {
                    assert!(lower.contains("not doppler"), "{text}");
                }
            }
        }
        assert!(RADAR_ATTRIBUTION.contains("CC BY 4.0"));
        assert!(RADAR_ATTRIBUTION.contains("CC BY-SA 4.0"));
        assert!(RADAR_ATTRIBUTION.contains("OpenStreetMap"));
    }
}
