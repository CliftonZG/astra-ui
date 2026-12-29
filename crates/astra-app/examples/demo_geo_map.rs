//! Live Demo: Interactive GIS & Geodesic Route Map.
//!
//! Switch between global corridors (SE Asia Hub, Trans-Pacific, Europe Rail)
//! and adjust zoom padding to inspect geodesic great-circle routes.
//!
//! Run with:
//! `cargo run -p astra-app --example demo_geo_map`

use astra::prelude::*;
use astra::ui_widgets::domain::geo::LatLon;
use astra::ui_widgets::geo_map::{geo_map_view, MapRoute, MapViewport, MapWaypoint};
use astra_app::{run_app, AppConfig};
use astra_style_layout::{Color, ThemeTokens};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Corridor {
    SeAsia,
    TransPacific,
    Europe,
}

fn corridor_data(c: Corridor) -> (&'static str, Vec<MapWaypoint>, Vec<MapRoute>) {
    match c {
        Corridor::SeAsia => {
            let sg = LatLon { lat: 1.3521, lon: 103.8198 };
            let bkk = LatLon { lat: 13.7563, lon: 100.5018 };
            let hkg = LatLon { lat: 22.3193, lon: 114.1694 };
            let tyo = LatLon { lat: 35.6762, lon: 139.6503 };
            (
                "SE Asia & East Asia Air Corridor",
                vec![
                    MapWaypoint::new("Singapore", sg.lat, sg.lon),
                    MapWaypoint::new("Bangkok", bkk.lat, bkk.lon),
                    MapWaypoint::new("Hong Kong", hkg.lat, hkg.lon),
                    MapWaypoint::new("Tokyo", tyo.lat, tyo.lon),
                ],
                vec![
                    MapRoute { from: sg, to: bkk, color: Some(Color::rgba(0.28, 0.82, 0.56, 1.0)) },
                    MapRoute { from: sg, to: hkg, color: Some(Color::rgba(0.32, 0.68, 0.98, 1.0)) },
                    MapRoute { from: hkg, to: tyo, color: Some(Color::rgba(0.96, 0.72, 0.24, 1.0)) },
                ],
            )
        }
        Corridor::TransPacific => {
            let sin = LatLon { lat: 1.3521, lon: 103.8198 };
            let sfo = LatLon { lat: 37.7749, lon: -122.4194 };
            let sea = LatLon { lat: 47.6062, lon: -122.3321 };
            (
                "Trans-Pacific Great-Circle Routes",
                vec![
                    MapWaypoint::new("Singapore", sin.lat, sin.lon),
                    MapWaypoint::new("San Francisco", sfo.lat, sfo.lon),
                    MapWaypoint::new("Seattle", sea.lat, sea.lon),
                ],
                vec![
                    MapRoute { from: sin, to: sfo, color: Some(Color::rgba(0.36, 0.76, 1.0, 1.0)) },
                    MapRoute { from: sfo, to: sea, color: Some(Color::rgba(0.94, 0.48, 0.36, 1.0)) },
                ],
            )
        }
        Corridor::Europe => {
            let lon = LatLon { lat: 51.5074, lon: -0.1278 };
            let par = LatLon { lat: 48.8566, lon: 2.3522 };
            let zrh = LatLon { lat: 47.3769, lon: 8.5417 };
            let ber = LatLon { lat: 52.5200, lon: 13.4050 };
            (
                "European High-Speed Rail Corridor",
                vec![
                    MapWaypoint::new("London", lon.lat, lon.lon),
                    MapWaypoint::new("Paris", par.lat, par.lon),
                    MapWaypoint::new("Zurich", zrh.lat, zrh.lon),
                    MapWaypoint::new("Berlin", ber.lat, ber.lon),
                ],
                vec![
                    MapRoute { from: lon, to: par, color: Some(Color::rgba(0.42, 0.86, 0.62, 1.0)) },
                    MapRoute { from: par, to: zrh, color: Some(Color::rgba(0.32, 0.68, 0.98, 1.0)) },
                    MapRoute { from: zrh, to: ber, color: Some(Color::rgba(0.96, 0.68, 0.28, 1.0)) },
                ],
            )
        }
    }
}

fn main() {
    let corridor = signal(Corridor::SeAsia);
    let pad_deg = signal(6.0_f64);

    let cfg = AppConfig::default()
        .title("Astra UI — Interactive GIS & Geodesic Map Demo")
        .size(980.0, 620.0);

    run_app(cfg, move || {
        let theme = ThemeTokens::dark();
        let active = corridor.get();
        let pad = pad_deg.get();
        let (title, waypoints, routes) = corridor_data(active);

        let coords: Vec<LatLon> = waypoints.iter().map(|w| w.coord).collect();
        let mut vp = MapViewport::fit(&coords);
        vp.min_lat -= pad;
        vp.max_lat += pad;
        vp.min_lon -= pad;
        vp.max_lon += pad;

        let total_km: f64 = routes.iter().map(|r| r.from.distance_km(r.to)).sum();

        let controls = HStack::new(8.0)
            .push(
                button("SE Asia")
                    .style(if active == Corridor::SeAsia { ButtonStyle::Primary } else { ButtonStyle::Ghost })
                    .selected(active == Corridor::SeAsia)
                    .on_click(move || corridor.set(Corridor::SeAsia)),
            )
            .push(
                button("Trans-Pacific")
                    .style(if active == Corridor::TransPacific { ButtonStyle::Primary } else { ButtonStyle::Ghost })
                    .selected(active == Corridor::TransPacific)
                    .on_click(move || corridor.set(Corridor::TransPacific)),
            )
            .push(
                button("Europe Rail")
                    .style(if active == Corridor::Europe { ButtonStyle::Primary } else { ButtonStyle::Ghost })
                    .selected(active == Corridor::Europe)
                    .on_click(move || corridor.set(Corridor::Europe)),
            )
            .push(
                button("Zoom In")
                    .style(ButtonStyle::Secondary)
                    .on_click(move || pad_deg.update(|p| *p = (*p - 3.0).clamp(0.0, 24.0))),
            )
            .push(
                button("Zoom Out")
                    .style(ButtonStyle::Secondary)
                    .on_click(move || pad_deg.update(|p| *p = (*p + 3.0).clamp(0.0, 24.0))),
            );

        let map = geo_map_view(&theme, "geo_map_live", 920.0, 440.0, vp, waypoints, routes);

        VStack::new(12.0)
            .push(Text::new(format!("{title} • Total geodesic distance: {total_km:.0} km")).font_size(14.0))
            .push(controls)
            .push(map)
            .pad(16.0)
    });
}
