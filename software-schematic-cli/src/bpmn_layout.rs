//! Headless default BPMN layout. Geometry is computed by the service, never supplied by callers.
use super::{Tag, attr, attribute, error, find, opening, tags};
use crate::Result;
use std::{
    cmp::{Ordering, Reverse},
    collections::{BTreeMap, BinaryHeap},
};

#[derive(Clone, Copy, Debug, PartialEq, serde::Deserialize)]
struct Point {
    x: f64,
    y: f64,
}
#[derive(Clone, Copy, Debug)]
struct Rect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}
impl Rect {
    fn mid(self) -> Point {
        Point {
            x: self.x + self.w / 2.,
            y: self.y + self.h / 2.,
        }
    }
    fn ports(self) -> [Point; 4] {
        let c = self.mid();
        [
            Point {
                x: self.x + self.w,
                y: c.y,
            },
            Point {
                x: c.x,
                y: self.y + self.h,
            },
            Point { x: self.x, y: c.y },
            Point { x: c.x, y: self.y },
        ]
    }
    fn overlaps(self, b: Rect) -> bool {
        self.x < b.x + b.w && self.x + self.w > b.x && self.y < b.y + b.h && self.y + self.h > b.y
    }
    fn blocks(self, a: Point, b: Point) -> bool {
        if a.x == b.x {
            a.x > self.x
                && a.x < self.x + self.w
                && a.y.min(b.y) < self.y + self.h
                && a.y.max(b.y) > self.y
        } else {
            a.y > self.y
                && a.y < self.y + self.h
                && a.x.min(b.x) < self.x + self.w
                && a.x.max(b.x) > self.x
        }
    }
}
fn number(t: &Tag, key: &str) -> Result<f64> {
    attribute(t, key)
        .and_then(|v| v.parse::<f64>().ok())
        .filter(|v| v.is_finite())
        .ok_or_else(|| error("layout reset requires finite saved bounds"))
}
fn rect(t: &Tag) -> Result<Rect> {
    let r = Rect {
        x: number(t, "x")?,
        y: number(t, "y")?,
        w: number(t, "width")?,
        h: number(t, "height")?,
    };
    if r.w <= 0. || r.h <= 0. {
        return Err(error("layout reset requires positive shape bounds"));
    }
    Ok(r)
}
fn bounds_tag<'a>(list: &'a [Tag], parent: &Tag) -> Result<&'a Tag> {
    list.iter()
        .find(|t| {
            t.start > parent.start
                && t.end < parent.end
                && t.name.rsplit(':').next() == Some("Bounds")
        })
        .ok_or_else(|| error("layout reset requires saved DI bounds"))
}
fn with_rect(t: &Tag, r: Rect) -> Result<String> {
    let mut a = t.attrs.clone();
    for (key, value) in [("x", r.x), ("y", r.y), ("width", r.w), ("height", r.h)] {
        let v = a
            .iter_mut()
            .find(|(k, _)| k == key)
            .ok_or_else(|| error("missing bounds attribute"))?;
        v.1 = value.to_string();
    }
    opening(&t.name, &a, t.empty)
}
fn distance(a: Point, b: Point) -> f64 {
    (a.x - b.x).abs() + (a.y - b.y).abs()
}
#[derive(Clone, Copy, PartialEq)]
struct Cost(f64);
impl Eq for Cost {}
impl PartialOrd for Cost {
    fn partial_cmp(&self, b: &Self) -> Option<Ordering> {
        Some(self.cmp(b))
    }
}
impl Ord for Cost {
    fn cmp(&self, b: &Self) -> Ordering {
        self.0.total_cmp(&b.0)
    }
}
fn congestion(a: Point, b: Point, used: &[Vec<Point>]) -> f64 {
    let mut cost = 0.;
    for path in used {
        for s in path.windows(2) {
            let (c, d) = (s[0], s[1]);
            if a.y == b.y && c.y == d.y && a.y == c.y {
                cost +=
                    (a.x.max(b.x).min(c.x.max(d.x)) - a.x.min(b.x).max(c.x.min(d.x))).max(0.) * 3.;
            } else if a.x == b.x && c.x == d.x && a.x == c.x {
                cost +=
                    (a.y.max(b.y).min(c.y.max(d.y)) - a.y.min(b.y).max(c.y.min(d.y))).max(0.) * 3.;
            } else if (a.x == b.x
                && c.y == d.y
                && a.x > c.x.min(d.x)
                && a.x < c.x.max(d.x)
                && c.y > a.y.min(b.y)
                && c.y < a.y.max(b.y))
                || (a.y == b.y
                    && c.x == d.x
                    && c.x > a.x.min(b.x)
                    && c.x < a.x.max(b.x)
                    && a.y > c.y.min(d.y)
                    && a.y < c.y.max(d.y))
            {
                cost += 60.;
            }
        }
    }
    cost
}
// A rectilinear visibility grid with multi-source shortest paths. Only cardinal shape
// extrema are docked, so the same rule works for rectangles, circles and diamonds.
fn route(
    source: Rect,
    target: Rect,
    obstacles: &[Rect],
    used: &[Vec<Point>],
) -> Result<Vec<Point>> {
    let sp = source.ports();
    let tp = target.ports();
    let mut xs = vec![];
    let mut ys = vec![];
    for r in obstacles {
        for gap in [18., 36., 54.] {
            xs.extend([r.x - gap, r.x + r.w + gap]);
            ys.extend([r.y - gap, r.y + r.h + gap]);
        }
    }
    for p in sp.iter().chain(tp.iter()) {
        xs.push(p.x);
        ys.push(p.y);
    }
    xs.sort_by(f64::total_cmp);
    xs.dedup();
    ys.sort_by(f64::total_cmp);
    ys.dedup();
    if xs.len() * ys.len() > 200_000 {
        return Err(error(
            "diagram is too large for a bounded automatic layout reset",
        ));
    }
    let nx = xs.len();
    let ny = ys.len();
    let point = |i: usize| Point {
        x: xs[i % nx],
        y: ys[i / nx],
    };
    let index = |p: Point| {
        ys.binary_search_by(|y| y.total_cmp(&p.y)).unwrap() * nx
            + xs.binary_search_by(|x| x.total_cmp(&p.x)).unwrap()
    };
    let mut costs = vec![f64::INFINITY; nx * ny * 2];
    let mut prev = vec![usize::MAX; costs.len()];
    let mut heap = BinaryHeap::new();
    for (k, p) in sp.iter().enumerate() {
        let dir = if k % 2 == 0 { 0 } else { 1 };
        let state = index(*p) * 2 + dir;
        costs[state] = 0.;
        heap.push(Reverse((Cost(0.), state)));
    }
    let targets: Vec<_> = tp
        .iter()
        .enumerate()
        .map(|(k, p)| (index(*p) * 2 + if k % 2 == 0 { 0 } else { 1 }, *p))
        .collect();
    let mut finish = None;
    while let Some(Reverse((Cost(cost), state))) = heap.pop() {
        if cost > costs[state] {
            continue;
        }
        if targets.iter().any(|(s, _)| *s == state) {
            finish = Some(state);
            break;
        }
        let i = state / 2;
        let a = point(i);
        let x = i % nx;
        let y = i / nx;
        let candidates = [
            if x > 0 { Some(i - 1) } else { None },
            if x + 1 < nx { Some(i + 1) } else { None },
            if y > 0 { Some(i - nx) } else { None },
            if y + 1 < ny { Some(i + nx) } else { None },
        ];
        for j in candidates.into_iter().flatten() {
            let b = point(j);
            let dir = if a.y == b.y { 0 } else { 1 };
            if obstacles.iter().any(|r| r.blocks(a, b)) {
                continue;
            }
            // Do not follow the boundary tangent at docking points.
            if prev[state] == usize::MAX && state % 2 != dir {
                continue;
            }
            let next = j * 2 + dir;
            let c = cost
                + distance(a, b)
                + if dir != state % 2 { 25. } else { 0. }
                + congestion(a, b, used);
            if c < costs[next] {
                costs[next] = c;
                prev[next] = state;
                heap.push(Reverse((Cost(c), next)));
            }
        }
    }
    let mut state = finish.ok_or_else(|| {
        error("no unobstructed automatic edge route; separate overlapping shapes first")
    })?;
    let mut path = vec![];
    loop {
        path.push(point(state / 2));
        if prev[state] == usize::MAX {
            break;
        }
        state = prev[state];
    }
    path.reverse();
    // Collapse collinear grid steps into standard orthogonal waypoints.
    let mut result: Vec<Point> = vec![];
    for p in path {
        while result.len() > 1 {
            let a = result[result.len() - 2];
            let b = result[result.len() - 1];
            if (a.x == b.x && b.x == p.x) || (a.y == b.y && b.y == p.y) {
                result.pop();
            } else {
                break;
            }
        }
        result.push(p);
    }
    if result.len() < 2 {
        return Err(error("cannot route overlapping edge endpoints"));
    }
    Ok(result)
}

fn label_rect(name: &str, center: Point) -> Rect {
    // The modeler's default external label width is 90px. Wrap words rather than
    // enlarging the event/gateway to accommodate its name.
    let mut lines = 1;
    let mut columns = 0;
    for word in name.split_whitespace() {
        let n = word.chars().count();
        if columns > 0 && columns + 1 + n > 15 {
            lines += 1;
            columns = n;
        } else {
            columns += n + 1;
        }
    }
    Rect {
        x: center.x - 45.,
        y: center.y,
        w: 90.,
        h: (lines as f64) * 14.,
    }
}
fn label_xml(r: Rect) -> Result<String> {
    Ok(opening(
        "bpmndi:BPMNLabel",
        &[attr(
            "xmlns:bpmndi",
            "http://www.omg.org/spec/BPMN/20100524/DI",
        )],
        false,
    )? + &opening(
        "dc:Bounds",
        &[
            attr("xmlns:dc", "http://www.omg.org/spec/DD/20100524/DC"),
            attr("x", &r.x.to_string()),
            attr("y", &r.y.to_string()),
            attr("width", &r.w.to_string()),
            attr("height", &r.h.to_string()),
        ],
        true,
    )? + "</bpmndi:BPMNLabel>")
}
fn place_edge_label(
    mut r: Rect,
    path: &[Point],
    occupied: &[Rect],
    routes: &[Vec<Point>],
) -> Result<Rect> {
    let mut best: Option<(f64, Rect)> = None;
    for segment in path.windows(2) {
        let (a, b) = (segment[0], segment[1]);
        for fraction in [0.5, 0.25, 0.75] {
            let x = a.x + (b.x - a.x) * fraction;
            let y = a.y + (b.y - a.y) * fraction;
            for gap in [8., 24., 40., 64., 96., 128., 160., 224., 288.] {
                for side in [-1., 1.] {
                    r.x = if a.y == b.y {
                        x - r.w / 2.
                    } else if side < 0. {
                        x - r.w - gap
                    } else {
                        x + gap
                    };
                    r.y = if a.y == b.y {
                        if side < 0. { y - r.h - gap } else { y + gap }
                    } else {
                        y - r.h / 2.
                    };
                    let clearance = Rect {
                        x: r.x - 3.,
                        y: r.y - 3.,
                        w: r.w + 6.,
                        h: r.h + 6.,
                    };
                    if occupied.iter().any(|o| o.overlaps(clearance))
                        || routes
                            .iter()
                            .flat_map(|p| p.windows(2))
                            .any(|s| clearance.blocks(s[0], s[1]))
                    {
                        continue;
                    }
                    let label_length = if a.y == b.y { r.w } else { r.h };
                    let score = gap
                        + (label_length - distance(a, b)).max(0.) * 2.
                        + (fraction - 0.5_f64).abs() * 16.;
                    if best.as_ref().is_none_or(|(old, _)| score < *old) {
                        best = Some((score, r));
                    }
                }
            }
        }
    }
    best.map(|(_, r)| r).ok_or_else(|| {
        error("no collision-free automatic label placement; separate dense shapes first")
    })
}

pub(super) fn reset(xml: &str) -> Result<String> {
    let list = tags(xml)?;
    let mut replacements = vec![];
    let mut shapes = BTreeMap::new();
    let mut obstacles = vec![];
    let mut labels = vec![];
    for shape in list
        .iter()
        .filter(|t| t.name.rsplit(':').next() == Some("BPMNShape"))
    {
        let id =
            attribute(shape, "bpmnElement").ok_or_else(|| error("shape missing bpmnElement"))?;
        let semantic = find(&list, id)?;
        let kind = semantic.name.rsplit(':').next().unwrap_or("");
        let b = bounds_tag(&list, shape)?;
        let mut r = rect(b)?;
        let size = if kind.ends_with("Event") {
            Some(36.)
        } else if kind.ends_with("Gateway") {
            Some(50.)
        } else {
            None
        };
        if let Some(size) = size {
            let c = r.mid();
            r = Rect {
                x: c.x - size / 2.,
                y: c.y - size / 2.,
                w: size,
                h: size,
            };
            replacements.push((b.start, b.open_end, with_rect(b, r)?));
            // External labels follow their shapes rather than the old oversized boxes.
            let external: Vec<_> = list
                .iter()
                .filter(|t| {
                    t.start > shape.start
                        && t.end < shape.end
                        && t.name.rsplit(':').next() == Some("BPMNLabel")
                })
                .collect();
            for label in &external {
                let lb = bounds_tag(&list, label)?;
                let lr = label_rect(
                    attribute(semantic, "name").unwrap_or(""),
                    Point {
                        x: c.x,
                        y: r.y + r.h + 8.,
                    },
                );
                replacements.push((lb.start, lb.open_end, with_rect(lb, lr)?));
                labels.push(lr);
            }
            if external.is_empty() {
                if let Some(name) = attribute(semantic, "name").filter(|s| !s.is_empty()) {
                    let lr = label_rect(
                        name,
                        Point {
                            x: c.x,
                            y: r.y + r.h + 8.,
                        },
                    );
                    replacements.push((shape.close_start, shape.close_start, label_xml(lr)?));
                    labels.push(lr);
                }
            }
        }
        shapes.insert(id.to_string(), r);
        if !matches!(kind, "participant" | "lane" | "group")
            && attribute(shape, "isExpanded") != Some("true")
        {
            obstacles.push(r);
        }
    }
    obstacles.extend(labels.iter().copied());
    let mut occupied = obstacles.clone();
    let mut used = vec![];
    let edges: Vec<_> = list
        .iter()
        .filter(|t| t.name.rsplit(':').next() == Some("BPMNEdge"))
        .collect();
    for edge in &edges {
        let id = attribute(edge, "bpmnElement").ok_or_else(|| error("edge missing bpmnElement"))?;
        let semantic = find(&list, id)?;
        let s = attribute(semantic, "sourceRef")
            .and_then(|id| shapes.get(id))
            .ok_or_else(|| error("edge source has no saved shape"))?;
        let t = attribute(semantic, "targetRef")
            .and_then(|id| shapes.get(id))
            .ok_or_else(|| error("edge target has no saved shape"))?;
        let path = route(*s, *t, &obstacles, &used)?;
        let mut body = String::new();
        for p in &path {
            body += &opening(
                "di:waypoint",
                &[
                    attr("xmlns:di", "http://www.omg.org/spec/DD/20100524/DI"),
                    attr("x", &p.x.to_string()),
                    attr("y", &p.y.to_string()),
                ],
                true,
            )?;
        }
        // Keep edge attributes and extension children; replace only waypoint children.
        let waypoints: Vec<_> = list
            .iter()
            .filter(|t| {
                t.start > edge.start
                    && t.end < edge.end
                    && t.name.rsplit(':').next() == Some("waypoint")
            })
            .collect();
        if waypoints.is_empty() {
            return Err(error("edge has no saved waypoints"));
        }
        for (i, w) in waypoints.iter().enumerate() {
            replacements.push((
                w.start,
                w.end,
                if i == 0 { body.clone() } else { String::new() },
            ));
        }
        used.push(path);
    }
    // Place all edge labels only after every route is known, so later edges cannot
    // cross earlier labels. Normalize legacy label boxes to standard external labels.
    for (edge, path) in edges.iter().zip(&used) {
        let semantic = find(&list, attribute(edge, "bpmnElement").unwrap())?;
        let name = attribute(semantic, "name").unwrap_or("");
        let labels: Vec<_> = list
            .iter()
            .filter(|t| {
                t.start > edge.start
                    && t.end < edge.end
                    && t.name.rsplit(':').next() == Some("BPMNLabel")
            })
            .collect();
        for label in &labels {
            let b = bounds_tag(&list, label)?;
            let r = place_edge_label(label_rect(name, path[0]), path, &occupied, &used)?;
            occupied.push(r);
            replacements.push((b.start, b.open_end, with_rect(b, r)?));
        }
        if labels.is_empty() && !name.is_empty() {
            let r = place_edge_label(label_rect(name, path[0]), path, &occupied, &used)?;
            replacements.push((edge.close_start, edge.close_start, label_xml(r)?));
            occupied.push(r);
        }
    }
    replacements.sort_by_key(|r| Reverse(r.0));
    let mut output = xml.to_string();
    for (a, b, text) in replacements {
        output.replace_range(a..b, &text);
    }
    tags(&output)?;
    Ok(output)
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct EngineGeometry {
    engine: String,
    shapes: Vec<EngineShape>,
    edges: Vec<EngineEdge>,
    labels: Vec<EngineShape>,
}
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct EngineShape {
    id: String,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    #[serde(default)]
    horizontal: Option<bool>,
}
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct EngineEdge {
    id: String,
    waypoints: Vec<Point>,
}

fn engine_geometry(xml: &str) -> Result<EngineGeometry> {
    use std::{
        io::Write,
        process::{Command, Stdio},
        time::{Duration, Instant},
    };
    if xml.len() > 2 * 1024 * 1024 {
        return Err(error("BPMN reflow input exceeds 2 MiB"));
    }
    let dir = tempfile::tempdir()?;
    let helper = dir.path().join("bpmn-auto-layout.cjs");
    let input = dir.path().join("input.bpmn");
    let output = dir.path().join("geometry.json");
    let diagnostic = dir.path().join("error.log");
    std::fs::write(&helper, include_bytes!("../assets/bpmn-auto-layout.cjs"))?;
    std::fs::write(&input, xml)?;
    let mut err = std::fs::File::create(&diagnostic)?;
    err.flush()?;
    let mut child = Command::new("node")
        .arg(&helper)
        .arg(&input)
        .arg(&output)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::from(err))
        .spawn()
        .map_err(|_| {
            error("BPMN reflow requires Node.js 22.12 or newer on the project service PATH")
        })?;
    let deadline = Instant::now() + Duration::from_secs(30);
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(error(
                "bpmn-auto-layout exceeded its 30-second deadline; no changes were saved",
            ));
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    if !status.success() {
        let detail = std::fs::read_to_string(diagnostic)
            .unwrap_or_default()
            .chars()
            .take(500)
            .collect::<String>();
        return Err(error(&format!("bpmn-auto-layout failed: {detail}")));
    }
    if std::fs::metadata(&output)?.len() > 4 * 1024 * 1024 {
        return Err(error("BPMN layout geometry exceeds 4 MiB"));
    }
    let result: EngineGeometry = serde_json::from_slice(&std::fs::read(output)?)?;
    if result.engine != "bpmn-auto-layout@2.0.0-alpha.2" {
        return Err(error("unexpected BPMN layout engine"));
    }
    Ok(result)
}

/// Use the pinned bpmn-auto-layout engine for positions and routes. Only its DI
/// geometry is transferred; original semantic XML, IDs and attached files survive.
pub(super) fn reflow(xml: &str) -> Result<String> {
    let list = tags(xml)?;
    let local = |t: &Tag| t.name.rsplit(':').next().unwrap_or("").to_string();
    if !list.iter().any(|t| local(t) == "process") {
        return Err(error("bpmn-auto-layout requires a process"));
    }
    let flow_scope = |id: &str| -> Result<String> {
        let element = find(&list, id)?;
        list.iter()
            .filter(|parent| {
                matches!(local(parent).as_str(), "process" | "subProcess")
                    && parent.open_end <= element.start
                    && parent.close_start >= element.end
            })
            .min_by_key(|parent| parent.end - parent.start)
            .and_then(|parent| parent.id.clone())
            .ok_or_else(|| error("flow node has no containing process or subprocess"))
    };
    for event in list.iter().filter(|t| local(t) == "boundaryEvent") {
        let event_id = attribute(event, "id").ok_or_else(|| error("boundary event ID missing"))?;
        let host_id = attribute(event, "attachedToRef")
            .ok_or_else(|| error("boundary event attachment missing"))?;
        let host = find(&list, host_id)
            .map_err(|_| error("boundary event attachment refers to a missing activity"))?;
        let kind = local(host);
        if !(kind.ends_with("Task")
            || matches!(kind.as_str(), "task" | "callActivity" | "subProcess"))
            || flow_scope(host_id)? != flow_scope(event_id)?
        {
            return Err(error(
                "boundary events must attach to an activity in the same process",
            ));
        }
    }
    // The engine owns geometry. The service still validates collaboration scope
    // independently: library output must never legitimize invalid BPMN semantics.
    for flow in list.iter().filter(|t| local(t) == "sequenceFlow") {
        let source = attribute(flow, "sourceRef").ok_or_else(|| error("flow source missing"))?;
        let target = attribute(flow, "targetRef").ok_or_else(|| error("flow target missing"))?;
        super::sequence_process(xml, source)?;
        super::sequence_process(xml, target)?;
        if flow_scope(source)? != flow_scope(target)? {
            return Err(error("sequence edges cannot cross pools"));
        }
    }
    for flow in list.iter().filter(|t| local(t) == "messageFlow") {
        let source = attribute(flow, "sourceRef").ok_or_else(|| error("message source missing"))?;
        let target = attribute(flow, "targetRef").ok_or_else(|| error("message target missing"))?;
        let source_pool = super::message_pool(xml, source)?;
        let target_pool = super::message_pool(xml, target)?;
        if source_pool == target_pool {
            return Err(error("message edges require different pools"));
        }
        let s = find(&list, &source_pool)?;
        let t = find(&list, &target_pool)?;
        if !list.iter().any(|c| {
            local(c) == "collaboration"
                && c.start < flow.start
                && c.end > flow.end
                && c.start < s.start
                && c.end > s.end
                && c.start < t.start
                && c.end > t.end
        }) {
            return Err(error(
                "message edge pools must share their owning collaboration",
            ));
        }
    }
    let geometry = engine_geometry(xml)?;
    let shapes: BTreeMap<_, _> = geometry
        .shapes
        .iter()
        .map(|s| {
            (
                s.id.as_str(),
                Rect {
                    x: s.x,
                    y: s.y,
                    w: s.width,
                    h: s.height,
                },
            )
        })
        .collect();
    let edges: BTreeMap<_, _> = geometry
        .edges
        .iter()
        .map(|e| (e.id.as_str(), e.waypoints.clone()))
        .collect();
    if shapes.len() != geometry.shapes.len() || edges.len() != geometry.edges.len() {
        return Err(error("layout engine returned duplicate IDs"));
    }
    let original_shapes: Vec<_> = list.iter().filter(|t| local(t) == "BPMNShape").collect();
    let original_edges: Vec<_> = list.iter().filter(|t| local(t) == "BPMNEdge").collect();
    if original_shapes.len() != shapes.len() || original_edges.len() != edges.len() {
        return Err(error(
            "layout engine omitted or added visual elements; no changes were saved",
        ));
    }
    let mut replacements = vec![];
    for shape in &original_shapes {
        let id = attribute(shape, "bpmnElement").unwrap();
        let r = *shapes
            .get(id)
            .ok_or_else(|| error("layout engine omitted a shape"))?;
        if ![r.x, r.y, r.w, r.h].iter().all(|v| v.is_finite()) || r.w <= 0. || r.h <= 0. {
            return Err(error("invalid engine shape bounds"));
        }
        let b = bounds_tag(&list, shape)?;
        replacements.push((b.start, b.open_end, with_rect(b, r)?));
        if let Some(horizontal) = geometry
            .shapes
            .iter()
            .find(|s| s.id == id)
            .and_then(|s| s.horizontal)
        {
            let mut attrs = shape.attrs.clone();
            if let Some(a) = attrs.iter_mut().find(|(key, _)| key == "isHorizontal") {
                a.1 = horizontal.to_string();
            } else {
                attrs.push(attr("isHorizontal", &horizontal.to_string()));
            }
            replacements.push((
                shape.start,
                shape.open_end,
                opening(&shape.name, &attrs, shape.empty)?,
            ));
        }
    }
    for edge in &original_edges {
        let id = attribute(edge, "bpmnElement").unwrap();
        let path = edges
            .get(id)
            .ok_or_else(|| error("layout engine omitted an edge"))?;
        if path.len() < 2 || path.iter().any(|p| !p.x.is_finite() || !p.y.is_finite()) {
            return Err(error("invalid engine edge route"));
        }
        let mut body = String::new();
        for p in path {
            body += &opening(
                "di:waypoint",
                &[
                    attr("xmlns:di", "http://www.omg.org/spec/DD/20100524/DI"),
                    attr("x", &p.x.to_string()),
                    attr("y", &p.y.to_string()),
                ],
                true,
            )?;
        }
        let saved: Vec<_> = list
            .iter()
            .filter(|t| t.start > edge.start && t.end < edge.end && local(t) == "waypoint")
            .collect();
        if saved.is_empty() {
            return Err(error("edge has no saved waypoints"));
        }
        for (i, t) in saved.iter().enumerate() {
            replacements.push((
                t.start,
                t.end,
                if i == 0 { body.clone() } else { String::new() },
            ));
        }
    }
    let labels: BTreeMap<_, _> = geometry
        .labels
        .iter()
        .map(|label| {
            (
                label.id.as_str(),
                Rect {
                    x: label.x,
                    y: label.y,
                    w: label.width,
                    h: label.height,
                },
            )
        })
        .collect();
    if labels.len() != geometry.labels.len() {
        return Err(error("layout engine returned duplicate label IDs"));
    }
    for (id, r) in &labels {
        if !shapes.contains_key(id) && !edges.contains_key(id) {
            return Err(error("layout engine returned an unknown label owner"));
        }
        if ![r.x, r.y, r.w, r.h].iter().all(|v| v.is_finite()) || r.w <= 0. || r.h <= 0. {
            return Err(error("invalid engine label bounds"));
        }
    }
    for element in original_shapes.iter().chain(original_edges.iter()) {
        let id = attribute(element, "bpmnElement").unwrap();
        let old_labels: Vec<_> = list
            .iter()
            .filter(|t| t.start > element.start && t.end < element.end && local(t) == "BPMNLabel")
            .collect();
        if old_labels.len() > 1 {
            return Err(error("element has multiple external labels"));
        }
        if let Some(r) = labels.get(id) {
            if let Some(old) = old_labels.first() {
                let b = bounds_tag(&list, old)?;
                replacements.push((b.start, b.open_end, with_rect(b, *r)?));
            } else {
                replacements.push((element.close_start, element.close_start, label_xml(*r)?));
            }
        } else {
            for old in old_labels {
                replacements.push((old.start, old.end, String::new()));
            }
        }
    }
    replacements.sort_by_key(|r| Reverse(r.0));
    let mut output = xml.to_string();
    for (a, b, text) in replacements {
        output.replace_range(a..b, &text);
    }
    tags(&output)?;
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reflow_supports_nested_subprocesses_and_boundary_attachments() {
        for expanded in [true, false] {
            let mut original = fixture().replace(
                "<bpmn:task id=\"Obstacle\" name=\"Activity\" ssw:implementationStatus=\"closed\"/>",
                r#"<bpmn:subProcess id="Obstacle" name="Activity" ssw:implementationStatus="closed"><bpmn:subProcess id="Nested"><bpmn:startEvent id="InnerStart"/><bpmn:task id="InnerTask"/><bpmn:endEvent id="InnerEnd"/><bpmn:sequenceFlow id="InnerFlow" sourceRef="InnerStart" targetRef="InnerTask"/><bpmn:sequenceFlow id="InnerFlow2" sourceRef="InnerTask" targetRef="InnerEnd"/></bpmn:subProcess></bpmn:subProcess><bpmn:boundaryEvent id="Timeout" attachedToRef="Obstacle" cancelActivity="false"><bpmn:timerEventDefinition/></bpmn:boundaryEvent><bpmn:sequenceFlow id="TimeoutFlow" sourceRef="Timeout" targetRef="End"/>"#,
            ).replace("bpmnElement=\"Obstacle\">", &format!("bpmnElement=\"Obstacle\" isExpanded=\"{expanded}\">"));
            let shape = |id: &str| {
                format!(
                    r#"<bpmndi:BPMNShape id="Shape_{id}" bpmnElement="{id}" isExpanded="{expanded}"><dc:Bounds x="250" y="100" width="100" height="80"/></bpmndi:BPMNShape>"#
                )
            };
            let edge = |id: &str| {
                format!(
                    r#"<bpmndi:BPMNEdge id="Edge_{id}" bpmnElement="{id}"><di:waypoint x="100" y="140"/><di:waypoint x="500" y="140"/></bpmndi:BPMNEdge>"#
                )
            };
            let mut di = String::new();
            for id in ["Nested", "InnerStart", "InnerTask", "InnerEnd", "Timeout"] {
                di += &shape(id);
            }
            for id in ["InnerFlow", "InnerFlow2", "TimeoutFlow"] {
                di += &edge(id);
            }
            original = original.replace("</bpmndi:BPMNPlane>", &(di + "</bpmndi:BPMNPlane>"));
            let output = reflow(&original).unwrap();
            assert_eq!(
                original.split("<bpmndi:BPMNDiagram").next(),
                output.split("<bpmndi:BPMNDiagram").next()
            );
            assert_eq!(output, reflow(&output).unwrap());
            if expanded {
                let (x, y, w, h) = super::super::bounds(&output, "Obstacle").unwrap();
                let (cx, cy, cw, ch) = super::super::bounds(&output, "InnerTask").unwrap();
                assert!(cx >= x && cy >= y && cx + cw <= x + w && cy + ch <= y + h);
            }
            let (x, y, w, h) = super::super::bounds(&output, "Obstacle").unwrap();
            let (bx, by, bw, bh) = super::super::bounds(&output, "Timeout").unwrap();
            assert!(bx + bw > x && bx < x + w && by + bh > y && by < y + h);
        }
    }
    fn assert_reflow_preserves_and_routes(original: &str) -> String {
        let output = reflow(original).unwrap();
        assert_eq!(
            original.split("<bpmndi:BPMNDiagram").next(),
            output.split("<bpmndi:BPMNDiagram").next()
        );
        assert_eq!(output, reflow(&output).unwrap());
        let list = tags(&output).unwrap();
        for edge in list.iter().filter(|t| t.name.ends_with("BPMNEdge")) {
            let points: Vec<_> = list
                .iter()
                .filter(|t| {
                    t.start > edge.start && t.end < edge.end && t.name.ends_with("waypoint")
                })
                .map(|t| Point {
                    x: number(t, "x").unwrap(),
                    y: number(t, "y").unwrap(),
                })
                .collect();
            assert!(points.len() >= 2);
            assert!(points.windows(2).any(|p| p[0] != p[1]));
            for pair in points.windows(2) {
                assert!(pair[0].x == pair[1].x || pair[0].y == pair[1].y);
            }
        }
        output
    }

    #[test]
    fn reflow_supports_lanes_nested_lanes_and_feedback() {
        for nested in [false, true] {
            let mut original = reflow_fixture();
            let lane_a = r#"<bpmn:lane id="LaneA" name="Intake"><bpmn:flowNodeRef>Start</bpmn:flowNodeRef><bpmn:flowNodeRef>Gate</bpmn:flowNodeRef></bpmn:lane>"#;
            let lanes = format!(
                r#"<bpmn:laneSet id="Lanes">{lane_a}<bpmn:lane id="LaneB" name="Fulfillment"><bpmn:flowNodeRef>Obstacle</bpmn:flowNodeRef><bpmn:flowNodeRef>End</bpmn:flowNodeRef></bpmn:lane></bpmn:laneSet>"#
            );
            let lanes = if nested {
                format!(
                    r#"<bpmn:laneSet id="OuterLanes"><bpmn:lane id="ParentLane" name="Operations">{}</bpmn:lane></bpmn:laneSet>"#,
                    lanes.replace("laneSet", "childLaneSet")
                )
            } else {
                lanes
            };
            original = original.replace(
                "<bpmn:process id=\"Process\">",
                &("<bpmn:process id=\"Process\">".to_string() + &lanes),
            );
            let mut di = String::new();
            for id in if nested {
                vec!["LaneA", "LaneB", "ParentLane"]
            } else {
                vec!["LaneA", "LaneB"]
            } {
                di += &format!(
                    r#"<bpmndi:BPMNShape id="Shape_{id}" bpmnElement="{id}" isHorizontal="false"><dc:Bounds x="40" y="40" width="900" height="400"/></bpmndi:BPMNShape>"#
                );
            }
            original = original.replace("</bpmndi:BPMNPlane>", &(di + "</bpmndi:BPMNPlane>"));
            // The return flow crosses lane boundaries.
            original = original.replace("</bpmn:process>", r#"<bpmn:sequenceFlow id="Return" sourceRef="Obstacle" targetRef="Gate"/></bpmn:process>"#)
                .replace("</bpmndi:BPMNPlane>", r#"<bpmndi:BPMNEdge id="Edge_Return" bpmnElement="Return"><di:waypoint x="300" y="100"/><di:waypoint x="500" y="100"/></bpmndi:BPMNEdge></bpmndi:BPMNPlane>"#)
                .replace("sourceRef=\"Gate\" targetRef=\"End\"", "sourceRef=\"Gate\" targetRef=\"Obstacle\"");
            let output = assert_reflow_preserves_and_routes(&original);
            for (lane, members) in [
                ("LaneA", vec!["Start", "Gate"]),
                ("LaneB", vec!["Obstacle", "End"]),
            ] {
                let (x, y, w, h) = super::super::bounds(&output, lane).unwrap();
                for member in members {
                    let (mx, my, mw, mh) = super::super::bounds(&output, member).unwrap();
                    assert!(
                        mx >= x && my >= y && mx + mw <= x + w && my + mh <= y + h,
                        "{member} outside {lane}"
                    );
                }
                let list = tags(&output).unwrap();
                let shape = list
                    .iter()
                    .find(|t| {
                        t.name.ends_with("BPMNShape") && attribute(t, "bpmnElement") == Some(lane)
                    })
                    .unwrap();
                assert_eq!(attribute(shape, "isHorizontal"), Some("true"));
            }
        }
    }

    #[test]
    fn reflow_supports_activity_self_loops() {
        let original = fixture().replace("</bpmn:process>", r#"<bpmn:sequenceFlow id="Retry" sourceRef="Obstacle" targetRef="Obstacle"/></bpmn:process>"#)
            .replace("</bpmndi:BPMNPlane>", r#"<bpmndi:BPMNEdge id="Edge_Retry" bpmnElement="Retry"><di:waypoint x="300" y="100"/><di:waypoint x="300" y="200"/></bpmndi:BPMNEdge></bpmndi:BPMNPlane>"#);
        assert_reflow_preserves_and_routes(&original);
    }

    #[test]
    fn collaboration_layout_preserves_every_pool_and_message_flow() {
        let original = collaboration_fixture();
        let output = reflow(&original).unwrap();
        assert_eq!(
            original.split("<bpmndi:BPMNDiagram").next(),
            output.split("<bpmndi:BPMNDiagram").next()
        );
        let list = tags(&output).unwrap();
        let pools: Vec<_> = ["Pool", "PoolB", "EmptyPool", "ExternalPool"]
            .iter()
            .map(|id| {
                let (x, y, w, h) = super::super::bounds(&output, id).unwrap();
                Rect { x, y, w, h }
            })
            .collect();
        for (i, pool) in pools.iter().enumerate() {
            for other in pools.iter().skip(i + 1) {
                assert!(!pool.overlaps(*other));
            }
        }
        for (node, pool) in [
            ("Start", 0),
            ("Gate", 0),
            ("Obstacle", 0),
            ("End", 0),
            ("BStart", 1),
            ("Receive", 1),
            ("BEnd", 1),
        ] {
            let (x, y, w, h) = super::super::bounds(&output, node).unwrap();
            let p = pools[pool];
            assert!(x >= p.x && y >= p.y && x + w <= p.x + p.w && y + h <= p.y + p.h);
            let kind = find(&list, node).unwrap().name.clone();
            if kind.ends_with("Event") {
                assert_eq!((w, h), (36., 36.));
            } else if kind.ends_with("Gateway") {
                assert_eq!((w, h), (50., 50.));
            } else {
                assert_eq!((w, h), (100., 80.));
            }
        }
        for (id, source_pool, target_pool) in [
            ("Request", 0, 1),
            ("Response", 1, 0),
            ("ExternalRequest", 3, 0),
        ] {
            let edge = list
                .iter()
                .find(|t| t.name.ends_with("BPMNEdge") && attribute(t, "bpmnElement") == Some(id))
                .unwrap();
            let points: Vec<_> = list
                .iter()
                .filter(|t| {
                    t.start > edge.start && t.end < edge.end && t.name.ends_with("waypoint")
                })
                .map(|t| Point {
                    x: number(t, "x").unwrap(),
                    y: number(t, "y").unwrap(),
                })
                .collect();
            assert!(points.len() >= 2);
            for pair in points.windows(2) {
                assert!(pair[0].x == pair[1].x || pair[0].y == pair[1].y);
                for (i, pool) in pools.iter().enumerate() {
                    if i != source_pool && i != target_pool {
                        assert!(!pool.blocks(pair[0], pair[1]));
                    }
                }
            }
        }
        assert_eq!(output, reflow(&output).unwrap());
        let invalid = original.replace(
            "sourceRef=\"Obstacle\" targetRef=\"Receive\"",
            "sourceRef=\"Obstacle\" targetRef=\"End\"",
        );
        assert!(
            reflow(&invalid).is_err(),
            "message flows inside a pool must fail before saving"
        );
    }
    #[test]
    fn reflow_is_left_to_right_semantic_preserving_and_repeatable() {
        let original = reflow_fixture();
        let output = reflow(&original).unwrap();
        assert_eq!(
            original.split("<bpmndi:BPMNDiagram").next(),
            output.split("<bpmndi:BPMNDiagram").next()
        );
        let list = tags(&output).unwrap();
        for flow in list.iter().filter(|t| t.name.ends_with("sequenceFlow")) {
            let s = super::super::bounds(&output, attribute(flow, "sourceRef").unwrap()).unwrap();
            let t = super::super::bounds(&output, attribute(flow, "targetRef").unwrap()).unwrap();
            assert!(
                s.0 + s.2 < t.0,
                "all forward connections must progress left to right"
            );
        }
        assert_eq!(output, reflow(&output).unwrap());
        let cyclic = original.replace(
            "sourceRef=\"Gate\" targetRef=\"End\"",
            "sourceRef=\"Gate\" targetRef=\"Start\"",
        );
        let output = reflow(&cyclic).unwrap();
        assert_eq!(output, reflow(&output).unwrap());
    }
    #[test]
    fn reflow_preserves_attached_error_events_and_rejection_paths() {
        let original = boundary_fixture();
        let output = reflow(&original).unwrap();
        assert_eq!(
            original.split("<bpmndi:BPMNDiagram").next(),
            output.split("<bpmndi:BPMNDiagram").next()
        );
        let original_tags = tags(&original).unwrap();
        let output_tags = tags(&output).unwrap();
        for tag in original_tags
            .iter()
            .filter(|tag| tag.name.ends_with("BPMNShape") || tag.name.ends_with("BPMNEdge"))
        {
            let result = find(&output_tags, tag.id.as_deref().unwrap()).unwrap();
            assert_eq!(
                attribute(tag, "bpmnElement"),
                attribute(result, "bpmnElement")
            );
        }
        for index in 1..=5 {
            let host = format!("Host{index}");
            let event = format!("Error{index}");
            let (hx, hy, hw, hh) = super::super::bounds(&output, &host).unwrap();
            let (x, y, w, h) = super::super::bounds(&output, &event).unwrap();
            assert_eq!((w, h), (36., 36.));
            let (cx, cy) = (x + w / 2., y + h / 2.);
            let on_horizontal_border = (hx..=hx + hw).contains(&cx) && (cy == hy || cy == hy + hh);
            let on_vertical_border = (hy..=hy + hh).contains(&cy) && (cx == hx || cx == hx + hw);
            assert!(
                on_horizontal_border || on_vertical_border,
                "{event} must dock to {host}"
            );

            let edge = find(&output_tags, &format!("Edge_Failure{index}")).unwrap();
            let points: Vec<_> = output_tags
                .iter()
                .filter(|tag| {
                    edge.open_end <= tag.start
                        && tag.end <= edge.close_start
                        && tag.name.ends_with("waypoint")
                })
                .map(|tag| (number(tag, "x").unwrap(), number(tag, "y").unwrap()))
                .collect();
            let (start_x, start_y) = points[0];
            assert!(points.len() >= 2 && points[0] != *points.last().unwrap());
            assert!((x..=x + w).contains(&start_x) && (y..=y + h).contains(&start_y));
        }
        assert_eq!(output, reflow(&output).unwrap());
    }

    #[test]
    fn reflow_rejects_invalid_boundary_attachments_and_supports_feedback_paths() {
        let original = boundary_fixture();
        let invalid = original.replace("attachedToRef=\"Host1\"", "attachedToRef=\"Missing\"");
        assert!(
            reflow(&invalid)
                .unwrap_err()
                .to_string()
                .contains("missing activity")
        );
        let invalid = original.replace("attachedToRef=\"Host1\"", "attachedToRef=\"Start\"");
        assert!(
            reflow(&invalid)
                .unwrap_err()
                .to_string()
                .contains("attach to an activity")
        );
        let cross_process = original.replace(
            "<bpmndi:BPMNDiagram",
            r#"<bpmn:process id="OtherProcess"><bpmn:task id="ForeignHost"/></bpmn:process><bpmndi:BPMNDiagram"#,
        ).replace("attachedToRef=\"Host1\"", "attachedToRef=\"ForeignHost\"");
        assert!(
            reflow(&cross_process)
                .unwrap_err()
                .to_string()
                .contains("same process")
        );
        let cyclic = original.replace(
            "sourceRef=\"Error3\" targetRef=\"Reject\"",
            "sourceRef=\"Error3\" targetRef=\"Host2\"",
        );
        let output = reflow(&cyclic).unwrap();
        assert_eq!(
            cyclic.split("<bpmndi:BPMNDiagram").next(),
            output.split("<bpmndi:BPMNDiagram").next()
        );
        assert_eq!(output, reflow(&output).unwrap());
    }

    fn boundary_fixture() -> String {
        let base = reflow_fixture();
        let mut process = String::from(
            r#"<bpmn:startEvent id="Start"/><bpmn:endEvent id="End"/><bpmn:endEvent id="Reject" name="Rejected"/>"#,
        );
        let mut shapes = vec!["Start".to_string(), "End".into(), "Reject".into()];
        let mut flows = Vec::new();
        let mut previous = "Start".to_string();
        for index in 1..=5 {
            let host = format!("Host{index}");
            let event = format!("Error{index}");
            process += &format!(
                r#"<bpmn:task id="{host}" name="Step {index}" ssw:implementationStatus="closed"/><bpmn:boundaryEvent id="{event}" name="Step {index} failed" attachedToRef="{host}" cancelActivity="true"><bpmn:errorEventDefinition id="Definition{index}" errorRef="ErrorCode"/></bpmn:boundaryEvent>"#
            );
            flows.push((format!("Forward{index}"), previous, host.clone()));
            flows.push((format!("Failure{index}"), event.clone(), "Reject".into()));
            previous = host.clone();
            shapes.extend([host, event]);
        }
        flows.push(("Success".into(), previous, "End".into()));
        for (id, source, target) in &flows {
            process += &format!(
                r#"<bpmn:sequenceFlow id="{id}" sourceRef="{source}" targetRef="{target}"/>"#
            );
        }
        let mut diagram = String::new();
        shapes.push("Pool".into());
        for id in shapes {
            diagram += &format!(
                r#"<bpmndi:BPMNShape id="Shape_{id}" bpmnElement="{id}"><dc:Bounds x="0" y="0" width="100" height="80"/></bpmndi:BPMNShape>"#
            );
        }
        for (id, _, _) in flows {
            diagram += &format!(
                r#"<bpmndi:BPMNEdge id="Edge_{id}" bpmnElement="{id}"><di:waypoint x="0" y="0"/><di:waypoint x="100" y="0"/></bpmndi:BPMNEdge>"#
            );
        }
        let (definitions, _) = base.split_once("<bpmn:process").unwrap();
        format!(
            r#"{definitions}<bpmn:error id="ErrorCode" errorCode="REJECTED"/><bpmn:process id="Process">{process}</bpmn:process><bpmndi:BPMNDiagram id="Diagram"><bpmndi:BPMNPlane id="Plane" bpmnElement="Collaboration">{diagram}</bpmndi:BPMNPlane></bpmndi:BPMNDiagram></bpmn:definitions>"#
        )
    }

    #[test]
    fn automatic_routes_avoid_shapes_and_dock_on_cardinal_extrema() {
        let a = Rect {
            x: 0.,
            y: 0.,
            w: 36.,
            h: 36.,
        };
        let b = Rect {
            x: 300.,
            y: 0.,
            w: 50.,
            h: 50.,
        };
        let block = Rect {
            x: 100.,
            y: -20.,
            w: 100.,
            h: 90.,
        };
        let p = route(a, b, &[a, b, block], &[]).unwrap();
        assert!(a.ports().contains(&p[0]));
        assert!(b.ports().contains(p.last().unwrap()));
        for s in p.windows(2) {
            assert!(s[0].x == s[1].x || s[0].y == s[1].y);
            assert!(!block.blocks(s[0], s[1]));
        }
        assert_eq!(p, route(a, b, &[a, b, block], &[]).unwrap());
    }
    #[test]
    fn automatic_labels_avoid_routes_created_after_their_own_edge() {
        let path = vec![Point { x: 0., y: 0. }, Point { x: 300., y: 0. }];
        let later = vec![Point { x: 150., y: -80. }, Point { x: 150., y: 80. }];
        let routes = vec![path.clone(), later];
        let r = place_edge_label(label_rect("Continue", path[0]), &path, &[], &routes).unwrap();
        for p in &routes {
            for segment in p.windows(2) {
                assert!(!r.blocks(segment[0], segment[1]));
            }
        }
    }
    #[test]
    fn reset_preserves_semantics_and_centers_and_is_idempotent() {
        let original = fixture();
        let output = reset(&original).unwrap();
        assert_eq!(
            original.split("<bpmndi:BPMNDiagram").next(),
            output.split("<bpmndi:BPMNDiagram").next()
        );
        for (id, size) in [("Start", 36.), ("Gate", 50.), ("End", 36.)] {
            let (x, y, w, h) = super::super::bounds(&output, id).unwrap();
            let (ox, oy, ow, oh) = super::super::bounds(&original, id).unwrap();
            assert_eq!((w, h), (size, size));
            assert_eq!((x + w / 2., y + h / 2.), (ox + ow / 2., oy + oh / 2.));
        }
        assert_eq!(
            super::super::bounds(&output, "Obstacle").unwrap(),
            super::super::bounds(&original, "Obstacle").unwrap()
        );
        assert_eq!(output, reset(&output).unwrap());
        let invalid = original.replace("width=\"100\"", "width=\"-1\"");
        assert!(reset(&invalid).is_err());
    }
    #[test]
    fn loops_are_routed_outside_the_shape() {
        let r = Rect {
            x: 0.,
            y: 0.,
            w: 50.,
            h: 50.,
        };
        // Self loops need distinct start and end ports (not a zero-length path).
        assert!(route(r, r, &[r], &[]).is_err());
    }
}

#[cfg(test)]
pub(super) fn fixture() -> String {
    let mut xml=r#"<bpmn:definitions xmlns:bpmn="http://www.omg.org/spec/BPMN/20100524/MODEL" xmlns:bpmndi="http://www.omg.org/spec/BPMN/20100524/DI" xmlns:dc="http://www.omg.org/spec/DD/20100524/DC" xmlns:di="http://www.omg.org/spec/DD/20100524/DI" xmlns:ssw="https://software-schematic.dev/schema/bpmn" id="Defs" ssw:processName="shop.Order" ssw:lifecycleVersion="live-1"><bpmn:process id="Process"><bpmn:startEvent id="Start" name="Begin" ssw:implementationStatus="closed"/><bpmn:exclusiveGateway id="Gate" name="Decision" ssw:implementationStatus="closed"/><bpmn:task id="Obstacle" name="Activity" ssw:implementationStatus="closed"/><bpmn:endEvent id="End" name="Done" ssw:implementationStatus="closed"/><bpmn:sequenceFlow id="Flow" sourceRef="Start" targetRef="Gate" name="Continue"><bpmn:conditionExpression>condition &amp; preserved</bpmn:conditionExpression></bpmn:sequenceFlow><bpmn:sequenceFlow id="Flow2" sourceRef="Gate" targetRef="End"/></bpmn:process><bpmndi:BPMNDiagram id="Diagram"><bpmndi:BPMNPlane id="Plane" bpmnElement="Process">"#.to_string();
    for (id, x, y, w, h) in [
        ("Start", 0., 100., 100., 80.),
        ("Gate", 500., 100., 100., 80.),
        ("Obstacle", 250., 60., 100., 80.),
        ("End", 750., 100., 100., 80.),
    ] {
        xml += &format!(
            "<bpmndi:BPMNShape id=\"Shape_{id}\" bpmnElement=\"{id}\"><dc:Bounds x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"{h}\"/></bpmndi:BPMNShape>"
        );
    }
    for id in ["Flow", "Flow2"] {
        xml += &format!(
            "<bpmndi:BPMNEdge id=\"Edge_{id}\" bpmnElement=\"{id}\"><di:waypoint x=\"100\" y=\"140\"/><di:waypoint x=\"500\" y=\"140\"/></bpmndi:BPMNEdge>"
        );
    }
    xml + "</bpmndi:BPMNPlane></bpmndi:BPMNDiagram></bpmn:definitions>"
}

#[cfg(test)]
pub(super) fn reflow_fixture() -> String {
    fixture().replace("<bpmn:process id=\"Process\">", "<bpmn:collaboration id=\"Collaboration\"><bpmn:participant id=\"Pool\" processRef=\"Process\" name=\"System\"/></bpmn:collaboration><bpmn:process id=\"Process\">")
        .replace("<bpmndi:BPMNPlane id=\"Plane\" bpmnElement=\"Process\">", "<bpmndi:BPMNPlane id=\"Plane\" bpmnElement=\"Collaboration\"><bpmndi:BPMNShape id=\"PoolShape\" bpmnElement=\"Pool\"><dc:Bounds x=\"40\" y=\"40\" width=\"900\" height=\"400\"/></bpmndi:BPMNShape>")
}

#[cfg(test)]
pub(super) fn collaboration_fixture() -> String {
    let mut xml=reflow_fixture().replace("</bpmn:collaboration>",r#"<bpmn:participant id="PoolB" name="Responder" processRef="ProcessB"/><bpmn:participant id="EmptyPool" name="Empty service" processRef="EmptyProcess"/><bpmn:participant id="ExternalPool" name="External black box"/><bpmn:messageFlow id="Request" name="Request" sourceRef="Obstacle" targetRef="Receive"/><bpmn:messageFlow id="Response" name="Response" sourceRef="Receive" targetRef="Obstacle"/><bpmn:messageFlow id="ExternalRequest" name="External request" sourceRef="ExternalPool" targetRef="Obstacle"/></bpmn:collaboration>"#);
    xml=xml.replace("<bpmndi:BPMNDiagram",r#"<bpmn:process id="ProcessB"><bpmn:startEvent id="BStart" name="Request arrives" ssw:implementationStatus="closed"/><bpmn:receiveTask id="Receive" name="Handle request" ssw:implementationStatus="open"/><bpmn:endEvent id="BEnd" name="Response sent" ssw:implementationStatus="closed"/><bpmn:sequenceFlow id="BFlow" sourceRef="BStart" targetRef="Receive"/><bpmn:sequenceFlow id="BFlow2" sourceRef="Receive" targetRef="BEnd"/></bpmn:process><bpmn:process id="EmptyProcess"/><bpmndi:BPMNDiagram"#);
    let mut di = String::new();
    for id in [
        "PoolB",
        "EmptyPool",
        "ExternalPool",
        "BStart",
        "Receive",
        "BEnd",
    ] {
        di += &format!(
            "<bpmndi:BPMNShape id=\"Shape_{id}\" bpmnElement=\"{id}\"><dc:Bounds x=\"0\" y=\"0\" width=\"100\" height=\"80\"/></bpmndi:BPMNShape>"
        );
    }
    for id in ["BFlow", "BFlow2", "Request", "Response", "ExternalRequest"] {
        di += &format!(
            "<bpmndi:BPMNEdge id=\"Edge_{id}\" bpmnElement=\"{id}\"><di:waypoint x=\"0\" y=\"0\"/><di:waypoint x=\"100\" y=\"0\"/></bpmndi:BPMNEdge>"
        );
    }
    xml.replace("</bpmndi:BPMNPlane>", &(di + "</bpmndi:BPMNPlane>"))
}
