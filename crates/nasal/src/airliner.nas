# Stand-ins for the parts of FlightGear airliners lean on: flight plans, navigation data and a few odds and ends. Written for Altiport.
# `_navdata` is filled in from Rust: a list of { kind, id, name, lat, lon, elevation, frequency, range }, airports with a list of runways.
globals._navdata = [];
var D = math.pi / 180;
var _plain = func(v) { return typeof(v) == "func" ? nil : v };
# Latitude and longitude of anything that has a place.
var _spot = func(p) { if (p["_lat"] != nil) return [p._lat, p._lon]; return [p.lat, p.lon] };
var _apart = func(a, b) {
    var (p, q, l) = [a[0] * D, b[0] * D, (b[1] - a[1]) * D];
    var h = math.pow(math.sin((q - p) / 2), 2) + math.cos(p) * math.cos(q) * math.pow(math.sin(l / 2), 2);
    var course = math.atan2(math.sin(l) * math.cos(q), math.cos(p) * math.sin(q) - math.sin(p) * math.cos(q) * math.cos(l)) / D;
    return [math.mod(course, 360), 2 * math.atan2(math.sqrt(h), math.sqrt(math.max(0, 1 - h))) / D * 60];
};
globals.courseAndDistance = func(a, b = nil) { if (isnum(a) and isnum(b)) { b = { lat: a, lon: b }; a = geo.aircraft_position() } elsif (b == nil) { b = a; a = geo.aircraft_position() } return _apart(_spot(a), _spot(b)) };
globals.positioned.courseAndDistance = globals.courseAndDistance;
globals.greatCircleMove = func(a, b, c, d = nil) {
    var from = nil; if (d == nil) { from = _spot(a); d = c; c = b } else { from = [a, b] }
    var (p, t, r) = [from[0] * D, c * D, d / 60 * D]; var q = math.asin(math.sin(p) * math.cos(r) + math.cos(p) * math.sin(r) * math.cos(t));
    return { lat: q / D, lon: from[1] + math.atan2(math.sin(t) * math.sin(r) * math.cos(p), math.cos(r) - math.sin(p) * math.sin(q)) / D };
};

# Airports, radio stations and named points.
var _place = { courseAndDistanceFrom: func(o) { return globals.courseAndDistance(o, me) }, getSid: func(n) { return nil }, getStar: func(n) { return nil }, getIAP: func(n) { return nil }, sids: func { return [] }, stars: func { return [] }, getApproachList: func { return [] }, runway: func(n) { return me.runways[n] }, tower: func { return me }, comms: func { return [] }, parking: func { return [] } };
var _fields = {};
globals._place = func(kind, id, name, lat, lon, elevation, frequency, range) { append(globals._navdata, { parents: [_place], type: kind, id: id, name: name, lat: lat, lon: lon, elevation: elevation, frequency: frequency, range_nm: range, runways: {}, has_metar: 0 }); if (kind == "airport") _fields[id] = globals._navdata[-1] };
globals._runway = func(airport, id, lat, lon, heading, length, width) { var a = _fields[airport]; if (a != nil) a.runways[id] = { parents: [_place], type: "runway", airport: airport, id: id, name: id, lat: lat, lon: lon, elevation: a.elevation, heading: heading, length: length, width: width, threshold: 0, stopway: 0, ils: nil, ils_frequency_mhz: nil } };
var _near = func(list, from = nil) { var here = from == nil ? geo.aircraft_position() : from; return sort(list, func(a, b) globals.courseAndDistance(here, a)[1] - globals.courseAndDistance(here, b)[1]) };
var _named = func(test, id) { var out = []; foreach (var n; globals._navdata) if (n.id == id and test(n.type)) append(out, n); return size(out) > 1 ? _near(out) : out };
var _is_airport = func(t) t == "airport"; var _is_fix = func(t) t == "fix"; var _is_aid = func(t) t == "VOR" or t == "NDB" or t == "DME";
var _text = func(a) { return isscalar(a[0]) ? a[0] : a[1] };
globals.findAirportsByICAO = func { return _named(_is_airport, _text(arg)) }; globals.findFixesByID = func { return _named(_is_fix, _text(arg)) }; globals.findNavaidsByID = func { return _named(_is_aid, _text(arg)) };
globals.airportinfo = func { if (size(arg) and isscalar(arg[-1])) { var f = globals.findAirportsByICAO(arg[-1]); return size(f) ? f[0] : nil } var all = []; foreach (var n; globals._navdata) if (n.type == "airport") append(all, n); var s = _near(all); return size(s) ? s[0] : nil };
var _within = func(test, range) { var out = []; foreach (var n; globals._navdata) if (test(n.type) and globals.courseAndDistance(n)[1] <= range) append(out, n); return _near(out) };
globals.findAirportsWithinRange = func { return _within(_is_airport, arg[-1]) }; globals.findNavaidsWithinRange = func { return _within(_is_aid, isnum(arg[-1]) ? arg[-1] : arg[-2]) }; globals.findNavaidByFrequency = func { return nil }; globals.navinfo = func { return globals.findNavaidsByID(arg[-1]) }; globals.airwaysRoute = func { return [] };

# Points along a route.
var Waypoint = {
    setAltitude: func(v, kind = "at") { me.alt_cstr = v; me.alt_cstr_type = kind }, setSpeed: func(v, kind = "at") { me.speed_cstr = v; me.speed_cstr_type = kind },
    courseAndDistanceFrom: func(o) { return globals.courseAndDistance(o, me) }, airport: func { return nil }, runway: func { return nil }, path: func { return [{ lat: me.lat, lon: me.lon }] },
};
var _wp = func(id, lat, lon, type, role = nil) { return { parents: [Waypoint], id: id, wp_name: id, name: id, lat: lat, lon: lon, wp_lat: lat, wp_lon: lon, wp_type: type, type: type, wp_role: role, wp_parent: nil, wp_parent_name: "", fly_type: "flyBy", alt_cstr: 0, alt_cstr_type: nil, speed_cstr: 0, speed_cstr_type: nil, leg_distance: 0, leg_bearing: 0, distance_along_route: 0, hidden: 0, index: 0 } };
globals.createWP = func { if (isnum(arg[0]) and isnum(arg[1])) return _wp(arg[2], arg[0], arg[1], "basic", size(arg) > 3 ? arg[3] : nil); var p = _spot(arg[0]); return _wp(arg[1], p[0], p[1], "basic", size(arg) > 2 ? arg[2] : nil) };
globals.createWPFrom = func(g, role = nil) { var p = _spot(g); return _wp(g["type"] == "runway" ? g.airport ~ "-" ~ g.id : g.id, p[0], p[1], g["type"] == "runway" ? "runway" : g["type"] == "airport" ? "airport" : "navaid", role) };
globals.createDiscontinuity = func { return _wp("DISCONTINUITY", 0, 0, "discontinuity") }; globals.createViaTo = func { return nil };

var _gap = func(w) { return w.wp_type == "discontinuity" or w.wp_type == "vectors" };
var _delegates = []; globals.registerFlightPlanDelegate = func(make) { append(_delegates, make) }; var _busy = 0; var _active = nil;
# A name in brackets is only looked for in the thing itself, so the kinds it belongs to are asked as well.
var _method = func(d, name) { if (d[name] != nil) return d[name]; foreach (var p; d.parents) if (p[name] != nil) return p[name]; return nil };
var _tell = func(fp, what) { if (_busy) return; _busy = 1; foreach (var d; fp._listeners) { var f = _method(d, what); if (f != nil) call(f, [], d, nil, var err = []) } _busy = 0; fp._measure() };
var Plan = {
    cleanPlan: func { me._wps = []; me.departure_runway = nil; me.destination_runway = nil; me.sid = nil; me.star = nil; me.approach = nil; me.sid_trans = nil; me.star_trans = nil; me.approach_trans = nil; me.current = -1; me._measure() },
    getWP: func(i = nil) { if (i == nil) i = me.current; return i >= 0 and i < size(me._wps) ? me._wps[i] : nil }, getPlanSize: func { return size(me._wps) }, numWaypoints: func { return size(me._wps) }, currentWP: func(offset = 0) { return me.getWP(me.current + offset) }, nextWP: func { return me.getWP(me.current + 1) },
    insertWP: func(w, i) { me.insertWaypoints([w], i) }, appendWP: func(w) { me.insertWaypoints([w], size(me._wps)) },
    insertWaypoints: func(w, i) { i = i < 0 ? math.max(0, size(me._wps) + i) : math.min(i, size(me._wps)); me._wps = subvec(me._wps, 0, i) ~ w ~ subvec(me._wps, i); me._measure() },
    deleteWP: func(i) { if (i < 0) i += size(me._wps); if (i >= 0 and i < size(me._wps)) removeat(me._wps, i); me._measure() },
    clearWPType: func(role) { var keep = []; foreach (var w; me._wps) if (w.wp_role != role) append(keep, w); me._wps = keep; me._measure() },
    indexOfWP: func(g) { for (var i = 0; i < size(me._wps); i += 1) if (me._wps[i].id == g.id and globals.courseAndDistance(me._wps[i], g)[1] < 1) return i; return -1 },
    pathGeod: func(i, along) { if (!size(me._wps)) { var here = geo.aircraft_position(); return { lat: here.lat(), lon: here.lon() } } i = math.min(i, size(me._wps) - 1); while (i < 0) i += size(me._wps); var w = me._wps[i]; while (along < 0 and i > 0) { if (_gap(w)) { i -= 1; w = me._wps[i]; continue } if (w.leg_distance + along >= 0) return globals.greatCircleMove(w, math.mod(w.leg_bearing + 180, 360), -along); along += w.leg_distance; i -= 1; w = me._wps[i] } return globals.greatCircleMove(w, i + 1 < size(me._wps) ? me._wps[i + 1].leg_bearing : w.leg_bearing, along) },
    activate: func { _active = me }, finish: func { _tell(me, "endOfFlightPlan") }, save: func { return 0 }, getLegsDistance: func { return me.totalDistanceNm },
    clone: func { var n = globals.createFlightplan(); _busy += 1; foreach (var k; ["departure", "destination", "departure_runway", "destination_runway", "sid", "star", "approach", "sid_trans", "star_trans", "approach_trans", "current", "aircraftCategory"]) n[k] = me[k]; _busy -= 1; var l = []; foreach (var w; me._wps) { var c = {}; foreach (var k; keys(w)) c[k] = w[k]; append(l, c) } n._wps = l; n._measure(); return n },
    # Course and length of every leg. A gap in the plan has no length.
    _measure: func { var (total, last, i) = [0, nil, 0]; foreach (var w; me._wps) { w.index = i; i += 1; if (w.wp_type == "discontinuity" or w.wp_type == "vectors") { w.leg_distance = 0; w.distance_along_route = total; continue } if (last != nil) { var c = globals.courseAndDistance(last, w); w.leg_bearing = c[0]; w.leg_distance = c[1] } total += w.leg_distance; w.distance_along_route = total; last = w } me.totalDistanceNm = total; me._version = me["_version"] == nil ? 1 : me._version + 1 },
};
globals.createFlightplan = func(path = nil) {
    var h = { parents: [Plan], _wps: [], _listeners: [], departure: nil, destination: nil, departure_runway: nil, destination_runway: nil, sid: nil, star: nil, approach: nil, sid_trans: nil, star_trans: nil, approach_trans: nil, current: -1, active: 0, aircraftCategory: "C", totalDistanceNm: 0 };
    var fp = _watched(h, func(fp, key) { if (key == "departure" or key == "departure_runway" or key == "sid" or key == "sid_trans") _tell(fp, "departureChanged"); elsif (key == "destination" or key == "destination_runway" or key == "star" or key == "star_trans" or key == "approach" or key == "approach_trans") _tell(fp, "arrivalChanged"); elsif (key == "current") _tell(fp, "currentWaypointChanged") });
    foreach (var make; _delegates) append(h._listeners, make(fp)); return fp;
};
# What FlightGear's own navigator does while a plan is flown: how far and which way to the next point, and how far the aircraft is beside its leg.
var _seen = nil; var _leg = nil; var _start = nil; var RM = "/autopilot/route-manager/"; var GPS = "/instrumentation/gps/wp/";
globals._follow = func(lat, lon, variation) {
    # Both screens start in the flight management part, on the page for the route, instead of in the menu before it.
    foreach (var i; [0, 1]) { var m = "/MCDU[" ~ i ~ "]/"; if (getprop(m ~ "page") == "MCDU" and !getprop(m ~ "active")) { setprop(m ~ "active", 2); setprop(m ~ "active-system", "fmgc"); setprop(m ~ "last-fmgc-page", "INITA"); setprop(m ~ "page", "INITA") } }
    # The map has no mode at all until its knob is turned for the first time: the forward arc, as crews have it for departure.
    foreach (var i; [0, 1]) { var e = "/instrumentation/efis[" ~ i ~ "]/nd/"; if (getprop(e ~ "canvas-display-mode") == "NAV") setprop(e ~ "display-mode", "ARC") }
    var fp = _active; if (fp == nil) return; var here = { lat: lat, lon: lon }; var n = size(fp._wps); var now = getprop(RM ~ "current-wp"); if (now == nil) now = -1; if (fp.current != now) fp.current = now;
    if (_seen != fp._version) {
        _seen = fp._version; setprop(RM ~ "version", fp._version); setprop(RM ~ "route/num", n);
        forindex (var i; fp._wps) { var w = fp._wps[i]; var p = RM ~ "route/wp[" ~ i ~ "]/"; setprop(p ~ "id", w.id); setprop(p ~ "leg-bearing-true-deg", w.leg_bearing); setprop(p ~ "leg-distance-nm", w.leg_distance); setprop(p ~ "latitude-deg", w.lat); setprop(p ~ "longitude-deg", w.lon) }
        setprop(RM ~ "departure/airport", fp.departure == nil ? "" : fp.departure.id); setprop(RM ~ "departure/runway", fp.departure_runway == nil ? "" : fp.departure_runway.id); setprop(RM ~ "destination/airport", fp.destination == nil ? "" : fp.destination.id); setprop(RM ~ "destination/runway", fp.destination_runway == nil ? "" : fp.destination_runway.id);
    }
    if (now < 0 or now >= n) return; var w = fp._wps[now]; if (_gap(w)) return;
    # After a gap, or straight to a point, the leg begins where the aircraft was.
    var key = now ~ w.id ~ w.lat; if (_leg != key) { _leg = key; _start = [lat, lon] } var from = now > 0 and !_gap(fp._wps[now - 1]) ? _spot(fp._wps[now - 1]) : _start;
    var (bearing, far) = _apart([lat, lon], [w.lat, w.lon]); var (course, whole) = _apart(from, [w.lat, w.lon]); var (out, done) = _apart(from, [lat, lon]);
    var beside = done < 0.02 or whole < 0.02 ? 0 : math.asin(math.sin(done / 60 * D) * math.sin((out - course) * D)) / D * 60; var way = far < 0.3 or whole < 0.02 ? course : bearing + math.asin(math.clamp(beside / far, -0.95, 0.95)) / D;
    setprop(GPS ~ "leg-true-course-deg", math.mod(way, 360)); setprop(GPS ~ "leg-mag-course-deg", math.mod(way - variation, 360)); setprop(GPS ~ "wp[1]/course-error-nm", -beside); setprop(GPS ~ "wp[1]/distance-nm", far); setprop(GPS ~ "wp[1]/ID", w.id);
    setprop(RM ~ "wp[0]/id", w.id); setprop(RM ~ "wp[0]/dist", far); setprop(RM ~ "wp[0]/true-bearing-deg", bearing); setprop(RM ~ "wp[0]/bearing-deg", math.mod(bearing - variation, 360)); setprop(RM ~ "distance-remaining-nm", far + fp.totalDistanceNm - w.distance_along_route);
};
# Puts a whole route into the flight computer, through the same fields the crew would fill in: departure, its runway, destination, level, flight number and the points between, as a list of name, latitude, longitude.
globals._file = func(dep, runway, arr, level, number, via) {
    var pad = mcdu_scratchpad.scratchpads[0]; var enter = func(text, key) { pad.empty(); pad.scratchpad = text; mcdu.initInputA(key, 0) };
    enter(dep ~ "/" ~ arr, "R1"); if (!fmgc.FMGCInternal.toFromSet) return 0; if (number != "") enter(number, "L3"); enter("FL" ~ sprintf("%03d", level), "L6"); enter("35", "L5"); pad.empty();
    var plans = fmgc.flightPlanController; var fp = plans.flightplans[2]; var a = airportinfo(dep); if (runway != "" and a.runways[runway] != nil) fp.departure_runway = a.runways[runway];
    for (var i = fp.getPlanSize() - 1; i > 0; i -= 1) if (_gap(fp.getWP(i))) { fp.deleteWP(i); fmgc.windController.deleteWind(2, i) }
    for (var i = 0; i + 2 < size(via); i += 3) { var at = 1 + i / 3; fp.insertWP(createWP(via[i + 1], via[i + 2], via[i]), at); fmgc.windController.insertWind(2, at, 0, via[i]) }
    plans.flightPlanChanged(2); return 1;
};
# The other way round: what is in the computer now, for the controllers.
globals._filed = func { var f = fmgc.FMGCInternal; if (!f.toFromSet) return ""; var out = f.depApt ~ "|" ~ f.arrApt ~ "|" ~ (f.crzSet ? f.crzFt : 0) ~ "|"; foreach (var w; fmgc.flightPlanController.flightplans[2]._wps) if (!_gap(w) and w.wp_type != "runway" and w.wp_type != "airport" and w.id != "PPOS" and w.id != "T-P") out = out ~ w.id ~ "," ~ w.lat ~ "," ~ w.lon ~ ";"; return out };
globals.flightplan = func(path = nil) { return path != nil ? nil : _active == nil ? (_active = globals.createFlightplan()) : _active };

# Files stay untouched: nothing is read from or written to the pilot's folders by scripts.
foreach (var f; ["write_properties", "writexml", "readxml", "readfile", "stat", "open", "close", "readln", "write", "directory"]) if (io[f] == nil) io[f] = func { return nil };
globals.directory = func { return [] }; globals.parsexml = func { return nil }; globals.addcommand = func { };
canvas.NDStyles = {}; canvas.default_hash = func(h, d) { if (h == nil) h = {}; if (d == nil) return h; foreach (var k; keys(d)) if (h[k] == nil) h[k] = d[k]; return h };
# Positions as points in space, in metres from the middle of the earth.
geo.Coord.xyz = func { var (p, l) = [me._lat * D, me._lon * D]; var (a, e) = [6378137, 0.00669437999014]; var n = a / math.sqrt(1 - e * math.pow(math.sin(p), 2)); return [(n + me._alt) * math.cos(p) * math.cos(l), (n + me._alt) * math.cos(p) * math.sin(l), (n * (1 - e) + me._alt) * math.sin(p)] };
geo.Coord.set_xyz = func(x, y, z) { var (a, e) = [6378137, 0.00669437999014]; var r = math.sqrt(x * x + y * y); var p = math.atan2(z, r * (1 - e)); var n = a; for (var i = 0; i < 4; i += 1) { n = a / math.sqrt(1 - e * math.pow(math.sin(p), 2)); p = math.atan2(z + e * n * math.sin(p), r) } me._lat = p / D; me._lon = math.atan2(y, x) / D; me._alt = r / math.cos(p) - n; return me };
geo.viewer_position = geo.click_position = geo.aircraft_position;
foreach (var k; ["gearToggle", "gearDown", "gearTogglePosition", "gearDownSmart", "stepSpoilers", "reverserTogglePosition", "autopilotDisconnect", "elevatorTrim", "flapsDown", "applyBrakes"]) if (controls[k] == nil) controls[k] = func { };
aircraft.canvas_livery = { init: func { return aircraft.canvas_livery }, createTarget: func { return aircraft.canvas_livery }, parents: [] };
globals.os = { path: { new: func(p = "") { return { parents: [os.path], realpath: p } }, set: func(p) { me.realpath = p; return me }, isFile: func { return 0 }, isDir: func { return 0 }, exists: func { return 0 } } };
