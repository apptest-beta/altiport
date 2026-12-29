# Small stand-ins for the FlightGear library modules aircraft use. Written for Altiport.
globals.aircraft = {
    # A door, hatch or window that swings between 0 and 1.
    door: {
        new: func(node, swingtime, pos = 0) {
            var m = { parents: [globals.aircraft.door], swingtime: swingtime };
            m.node = typeof(node) == "scalar" ? props.globals.getNode(node, 1) : node;
            m.enabledN = m.node.initNode("enabled", 1, "BOOL");
            m.positionN = m.node.initNode("position-norm", pos, "DOUBLE");
            m.target = m.positionN.getValue() < 0.5;
            return m;
        },
        enable: func(v) { me.enabledN.setBoolValue(v); return me },
        setpos: func(p) { me.positionN.setDoubleValue(p); me.target = p < 0.5; return me },
        getpos: func { me.positionN.getValue() },
        move: func(t) {
            var pos = me.positionN.getValue();
            if (me.enabledN.getBoolValue() and pos != t) interpolate(me.positionN, t, math.abs(pos - t) * me.swingtime);
            me.target = !t;
            return me;
        },
        toggle: func { me.move(me.target) }, open: func { me.move(1) }, close: func { me.move(0) },
        stop: func { interpolate(me.positionN); return me },
    },
    # A blinking light: pattern holds on, off, on, off... seconds.
    light: {
        new: func(node, pattern, switch = nil) {
            var m = { parents: [globals.aircraft.light], pattern: pattern, index: 0 };
            m.node = typeof(node) == "scalar" ? props.globals.getNode(node, 1) : node;
            m.switchN = switch == nil ? m.node.initNode("enabled", 1, "BOOL") : (typeof(switch) == "scalar" ? props.globals.getNode(switch, 1) : switch);
            m.stateN = m.node.initNode("state", 0, "BOOL");
            m.timer = maketimer(0.1, func { m.step() });
            m.timer.singleShot = 1;
            setlistener(m.switchN, func(n) { n.getBoolValue() ? m.on() : m.off() }, 1, 0);
            return m;
        },
        on: func { me.index = 0; me.step() },
        off: func { me.timer.stop(); me.stateN.setBoolValue(0) },
        step: func {
            me.stateN.setBoolValue(!math.mod(me.index, 2));
            me.timer.restart(me.pattern[me.index]);
            me.index = math.mod(me.index + 1, size(me.pattern));
        },
        "switch": func(v) { me.switchN.setBoolValue(v); return me }, toggle: func { me.switchN.toggleBoolValue(); return me },
    },
    # Counts seconds into a property while it runs.
    timer: {
        new: func(prop, res = 1, save = 1) {
            var m = { parents: [globals.aircraft.timer] };
            m.node = typeof(prop) == "scalar" ? props.globals.getNode(prop, 1) : prop;
            if (m.node.getValue() == nil) m.node.setDoubleValue(0);
            m.loop = maketimer(res, func { m.node.setDoubleValue((m.node.getValue() or 0) + res) });
            return m;
        },
        start: func { me.loop.start(); return me }, stop: func { me.loop.stop(); return me }, reset: func { me.node.setDoubleValue(0); return me }, del: func { me.stop() },
    },
    data: { add: func { }, save: func { }, load: func { } },
    livery: { init: func { }, select: func { }, dialog: { toggle: func { }, open: func { } } },
    tyresmoke: { new: func { return { parents: [globals.aircraft.tyresmoke] } }, update: func { }, del: func { } },
    tyresmoke_system: { new: func { return { parents: [globals.aircraft.tyresmoke_system] } }, update: func { }, del: func { } },
    rain: { init: func { }, update: func { } },
};
globals.screen = { log: { write: func(t, r = 1, g = 1, b = 1) { gui.popupTip(t) } }, display: { new: func { return { parents: [globals.screen.display] } }, add: func { }, redraw: func { }, close: func { }, toggle: func { }, setcolor: func { }, setfont: func { } } };
foreach (var c; ["red", "green", "blue", "yellow", "white", "grey", "black", "cyan", "magenta"]) globals.screen[c] = func(t) { gui.popupTip(t) };
gui.Dialog = { new: func { return { parents: [gui.Dialog] } }, open: func { }, close: func { }, toggle: func { }, del: func { }, is_open: func { 0 } };
gui.OverlaySelector = { new: func { return { parents: [gui.OverlaySelector] } }, open: func { }, close: func { }, toggle: func { } };
globals._setlistener = globals.setlistener;
gui.menuBind = gui.showDialog = gui.dialog_apply = gui.dialog_update = func { };
globals.bits = {
    "switch": func(n, bit, v) { var m = math.pow(2, bit); var has = math.mod(int(n / m), 2); return v ? (has ? n : n + m) : (has ? n - m : n) },
    test: func(n, bit) { return math.mod(int(n / math.pow(2, bit)), 2) }, set: func(n, bit) { return globals.bits["switch"](n, bit, 1) }, clear: func(n, bit) { return globals.bits["switch"](n, bit, 0) },
};
globals.D2R = math.pi / 180; globals.R2D = 180 / math.pi; globals.FT2M = 0.3048; globals.M2FT = 1 / 0.3048; globals.NM2M = 1852; globals.M2NM = 1 / 1852; globals.KT2MPS = 1852 / 3600; globals.MPS2KT = 3600 / 1852; globals.LB2KG = 0.45359237; globals.KG2LB = 1 / 0.45359237; globals.GAL2L = 3.785411784; globals.L2GAL = 1 / 3.785411784; globals.INHG2HPA = 33.8638866667; globals.LOG_INFO = 3; globals.LOG_WARN = 4; globals.LOG_ALERT = 5; globals.LOG_DEBUG = 2;
globals.D = globals.D2R; globals.R = globals.R2D;
globals.geo = {
    ERAD: 6378138.12,
    normdeg: func(a) { return math.mod(a, 360) }, normdeg180: func(a) { return math.mod(a + 180, 360) - 180 },
    elevation: func(lat, lon) { return getprop("/position/ground-elev-m") },
    aircraft_position: func { return globals.geo.Coord.new().set_latlon(getprop("/position/latitude-deg") or 0, getprop("/position/longitude-deg") or 0, (getprop("/position/altitude-ft") or 0) * 0.3048) },
    put_model: func { return nil },
    Coord: {
        new: func(c = nil) { var m = { parents: [globals.geo.Coord], _lat: 0, _lon: 0, _alt: 0 }; if (c != nil) m.set(c); return m },
        set: func(c) { me._lat = c._lat; me._lon = c._lon; me._alt = c._alt; return me }, set_latlon: func(lat, lon, alt = 0) { me._lat = lat; me._lon = lon; me._alt = alt; return me },
        set_lat: func(v) { me._lat = v; return me }, set_lon: func(v) { me._lon = v; return me }, set_alt: func(v) { me._alt = v; return me },
        lat: func { me._lat }, lon: func { me._lon }, alt: func { me._alt }, is_defined: func { 1 }, latlon: func { [me._lat, me._lon, me._alt] },
        # Flat-earth maths, good to a few kilometres, which is all aircraft scripts ask for.
        course_to: func(o) { var e = (o._lon - me._lon) * math.cos(me._lat * globals.D2R); return math.mod(math.atan2(e, o._lat - me._lat) * globals.R2D, 360) },
        distance_to: func(o) { var e = (o._lon - me._lon) * math.cos(me._lat * globals.D2R); var n = o._lat - me._lat; return math.sqrt(e * e + n * n) * globals.D2R * globals.geo.ERAD },
        direct_distance_to: func(o) { var d = me.distance_to(o); var h = o._alt - me._alt; return math.sqrt(d * d + h * h) },
        apply_course_distance: func(c, d) { var k = d / globals.geo.ERAD * globals.R2D; me._lon += math.sin(c * globals.D2R) * k / math.cos(me._lat * globals.D2R); me._lat += math.cos(c * globals.D2R) * k; return me },
    },
};
globals.controls = {
    THROTTLE_RATE: 0.33, fullBrakeTime: 0.5, perIndexAxisHandler: func { return func { } }, perEngineSelectedAxisHandler: func { return func { } }, throttleMouse: func { }, applyBrakes: func(v, which = 0) { if (which <= 0) interpolate("/controls/gear/brake-left", v, 0.5); if (which >= 0) interpolate("/controls/gear/brake-right", v, 0.5) },
    flapsDown: func(step) { if (step) setprop("/controls/flight/flaps", std.max(0, std.min(1, (getprop("/controls/flight/flaps") or 0) + step / 3))) },
    startEngine: func(v = 1) { setprop("/controls/switches/starter", v) }, stepMagnetos: func(c) { }, adjMixture: func(d) { }, mixtureAxis: func { }, gearDown: func(v) { },
};
globals.view = { index: 0, current: nil, stepView: func { }, setViewByIndex: func { }, resetView: func { }, indexof: func { return nil }, manager: { register: func { } } };
globals.debug = { dump: func { }, warn: func { }, backtrace: func { }, string: func(v) { return "" } };
globals.os = { path: { new: func(p = "") { return { parents: [globals.os.path], realpath: p, exists: func { 0 } } } } };
globals.emesary = { GlobalTransmitter: { Register: func { }, NotifyAll: func { }, DeRegister: func { } } };

globals.abs = func(v) { return v < 0 ? -v : v };
globals.positioned = {
    # Course in degrees and distance in nautical miles.
    courseAndDistance: func(a, b = nil) { if (b == nil) { b = a; a = globals.geo.aircraft_position() } return [a.course_to(b), a.distance_to(b) * globals.M2NM] },
    findWithinRange: func { return [] }, findByIdent: func { return [] }, findAirportsWithinRange: func { return [] }, sortByRange: func { return [] },
};
# Pictures drawn by scripts. Nothing shows them, but the scripts that draw them also do other work.
globals.canvas = { Element: { del: func { }, getBoundingBox: func { return [0, 0, 0, 0] }, getElementById: func { return globals.canvas.element() }, createGroup: func { return globals.canvas.element() }, createChild: func { return globals.canvas.element() }, addPlacement: func { return globals.canvas.element() } } };
foreach (var m; ["set", "setText", "setTranslation", "setRotation", "setScale", "setAlignment", "setFont", "setFontSize", "setColor", "setColorFill", "setColorBackground", "setStrokeLineWidth", "setVisible", "setDrawMode", "setCenter", "show", "hide", "update", "moveTo", "lineTo", "close", "reset", "rect", "horiz", "vert", "setFile", "setSourceRect", "setSize", "removeAllChildren", "clear", "setMaxWidth", "enableUpdate", "updateText"]) globals.canvas.Element[m] = func { return me };
globals.canvas.element = func { return { parents: [globals.canvas.Element] } };
globals.canvas.new = func { return globals.canvas.element() };
globals.canvas.parsesvg = func { };
