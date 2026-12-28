//! Plan 9-inspired **`plumber` Pattern-Based Cross-Widget Router**.
//!
//! Instead of wiring bespoke click callbacks on every text span, table cell, log
//! entry, or diagram label, clicking any token sends it through [`Plumber::plumb`].
//! Prioritized [`PlumbRule`]s parse coordinates, `file:line:col` links, `#hex`
//! colors, equations, or URLs into typed [`PlumbPayload`]s and dispatch them to
//! the registered destination widget or tool.

use astra_style_layout::Color;
use std::collections::BTreeMap;

/// Pattern matcher used by a [`PlumbRule`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlumbPattern {
    /// Matches decimal latitude/longitude pairs such as `37.7749, -122.4194`.
    GeoCoord,
    /// Matches source locations such as `src/main.rs:42` or `src/main.rs:42:10`.
    FileLine,
    /// Matches 3- or 6-digit hex color tokens such as `#38bdf8` or `#f90`.
    HexColor,
    /// Matches equations such as `y = sin(x) * 2` or `f(x) = x^2 + 1`.
    Equation,
    /// Matches `http://` or `https://` URLs.
    Url,
    /// Matches strings beginning with a literal prefix.
    Prefix(String),
    /// Matches strings containing a literal substring.
    Contains(String),
}

/// Typed data extracted when a [`PlumbPattern`] matches.
#[derive(Debug, Clone, PartialEq)]
pub enum PlumbPayload {
    GeoCoord { lat: f64, lon: f64 },
    FileLine { path: String, line: u32, col: Option<u32> },
    HexColor(Color),
    Equation { lhs: String, rhs: String },
    Url(String),
    Text(String),
}

/// Prioritized routing rule inside a [`Plumber`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlumbRule {
    pub name: String,
    pub priority: i32,
    pub pattern: PlumbPattern,
    pub destination: String,
}

/// Resolved route returned and dispatched by [`Plumber::plumb`].
#[derive(Debug, Clone, PartialEq)]
pub struct PlumbRoute {
    pub rule_name: String,
    pub destination: String,
    pub payload: PlumbPayload,
}

type PlumbHandler = Box<dyn FnMut(&PlumbRoute)>;

/// Pattern-based cross-widget router.
#[derive(Default)]
pub struct Plumber {
    rules: Vec<PlumbRule>,
    handlers: BTreeMap<String, PlumbHandler>,
}

impl Plumber {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a [`Plumber`] pre-loaded with standard developer, science, and geo rules.
    #[must_use]
    pub fn with_standard_rules() -> Self {
        let mut p = Self::new();
        p.add_rule("url", 50, PlumbPattern::Url, "browser");
        p.add_rule("hex_color", 40, PlumbPattern::HexColor, "color_inspector");
        p.add_rule("geo_coord", 30, PlumbPattern::GeoCoord, "geo_map");
        p.add_rule("file_line", 20, PlumbPattern::FileLine, "code_editor");
        p.add_rule("equation", 10, PlumbPattern::Equation, "sci_plot");
        p
    }

    /// Registers a routing rule; higher `priority` rules are evaluated first.
    pub fn add_rule(
        &mut self,
        name: impl Into<String>,
        priority: i32,
        pattern: PlumbPattern,
        destination: impl Into<String>,
    ) {
        self.rules.push(PlumbRule {
            name: name.into(),
            priority,
            pattern,
            destination: destination.into(),
        });
        self.rules.sort_by_key(|a| std::cmp::Reverse(a.priority));
    }

    /// Attaches a live handler callback for a named destination (e.g. `"geo_map"`).
    pub fn register_handler(
        &mut self,
        destination: impl Into<String>,
        handler: impl FnMut(&PlumbRoute) + 'static,
    ) {
        self.handlers.insert(destination.into(), Box::new(handler));
    }

    /// Matches `raw` against rules in priority order without invoking side-effect handlers.
    #[must_use]
    pub fn match_route(&self, raw: &str) -> Option<PlumbRoute> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return None;
        }
        for rule in &self.rules {
            if let Some(payload) = eval_pattern(&rule.pattern, trimmed) {
                return Some(PlumbRoute {
                    rule_name: rule.name.clone(),
                    destination: rule.destination.clone(),
                    payload,
                });
            }
        }
        None
    }

    /// Matches `raw`, invokes any registered destination handler, and returns the route.
    pub fn plumb(&mut self, raw: &str) -> Option<PlumbRoute> {
        let route = self.match_route(raw)?;
        if let Some(handler) = self.handlers.get_mut(&route.destination) {
            handler(&route);
        }
        Some(route)
    }
}

fn eval_pattern(pattern: &PlumbPattern, text: &str) -> Option<PlumbPayload> {
    match pattern {
        PlumbPattern::GeoCoord => parse_geo_coord(text),
        PlumbPattern::FileLine => parse_file_line(text),
        PlumbPattern::HexColor => parse_hex_color(text),
        PlumbPattern::Equation => parse_equation(text),
        PlumbPattern::Url => {
            if text.starts_with("http://") || text.starts_with("https://") {
                Some(PlumbPayload::Url(text.to_string()))
            } else {
                None
            }
        }
        PlumbPattern::Prefix(prefix) => {
            if text.starts_with(prefix.as_str()) {
                Some(PlumbPayload::Text(text.to_string()))
            } else {
                None
            }
        }
        PlumbPattern::Contains(sub) => {
            if text.contains(sub.as_str()) {
                Some(PlumbPayload::Text(text.to_string()))
            } else {
                None
            }
        }
    }
}

fn parse_geo_coord(text: &str) -> Option<PlumbPayload> {
    let mut parts = text.split(',');
    let lat_s = parts.next()?.trim();
    let lon_s = parts.next()?.trim();
    if parts.next().is_some() {
        return None;
    }
    let lat: f64 = lat_s.parse().ok()?;
    let lon: f64 = lon_s.parse().ok()?;
    if (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon) {
        Some(PlumbPayload::GeoCoord { lat, lon })
    } else {
        None
    }
}

fn parse_file_line(text: &str) -> Option<PlumbPayload> {
    if text.contains("://") {
        return None;
    }
    let parts: Vec<&str> = text.split(':').collect();
    if parts.len() < 2 || parts.len() > 3 {
        return None;
    }
    let path = parts[0].trim();
    if path.is_empty() || !path.contains('.') {
        return None;
    }
    let line: u32 = parts[1].trim().parse().ok()?;
    let col = if parts.len() == 3 {
        Some(parts[2].trim().parse::<u32>().ok()?)
    } else {
        None
    };
    Some(PlumbPayload::FileLine {
        path: path.to_string(),
        line,
        col,
    })
}

fn parse_hex_color(text: &str) -> Option<PlumbPayload> {
    let hex = text.strip_prefix('#')?;
    let (r, g, b) = match hex.len() {
        3 => {
            let r = u8::from_str_radix(&hex[0..1], 16).ok()? * 17;
            let g = u8::from_str_radix(&hex[1..2], 16).ok()? * 17;
            let b = u8::from_str_radix(&hex[2..3], 16).ok()? * 17;
            (r, g, b)
        }
        6 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            (r, g, b)
        }
        _ => return None,
    };
    Some(PlumbPayload::HexColor(Color::from_rgb8([r, g, b])))
}

fn parse_equation(text: &str) -> Option<PlumbPayload> {
    let (lhs, rhs) = text.split_once('=')?;
    let lhs = lhs.trim();
    let rhs = rhs.trim();
    if lhs.is_empty() || rhs.is_empty() || lhs.len() > 12 {
        return None;
    }
    let valid_lhs = lhs == "y" || (lhs.ends_with(')') && lhs.contains('('));
    if valid_lhs {
        Some(PlumbPayload::Equation {
            lhs: lhs.to_string(),
            rhs: rhs.to_string(),
        })
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[test]
    fn standard_plumber_routes_geo_code_color_and_equation() {
        let mut plumber = Plumber::with_standard_rules();
        let routed = Rc::new(RefCell::new(Vec::<String>::new()));
        let r_geo = Rc::clone(&routed);
        plumber.register_handler("geo_map", move |route| {
            r_geo.borrow_mut().push(route.destination.clone());
        });

        let geo = plumber.plumb("1.3521, 103.8198").unwrap();
        assert_eq!(geo.destination, "geo_map");
        assert_eq!(
            geo.payload,
            PlumbPayload::GeoCoord {
                lat: 1.3521,
                lon: 103.8198
            }
        );
        assert_eq!(*routed.borrow(), vec!["geo_map"]);

        let loc = plumber.plumb("crates/astra/src/lib.rs:42:7").unwrap();
        assert_eq!(loc.destination, "code_editor");
        assert_eq!(
            loc.payload,
            PlumbPayload::FileLine {
                path: "crates/astra/src/lib.rs".into(),
                line: 42,
                col: Some(7)
            }
        );

        let col = plumber.plumb("#38bdf8").unwrap();
        assert_eq!(col.destination, "color_inspector");
        assert!(matches!(col.payload, PlumbPayload::HexColor(_)));

        let eq = plumber.plumb("f(x) = sin(x) * 2").unwrap();
        assert_eq!(eq.destination, "sci_plot");
        assert_eq!(
            eq.payload,
            PlumbPayload::Equation {
                lhs: "f(x)".into(),
                rhs: "sin(x) * 2".into()
            }
        );
    }

    #[test]
    fn custom_high_priority_rule_overrides_defaults() {
        let mut plumber = Plumber::with_standard_rules();
        plumber.add_rule("doi", 100, PlumbPattern::Prefix("doi:".into()), "paper_viewer");
        let route = plumber.plumb("doi:10.1145/12345").unwrap();
        assert_eq!(route.destination, "paper_viewer");
    }
}
