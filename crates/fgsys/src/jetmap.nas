# The map screens of the big Airbuses, whose own ones need a style file that is not here, and the plan of a big jet as its screens want to read it. Written for Altiport.
var D = math.pi / 180; var GREEN = [0.35, 0.85, 0.4]; var WHITE = [1, 1, 1]; var CYAN = [0.2, 0.8, 0.95]; var YELLOW = [1, 0.85, 0.1];
var _num = func(p, d = 0) { var v = getprop(p); return isnum(v) ? v : d };
var _here = func { return [_num("/position/latitude-deg"), _num("/position/longitude-deg")] };

# Puts a route into the plan every screen reads: from, its runway, to, and the points between as a list of name, latitude, longitude. Tells where the destination is.
globals._plan_jet = func(dep, runway, arr, high, via) {
    var fp = globals.flightplan(); fp.cleanPlan(); var a = airportinfo(dep); var b = airportinfo(arr); fp.departure = a; fp.destination = b;
    if (a != nil and a.runways[runway] != nil) fp.departure_runway = a.runways[runway]; if (a != nil) fp.appendWP(createWPFrom(a));
    for (var i = 0; i + 2 < size(via); i += 3) fp.appendWP(createWP(via[i + 1], via[i + 2], via[i])); if (b != nil) fp.appendWP(createWPFrom(b));
    # The Superjumbo keeps its own list. Its side view draws a line down from the cruising height.
    var own = "/flight-management/flightplan/"; for (var i = 0; i < fp.getPlanSize(); i += 1) { var w = fp.getWP(i); var p = own ~ "wpt[" ~ i ~ "]/"; setprop(p ~ "ident", w.id); setprop(p ~ "latitude", w.lat); setprop(p ~ "longitude", w.lon); setprop(p ~ "altitude", (i == 0 or i == fp.getPlanSize() - 1) and w["elevation"] != nil ? w.elevation : high); setprop("/autopilot/route-manager/route/wp[" ~ i ~ "]/altitude-ft", high) } setprop(own ~ "num-wpts", fp.getPlanSize());
    setprop("/autopilot/route-manager/active", 1); setprop("/autopilot/route-manager/current-wp", a != nil ? 1 : 0); return b == nil ? "" : b.lat ~ "," ~ b.lon;
};

var _driver = { update: func { }, getPlanSize: func(i) { return globals.flightplan().getPlanSize() }, getWP: func(i, k) { return globals.flightplan().getWP(k) }, getFlightPlan: func(i) { return globals.flightplan() } };
var Display = {
    new: func(path, switches = nil) { var s = "/" ~ path; return { parents: [Display], path: s, last: "", count: 0 } },
    newMFD: func(group, screen = nil) {
        if (screen != nil) screen.setColorBackground(0, 0, 0, 1);
        me.map = group.createChild("map"); me.map.setController({}); me.map.addLayer(type_arg: "RTE", priority: 1, style: { color: GREEN }, opts: { route_driver: _driver }); me.map.addLayer(type_arg: "RWY-profile", priority: 1, opts: { route_driver: _driver });
        me.map.addLayer(type_arg: "APT", priority: 2); me.map.addLayer(type_arg: "VOR-airbus", priority: 2); me.map.addLayer(type_arg: "WPT-airbus", priority: 4, opts: { route_driver: _driver });
        me.rings = group.createChild("path").setStrokeLineWidth(2).setColor(0.75, 0.75, 0.75).setStrokeDashArray([14, 14]); me.shade = group.createChild("path").setColorFill(0, 0, 0, 1);
        me.rose = group.createChild("group"); me.rose.setRotation(0); me.ticks = me.rose.createChild("path").setStrokeLineWidth(3).setColor(1, 1, 1); me.numbers = [];
        for (var i = 0; i < 36; i += 1) { var t = me.rose.createChild("text").setFont("LiberationFonts/LiberationSans-Regular.ttf").setAlignment("center-bottom").setColor(1, 1, 1).setText(sprintf("%d", i)).setFontSize(math.mod(i, 3) == 0 ? 40 : 28); append(me.numbers, t) }
        me.bug = me.rose.createChild("path").setStrokeLineWidth(4).setColor(CYAN); me.own = group.createChild("path").setStrokeLineWidth(7).setColor(YELLOW).moveTo(0, -34).lineTo(0, 44).moveTo(-40, 0).lineTo(40, 0).moveTo(-17, 34).lineTo(17, 34);
        me.top = group.createChild("path").setStrokeLineWidth(7).setColor(YELLOW).moveTo(0, -26).lineTo(0, 26); var word = func(x, y, how, colour, high = 36) { return group.createChild("text").setFont("LiberationFonts/LiberationSans-Regular.ttf").setFontSize(high).setAlignment(how).setTranslation(x, y).setColor(colour) };
        me.speeds = word(24, 46, "left-baseline", GREEN); me.wind = word(24, 92, "left-baseline", GREEN); me.next = word(1000, 46, "right-baseline", WHITE); me.far = word(1000, 92, "right-baseline", GREEN); me.time = word(1000, 138, "right-baseline", GREEN); me.reach = [word(0, 0, "left-baseline", CYAN, 28), word(0, 0, "left-baseline", CYAN, 28)];
        me.timer = maketimer(0.12, me, me.update); me.timer.start();
    },
    # Whether the aircraft stands in the middle or at the bottom, and what that changes.
    lay: func(whole, range) {
        var (y, r) = whole ? [530, 380] : [850, 680]; me.y = y; me.r = r; me.map.setTranslation(512, y); me.rose.setTranslation(512, y); me.own.setTranslation(512, y); me.top.setTranslation(512, y - r); me.ticks.reset(); me.ticks.moveTo(-r, 0).arcSmallCW(r, r, 0, 2 * r, 0).arcSmallCW(r, r, 0, -2 * r, 0);
        for (var a = 0; a < 360; a += 5) { var l = r + (math.mod(a, 10) == 0 ? 22 : 12); me.ticks.moveTo(r * math.sin(a * D), -r * math.cos(a * D)).lineTo(l * math.sin(a * D), -l * math.cos(a * D)) }
        forindex (var i; me.numbers) { var a = i * 10; me.numbers[i].setRotation(a * D); me.numbers[i].setTranslation((r + 28) * math.sin(a * D), -(r + 28) * math.cos(a * D)) }
        me.rings.reset(); foreach (var k; [0.25, 0.5, 0.75]) me.rings.moveTo(512 - r * k, y).arcSmallCW(r * k, r * k, 0, 2 * r * k, 0).arcSmallCW(r * k, r * k, 0, -2 * r * k, 0);
        # Nothing of the map shows outside the ring: everything around it is painted over.
        me.shade.reset(); me.shade.moveTo(0, 0).lineTo(1024, 0).lineTo(1024, y).lineTo(512 + r, y).arcSmallCCW(r, r, 0, -2 * r, 0).lineTo(0, y).close(); if (whole) me.shade.moveTo(0, 1024).lineTo(1024, 1024).lineTo(1024, y).lineTo(512 + r, y).arcSmallCW(r, r, 0, -2 * r, 0).lineTo(0, y).close();
        forindex (var i; me.reach) { var k = [0.5, 0.25][i]; me.reach[i].setTranslation(512 - r * k * 0.72 - 34, y - r * k * 0.72 - 6).setText(sprintf(range * k < 10 and range * k != int(range * k) ? "%.1f" : "%d", range * k)) }
    },
    update: func {
        if (me["map"] == nil) return; var range = math.max(5, _num(me.path ~ "/inputs/range-nm", 40)); var whole = _num(me.path ~ "/inputs/nd-centered") ? 1 : 0; var key = whole ~ "|" ~ range; if (key != me.last) { me.last = key; me.count = 0; me.lay(whole, range) }
        var (lat, lon) = _here(); var hdg = _num("/orientation/heading-deg"); var off = _num("/environment/magnetic-variation-deg"); call(me.map.setPos, [lat, lon], me.map, { hdg: hdg, range: range * 700 / me.r, alt: nil });
        if (me.count <= 0) { me.count = 25; foreach (var l; [["APT", "arpt"], ["VOR-airbus", "vord"], ["VOR-airbus", "sta"]]) { var on = getprop(me.path ~ "/inputs/" ~ l[1]); if (on != nil) me.map.getLayer(l[0]).group.setVisible(on or range <= 80) } me.map.update() } me.count -= 1;
        me.rose.setRotation((off - hdg) * D); var bug = (_num(globals._bug, hdg - off)) * D; var r = me.r; me.bug.reset(); me.bug.moveTo(r * math.sin(bug), -r * math.cos(bug)).lineTo((r + 34) * math.sin(bug - 0.03), -(r + 34) * math.cos(bug - 0.03)).lineTo((r + 34) * math.sin(bug + 0.03), -(r + 34) * math.cos(bug + 0.03)).close();
        var gs = _num("/velocities/groundspeed-kt"); var tas = _num("/fdm/jsbsim/velocities/vtrue-kts"); me.speeds.setText(sprintf("GS %d   TAS %d", gs, tas)); var blow = _num("/environment/wind-speed-kt"); me.wind.setText(tas > 90 and blow > 1 ? sprintf("%03d / %d", math.mod(_num("/environment/wind-from-heading-deg") - off, 360), blow) : "--- / ---");
        var fp = globals.flightplan(); var w = fp.getWP(getprop("/autopilot/route-manager/current-wp")); if (w == nil) { me.next.setText(""); me.far.setText(""); me.time.setText(""); return }
        var (to, far) = globals.courseAndDistance({ lat: lat, lon: lon }, w); me.next.setText(sprintf("%s   %03d°", w.id, math.mod(to - off, 360))); me.far.setText(sprintf(far < 20 ? "%.1f NM" : "%d NM", far));
        if (gs > 60) { var t = _num("/sim/time/utc/hour") * 60 + _num("/sim/time/utc/minute") + far / gs * 60; me.time.setText(sprintf("%02d:%02d", math.mod(int(t / 60), 24), math.mod(int(t), 60))) } else me.time.setText("--:--");
    },
};
if (!size(canvas.NDStyles)) canvas.NavDisplay = Display;
