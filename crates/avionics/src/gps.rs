//! The GPS behind panel and hand-held units: position, one leg to fly, and a search over the stations and airfields nearby.
use crate::env::Now;
use crate::navdata::{Kind, Navaid, navaids};
use crate::radio::ground_speed;
use crate::util::{compass, preset_bool, put_str, signed};
use fdm::{Node, Props};

pub struct Gps { root: Node, ready: Node, command: Node, results: Vec<&'static Navaid>, at: usize, moved: Option<glam::DVec3> }
fn kind_name(k: Kind) -> &'static str {
    match k { Kind::Vor => "vor", Kind::Ndb => "ndb", Kind::Dme => "dme", Kind::Localizer => "ils", Kind::GlideSlope => "gs", Kind::OuterMarker => "om", Kind::MiddleMarker => "mm", Kind::InnerMarker => "im", Kind::Airport => "airport" }
}
impl Gps {
    pub fn new(p: &Props) -> Self {
        let root = p.node("/instrumentation/gps");
        let command = root.child("command");
        command.set_str("");
        put_str(&root.child("mode"), "obs");
        root.child("wp/wp[1]/valid").set_bool(false);
        Self { ready: preset_bool(root.child("serviceable"), true), root, command, results: vec![], at: 0, moved: None }
    }
    pub fn update(&mut self, now: &Now) {
        if !self.command.str().is_empty() { self.command(now) }
        if !self.ready.bool() { return }
        let r = &self.root;
        let track = compass(now.east_fps.atan2(now.north_fps).to_degrees());
        let speed = ground_speed(now);
        r.child("indicated-latitude-deg").set(now.lat);
        r.child("indicated-longitude-deg").set(now.lon);
        r.child("indicated-altitude-ft").set(now.alt_ft);
        r.child("indicated-ground-speed-kt").set(speed);
        r.child("indicated-vertical-speed").set(now.climb_fps * 60.0);
        r.child("magnetic-bug-error-deg").set(0.0);
        // Standing still, a receiver has no idea which way it points.
        if speed > 1.0 {
            r.child("indicated-track-true-deg").set(track);
            r.child("indicated-track-magnetic-deg").set(compass(track - now.magvar));
        }
        if let Some(last) = self.moved && speed > 1.0 {
            let trip = r.child("trip-odometer");
            trip.set(trip.get() + now.pos.distance(last) / 1852.0);
        }
        self.moved = Some(now.pos);
        let wp = r.child("wp/wp[1]");
        if !wp.child("valid").bool() { return }
        let (metres, bearing) = geo::distance_bearing((now.lat, now.lon), (wp.child("latitude-deg").get(), wp.child("longitude-deg").get()));
        let nm = metres / 1852.0;
        wp.child("distance-nm").set(nm);
        wp.child("bearing-true-deg").set(bearing);
        wp.child("bearing-mag-deg").set(compass(bearing - now.magvar));
        let seconds = if speed > 5.0 { nm / speed * 3600.0 } else { 0.0 };
        wp.child("TTW-sec").set(seconds);
        put_str(&wp.child("TTW"), &format!("{:02}:{:02}:{:02}", (seconds / 3600.0) as i32, (seconds / 60.0) as i32 % 60, seconds as i32 % 60));
        let off = signed(bearing - now.magvar - r.child("desired-course-deg").get());
        let cross = nm * off.to_radians().sin();
        wp.child("course-deviation-deg").set(off);
        wp.child("course-error-nm").set(cross);
        r.child("cdi-deflection").set((cross * 2.0).clamp(-10.0, 10.0));
        r.child("to-flag").set_bool(off.abs() < 90.0);
        r.child("from-flag").set_bool(off.abs() >= 90.0);
    }
    pub fn command(&mut self, now: &Now) {
        let what = self.command.str();
        self.command.set_str("");
        let s = self.root.child("scratch");
        match what.trim() {
            "search" | "nearest" => {
                let (query, kind) = (s.child("query").str().trim().to_uppercase(), s.child("type").str().to_lowercase());
                let exact = !s.find("exact").is_some_and(|n| n.has_value() && !n.bool());
                let fits = |n: &&Navaid| (kind.is_empty() || kind == kind_name(n.kind) || (kind == "ils" && n.kind == Kind::Localizer))
                    && (what == "nearest" || query.is_empty() || if exact { n.ident == query } else { n.ident.starts_with(&query) || n.name.to_uppercase().contains(&query) });
                self.results = navaids().iter().filter(fits).collect();
                self.results.sort_by(|a, b| a.pos.distance_squared(now.pos).total_cmp(&b.pos.distance_squared(now.pos)));
                let most = s.child("max-results").get() as usize;
                self.results.truncate(if most == 0 { 25 } else { most });
                self.at = 0;
                self.show(now);
            }
            "next" => { self.at = (self.at + 1).min(self.results.len().saturating_sub(1)); self.show(now) }
            "previous" => { self.at = self.at.saturating_sub(1); self.show(now) }
            "direct" | "obs" => {
                let to = self.root.child("wp/wp[1]");
                for k in ["latitude-deg", "longitude-deg", "altitude-ft"] { to.child(k).set(s.child(k).get()) }
                put_str(&to.child("ID"), &s.child("ident").str());
                put_str(&to.child("name"), &s.child("name").str());
                to.child("valid").set_bool(true);
                let bearing = geo::distance_bearing((now.lat, now.lon), (s.child("latitude-deg").get(), s.child("longitude-deg").get())).1;
                self.root.child("desired-course-deg").set(compass(bearing - now.magvar));
                put_str(&self.root.child("mode"), if what == "obs" { "obs" } else { "dto" });
            }
            "clear" => self.root.child("wp/wp[1]/valid").set_bool(false),
            _ => {}
        }
    }
    fn show(&self, now: &Now) {
        let s = self.root.child("scratch");
        s.child("valid").set_bool(!self.results.is_empty());
        s.child("has-next").set_bool(self.at + 1 < self.results.len());
        s.child("index").set_int(self.at as i32);
        let Some(n) = self.results.get(self.at) else { return };
        let (metres, bearing) = geo::distance_bearing((now.lat, now.lon), (n.lat, n.lon));
        put_str(&s.child("ident"), n.ident);
        put_str(&s.child("name"), n.name);
        for (k, v) in [("latitude-deg", n.lat), ("longitude-deg", n.lon), ("altitude-ft", n.elevation_ft), ("distance-nm", metres / 1852.0), ("true-bearing-deg", bearing), ("mag-bearing-deg", compass(bearing - now.magvar)), ("frequency-mhz", n.frequency), ("frequency-khz", n.frequency)] { s.child(k).set(v) }
    }
}
