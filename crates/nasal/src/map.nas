# The moving map of an airliner's navigation display: route, runways, airports, radio stations and named points around the aircraft. Written for Altiport.
canvas._MP_dbg_lvl = 1; canvas.assert_m = func { }; canvas.updatewp = func { }; canvas.__die = func(m = "") { die(m) }; canvas.MAP_LAYERS = {}; canvas.Map.Controller = {};
canvas.MapStructure = { LOG_LEVEL: 1, applyDefaultHash: func(h, d) { return canvas.default_hash(h, d) } };
foreach (var k; ["SymbolLayer", "SingleSymbolLayer", "MultiSymbolLayer", "NavaidSymbolLayer", "Symbol", "DotSym", "SVGSymbol", "LineSymbol", "StyleableCacheable", "SymbolCache32x32", "SymbolCache"]) canvas[k] = {};
var D = math.pi / 180; var MAGENTA = [0.85, 0.1, 0.65]; var BLUE = [0, 0.62, 0.84]; var GREEN = [0.4, 0.7, 0.4]; var WHITE = [1, 1, 1];

# What each layer shows. `find` lists the things nearby, now and then; `draw` makes a symbol; `mark` sets its text and colour.
var _around = func(map, test, most = 30) { var out = []; var here = { lat: map._lat, lon: map._lon }; foreach (var n; globals._navdata) if (test(n.type) and globals.courseAndDistance(here, n)[1] < map._range * 1.3) append(out, n); return size(out) > most ? subvec(sort(out, func(a, b) globals.courseAndDistance(here, a)[1] - globals.courseAndDistance(here, b)[1]), 0, most) : out };
var _route = func(layer) { var driver = layer.options != nil ? layer.options["route_driver"] : nil; if (driver == nil) return []; driver.update(); var out = []; for (var i = 0; i < driver.getPlanSize(0); i += 1) { var w = driver.getWP(0, i); if (w != nil) append(out, w) } return out };
var _tuned = func(f) { foreach (var i; [0, 1, 2, 3]) if (f != nil and getprop("/instrumentation/nav[" ~ i ~ "]/frequencies/selected-mhz") == f) return 1; return 0 };
var _name = func(g, x, y) { return g.createChild("text").setFont("LiberationFonts/LiberationSans-Regular.ttf").setFontSize(28).setTranslation(x, y).setColor(1, 1, 1) };
var _line = func(g, w = 3) { return g.createChild("path").setStrokeLineWidth(w) };
var KINDS = {
    "APT": { find: func(l) { return _around(l.map, func(t) t == "airport") }, draw: func(s) { s.path = _line(s.group); foreach (var a; [0, 45, 90, 135]) { var (x, y) = [15 * math.cos(a * D), 15 * math.sin(a * D)]; s.path.moveTo(-x, -y).lineTo(x, y) } s.path.setColor(MAGENTA); s.text = _name(s.group, 20, 24) }, mark: func(s, n) { s.text.setText(n.id) } },
    "VOR-airbus": { find: func(l) { return _around(l.map, func(t) t == "VOR" or t == "DME") }, draw: func(s) { s.path = _line(s.group).moveTo(-15, 0).lineTo(15, 0).moveTo(0, -15).lineTo(0, 15).moveTo(-9, 0).arcSmallCW(9, 9, 0, 18, 0).arcSmallCW(9, 9, 0, -18, 0); s.text = _name(s.group, 20, 24) }, mark: func(s, n) { s.text.setText(n.id); s.path.setColor(_tuned(n.frequency) ? BLUE : MAGENTA) } },
    "NDB": { find: func(l) { return _around(l.map, func(t) t == "NDB") }, draw: func(s) { s.path = _line(s.group).moveTo(-15, 15).lineTo(0, -15).lineTo(15, 15).close().setColor(MAGENTA); s.text = _name(s.group, 20, 24) }, mark: func(s, n) { s.text.setText(n.id) } },
    "FIX": { find: func(l) { return _around(l.map, func(t) t == "fix") }, draw: func(s) { s.path = _line(s.group).moveTo(-10, 0).lineTo(0, -17).lineTo(10, 0).lineTo(0, 17).close().setColor(MAGENTA); s.text = _name(s.group, 20, 24) }, mark: func(s, n) { s.text.setText(n.id) } },
    "WPT-airbus": {
        find: func(l) { l.next = getprop("/autopilot/route-manager/current-wp"); var out = []; var i = 0; foreach (var w; _route(l)) { if (w.wp_type != "discontinuity" and w.wp_type != "vectors" and w.wp_type != "runway") append(out, { id: w.wp_name, lat: w.wp_lat, lon: w.wp_lon, next: i == l.next, alt: w["alt_cstr"], alt_kind: w["alt_cstr_type"] }); i += 1 } return out },
        draw: func(s) { s.path = _line(s.group, 4).moveTo(-12, 0).lineTo(0, -12).lineTo(12, 0).lineTo(0, 12).close(); s.text = _name(s.group, 20, -8); s.more = _name(s.group, 20, 22).setColor(MAGENTA) },
        mark: func(s, n) { var c = n.next ? WHITE : GREEN; s.path.setColor(c); s.text.setText(n.id).setColor(c); s.more.setText(s.layer["toggle_cstr"] and n.alt != nil and n.alt > 0 ? (n.alt_kind == "above" ? "+" : n.alt_kind == "below" ? "-" : "") ~ sprintf("%d", n.alt) : "") },
    },
    # In the plan mode the map stands still and the aircraft moves over it.
    "APS": { find: func(l) { return [{ lat: 0, lon: 0 }] }, draw: func(s) { s.path = _line(s.group, 5).moveTo(0, -30).lineTo(0, 30).moveTo(-28, -4).lineTo(28, -4).moveTo(-11, 22).lineTo(11, 22).setColor(1, 1, 0) }, mark: func(s, n) { }, move: func(s, n) { n.lat = getprop("/position/latitude-deg"); n.lon = getprop("/position/longitude-deg"); s.group.setRotation((getprop("/orientation/heading-deg") - s.layer.map._hdg) * D) } },
};
var Layer = {
    getOption: func(k, d = nil) { return me.options != nil and me.options[k] != nil ? me.options[k] : d },
    getStyle: func(k, d = nil) { var v = me.style != nil ? me.style[k] : nil; if (typeof(v) == "func") v = call(v, [], me); return v == nil ? d : v },
    update: func { if (me.kind == nil or me.map["_lat"] == nil or !me.group.getVisible()) return; me.list = me.kind.find(me); while (size(me.pool) < size(me.list)) { var s = { layer: me, group: me.group.createChild("group") }; me.kind.draw(s); append(me.pool, s) } forindex (var i; me.pool) { me.pool[i].group.setVisible(i < size(me.list)); if (i < size(me.list)) me.kind.mark(me.pool[i], me.list[i]) } me.place() },
    # Moves the symbols to where they are seen from the aircraft now.
    place: func { forindex (var i; me.list) { if (me.kind["move"] != nil) me.kind.move(me.pool[i], me.list[i]); me.pool[i].group.setTranslation(me.map._screen(me.list[i].lat, me.list[i].lon)) } },
};
var Route = {
    parents: [Layer],
    update: func { if (me.map["_lat"] == nil or !me.group.getVisible()) return; if (me["line"] == nil) me.line = _line(me.group, 5); me.list = []; var gap = 1; foreach (var w; _route(me)) { if (w.wp_type == "discontinuity" or w.wp_type == "vectors") { gap = 1; continue } append(me.list, [w.wp_lat, w.wp_lon, gap]); gap = 0 } me.line.setColor(me.getStyle("color", GREEN)); me.line.setStrokeDashArray(me.getStyle("line_dash", [])); me.place() },
    place: func { if (me["line"] == nil) return; me.line.reset(); foreach (var p; me.list) { var at = me.map._screen(p[0], p[1]); if (p[2]) me.line.moveTo(at[0], at[1]); else me.line.lineTo(at[0], at[1]) } },
};
# The departure and arrival runways, to scale.
var Runways = {
    parents: [Layer],
    update: func { if (me.map["_lat"] == nil or !me.group.getVisible()) return; if (me["line"] == nil) me.line = _line(me.group, 4).setColor(1, 1, 1); me.list = []; var driver = me.getOption("route_driver"); if (driver == nil) return; driver.update(); var fp = driver.getFlightPlan(0); foreach (var r; [fp.departure_runway, fp.destination_runway]) if (r != nil) append(me.list, [r, globals.greatCircleMove(r, r.heading, r.length / 1852)]); me.place() },
    place: func { if (me["line"] == nil) return; me.line.reset(); foreach (var r; me.list) { var (a, b) = [me.map._screen(r[0].lat, r[0].lon), me.map._screen(r[1].lat, r[1].lon)]; var (x, y) = [b[0] - a[0], b[1] - a[1]]; var l = math.max(0.01, math.sqrt(x * x + y * y)); x = x / l * 6; y = y / l * 6; me.line.moveTo(a[0] - y, a[1] + x).lineTo(b[0] - y, b[1] + x).moveTo(a[0] + y, a[1] - x).lineTo(b[0] + y, b[1] - x) } },
};
# These are given to every map a script makes.
canvas._map = {
    setController: func(c) { me.controller = typeof(c) == "hash" ? c : {}; me.controller.map = me; return me }, getController: func { return me["controller"] },
    getRange: func { return me["_range"] }, setRange: func(r) { me._range = r; return me }, getPosCoord: func { return me["_lat"] == nil ? nil : geo.Coord.new().set_latlon(me._lat, me._lon) },
    addLayer: func(factory = nil, type_arg = nil, priority = nil, style = nil, opts = nil, visible = 1, options = nil) {
        if (me["layers"] == nil) me.layers = {}; var l = { parents: [type_arg == "RTE" ? Route : type_arg == "RWY-profile" ? Runways : Layer], type: type_arg, kind: KINDS[type_arg], map: me, options: opts == nil ? options : opts, style: style, list: [], pool: [], group: me.createChild("group", type_arg) };
        if (priority != nil) l.group.set("z-index", priority); l.group.setVisible(visible); me.layers[type_arg] = l; return l;
    },
    getLayer: func(name) { return me["layers"] == nil ? nil : me.layers[name] },
    # Called with hdg, range and alt as named values around it.
    setPos: func { me._lat = arg[0]; me._lon = arg[1]; if (hdg != nil) me._hdg = hdg; if (range != nil) me._range = range; me._cos = math.cos(me._lat * D); me._turn = [math.cos(me._hdg * D), math.sin(me._hdg * D)]; me._scale = 60 * 700 / me._range;
        # A new route, the next leg of it, or the autopilot taking it up: the line, its points and runways are looked up again.
        var plan = ""; foreach (var k; ["/autopilot/route-manager/version", "/autopilot/route-manager/current-wp", "/it-autoflight/output/lat"]) { var v = getprop(k); plan = plan ~ (v == nil ? "-" : v) ~ "|" } if (me["layers"] != nil and me["_plan"] != plan) { me._plan = plan; foreach (var k; ["RTE", "WPT-airbus", "RWY-profile"]) if (me.layers[k] != nil) me.layers[k].update() }
        if (me["layers"] != nil) foreach (var k; keys(me.layers)) if (size(me.layers[k].list) and me.layers[k].group.getVisible()) me.layers[k].place(); return me },
    _screen: func(lat, lon) { var (n, e) = [(lat - me._lat) * me._scale, (lon - me._lon) * me._cos * me._scale]; return [e * me._turn[0] - n * me._turn[1], -(n * me._turn[0] + e * me._turn[1])] },
    update: func(test = nil) { if (me["layers"] != nil) foreach (var k; keys(me.layers)) if (test == nil or test(me.layers[k])) me.layers[k].update(); return me },
};
