use crate::config::Config;
use std::{
    collections::VecDeque,
    f32::consts::{PI, TAU},
    ops::{Add, Mul, Sub},
};
pub const REST: f32 = -2.024_582;
pub const MAX_SPARKS: usize = 32;
pub const MAX_NODES: usize = 128;
#[derive(Default, Copy, Clone, Debug, PartialEq)]
pub struct Point(pub f32, pub f32);
impl Add for Point {
    type Output = Self;
    fn add(self, b: Self) -> Self {
        Self(self.0 + b.0, self.1 + b.1)
    }
}
impl Sub for Point {
    type Output = Self;
    fn sub(self, b: Self) -> Self {
        Self(self.0 - b.0, self.1 - b.1)
    }
}
impl Mul<f32> for Point {
    type Output = Self;
    fn mul(self, t: f32) -> Self {
        Self(self.0 * t, self.1 * t)
    }
}
impl Point {
    fn len(self) -> f32 {
        self.0.hypot(self.1)
    }
    fn mix(self, b: Self, t: f32) -> Self {
        self + (b - self) * t
    }
    fn dot(self, b: Self) -> f32 {
        self.0 * b.0 + self.1 * b.1
    }
    fn normal(self) -> Self {
        Self(-self.1, self.0)
    }
}
#[derive(Default, Copy, Clone, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Shape {
    #[default]
    Arrow,
    Hand,
    IBeam,
    ResizeH,
    ResizeV,
    ResizeNwse,
    ResizeNesw,
    Cross,
    MoveAll,
    AppStarting,
    Wait,
    Grab,
    Grabbing,
}
impl Shape {
    fn animated(self) -> bool {
        matches!(self, Self::Wait | Self::AppStarting)
    }
}
#[derive(Clone, Copy, Default)]
pub struct Node {
    pub p: Point,
    pub radius: f32,
    pub alpha: f32,
}
#[derive(Default)]
pub struct Frame {
    pub head: Point,
    pub dpi: f32,
    pub time: f32,
    pub fluid_time: f32,
    pub random_trail_color: [f32; 3],
    pub morph: f32,
    pub angle: f32,
    pub speed: f32,
    pub slash: f32,
    pub scale: f32,
    pub pulse: f32,
    pub click: Point,
    pub from: Shape,
    pub shape: Shape,
    pub blend: f32,
    pub spin: f32,
    pub opacity: f32,
    pub trail: Vec<Node>,
    pub sparks: Vec<(Node, Point)>,
    pub bounds: Bounds,
    pub trail_bounds: Bounds,
    pub corners: [Point; 4],
    pub idle: bool,
}
#[derive(Clone, Copy)]
pub struct Bounds(pub f32, pub f32, pub f32, pub f32);
impl Default for Bounds {
    fn default() -> Self {
        Self(1e9, 1e9, -1e9, -1e9)
    }
}
impl Bounds {
    fn include(&mut self, Point(x, y): Point, r: f32) {
        self.0 = self.0.min(x - r);
        self.1 = self.1.min(y - r);
        self.2 = self.2.max(x + r);
        self.3 = self.3.max(y + r);
    }
    fn area(self) -> f32 {
        (self.2 - self.0) * (self.3 - self.1)
    }
    pub fn corners(self) -> [Point; 4] {
        [
            Point(self.0, self.1),
            Point(self.2, self.1),
            Point(self.0, self.3),
            Point(self.2, self.3),
        ]
    }
}
impl Frame {
    fn measure(&mut self, c: &Config, shake: f32) {
        let pad = (c.cursor.size * 1.75 * shake.max(1.0) + c.trail.width + 20.0) * self.dpi;
        let ring = (c.cursor.size * 1.55 + 12.0) * self.dpi;
        // Cover the fluid halo, its antialiasing fringe, and the ripple's radius growth.
        let glow = (16.0 * self.dpi).max(2.60 * c.radius(self.dpi) + self.dpi);
        self.bounds.include(self.head, pad);
        for n in &self.trail {
            self.trail_bounds.include(n.p, n.radius + glow);
            self.bounds.include(n.p, n.radius + glow);
        }
        if self.pulse > 0.0 {
            self.bounds.include(self.click, ring);
        }
        self.corners = self.bounds.corners();
        // Use a tighter, oriented quad on long diagonal strokes.
        if self.trail.len() >= 3 {
            let axis = self.head - self.trail.last().unwrap().p;
            if axis.len() > 24.0 * self.dpi {
                let u = axis * (1.0 / axis.len());
                let v = u.normal();
                let mut b = Bounds::default();
                let mut project = |p: Point, r| b.include(Point(p.dot(u), p.dot(v)), r);
                project(self.head, pad);
                for n in &self.trail {
                    project(n.p, n.radius + glow);
                }
                if self.pulse > 0.0 {
                    project(self.click, ring);
                }
                if b.area() < self.bounds.area() * 0.92 {
                    self.corners = b.corners().map(|Point(x, y)| u * x + v * y);
                }
            }
        }
        for (n, d) in &self.sparks {
            self.bounds.include(n.p, d.len() + 4.0 * n.radius + 2.0);
        }
    }
}
pub fn smooth(a: f32, b: f32, x: f32) -> f32 {
    if b <= a {
        return (x >= b) as u8 as f32;
    }
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
fn wrap(x: f32) -> f32 {
    (x + PI).rem_euclid(TAU) - PI
}
fn follow(x: &mut f32, target: f32, dt: f32, tau: f32) {
    *x += (target - *x) * (1.0 - (-dt / tau).exp());
}
fn random_color(seed: &mut u64) -> [f32; 3] {
    *seed = (*seed * 48_271) % 2_147_483_647;
    let hue = *seed as f32 / 2_147_483_647.0 * 6.0;
    let chroma = 0.95 * 0.82;
    let x = chroma * (1.0 - (hue.rem_euclid(2.0) - 1.0).abs());
    let m = 0.95 - chroma;
    let rgb = match hue as u32 {
        0 => [chroma, x, 0.0],
        1 => [x, chroma, 0.0],
        2 => [0.0, chroma, x],
        3 => [0.0, x, chroma],
        4 => [x, 0.0, chroma],
        _ => [chroma, 0.0, x],
    };
    rgb.map(|channel| channel + m)
}
// Centripetal Catmull-Rom with extrapolated endpoints.
fn spline([a, b, c, d]: [Point; 4], u: f32) -> Point {
    let span = |p: Point| p.len().sqrt().max(0.05);
    let t1 = span(b - a);
    let t2 = t1 + span(c - b);
    let t3 = t2 + span(d - c);
    let t = t1 + (t2 - t1) * u;
    let mix = |a: Point, b, lo, hi| a.mix(b, (t - lo) / (hi - lo));
    let mid = mix(b, c, t1, t2);
    mix(
        mix(mix(a, b, 0.0, t1), mid, 0.0, t2),
        mix(mid, mix(c, d, t2, t3), t1, t3),
        t1,
        t2,
    )
}
fn shutter(c: &Config) -> (f32, f32) {
    let m = (c.trail.duration_ms / 175.0).clamp(0.35, 3.5);
    (m, (0.048 * m).clamp(0.024, 0.16))
}
#[derive(Default)]
struct Shake {
    runs: [f32; 2],
    events: VecDeque<(f64, f32)>,
    until: f64,
    scale: f32,
}
impl Shake {
    fn update(&mut self, now: f64, dt: f32, d: Point) {
        let mut added = false;
        for (run, x) in self.runs.iter_mut().zip([d.0, d.1]) {
            if x.abs() < 1.0 {
                continue;
            }
            if x * *run < 0.0 {
                if run.abs() >= 18.0 {
                    self.events.push_back((now, run.abs()));
                    added = true;
                }
                *run = 0.0;
            }
            *run += x;
        }
        self.events.retain(|(t, _)| now - t <= 0.55);
        if added && self.events.len() >= 4 && self.events.iter().map(|e| e.1).sum::<f32>() >= 300.0
        {
            self.until = now + 0.9;
        }
        if now < self.until {
            follow(&mut self.scale, 2.45, dt, 0.065)
        } else {
            follow(&mut self.scale, 1.0, dt, 0.135);
            if (self.scale - 1.0).abs() < 0.004 {
                self.scale = 1.0;
            }
        }
    }
}
struct Spark {
    node: Node,
    tangent: Point,
    velocity: Point,
    birth: f64,
    life: f32,
}
#[derive(Default)]
pub struct Motion {
    head: Point,
    last: Point,
    path: VecDeque<(Point, f64)>,
    samples: VecDeque<(Point, f64)>,
    step_time: f64,
    moved: f64,
    activity: f64,
    speed: f32,
    displacement: f32,
    angle: f32,
    morph: f32,
    visibility: f32,
    fluid_time: f32,
    random_trail_color: [f32; 3],
    from: Shape,
    shape: Shape,
    blend: f32,
    fade: f32,
    down: bool,
    click: Point,
    clicked: f64,
    scale: f32,
    velocity: f32,
    shake: Shake,
    sparks: Vec<Spark>,
    seed: u64,
    carry: f32,
    next: f32,
}
impl Motion {
    pub fn new(p: Point, t: f64, shape: Shape) -> Self {
        let mut seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(1, |d| d.as_nanos() as u64)
            ^ (std::process::id() as u64).rotate_left(19)
            ^ (&p as *const Point as usize as u64);
        seed = (seed % 2_147_483_647).max(1);
        let random_trail_color = random_color(&mut seed);
        Self {
            head: p,
            last: p,
            path: VecDeque::from([(p, t)]),
            samples: VecDeque::from([(p, t)]),
            step_time: t,
            moved: t - 1.0,
            activity: t,
            angle: REST,
            from: shape,
            shape,
            blend: 1.0,
            fade: 1.0,
            clicked: t - 10.0,
            scale: 1.0,
            shake: Shake {
                scale: 1.0,
                ..Default::default()
            },
            seed,
            random_trail_color,
            next: 1.0,
            ..Default::default()
        }
    }
    pub fn sample(&mut self, p: Point, t: f64) {
        if (p - self.head).len() <= 0.5 {
            return;
        }
        self.head = p;
        self.moved = t;
        self.activity = t;
        self.samples.push_back((p, t));
        if self.path.back().is_some_and(|q| (p - q.0).len() < 1.6) {
            self.path.pop_back();
        }
        self.path.push_back((p, t));
        if self.samples.len() > 128 {
            self.samples.pop_front();
        }
        if self.path.len() > 260 {
            self.path.pop_front();
        }
    }
    pub fn button(&mut self, down: bool, p: Point, t: f64) {
        self.down = down;
        self.activity = t;
        if down {
            self.clicked = t;
            self.click = p;
        }
    }
    fn trail(&self, now: f64, c: &Config, f: &mut Frame, limit: f32) {
        if self.visibility <= 0.004 {
            return;
        }
        let duration = if c.motion.physics_motion_blur {
            (shutter(c).1 as f64 * 1.65).max(0.065)
        } else {
            c.trail.duration_ms as f64 * 0.001
        };
        let mut pts = vec![(self.head, 1.0)];
        let mut length = 0.0;
        for &(p, t) in self.path.iter().rev() {
            let age = now - t;
            if age > duration {
                continue;
            }
            let d = (p - pts.last().unwrap().0).len();
            if d * d < 1.25 * f.dpi * f.dpi {
                continue;
            }
            length += d;
            pts.push((p, (1.0 - (age / duration) as f32).clamp(0.0, 1.0)));
        }
        if c.motion.physics_motion_blur && pts.len() < 2 {
            length = (self.head - self.last).len();
            pts.push((self.last, 0.0));
        }
        if pts.len() < 2 || length < 0.01 * f.dpi {
            return;
        }
        let mut dense = Vec::with_capacity(512);
        dense.push((self.head, 1.0, 0.0));
        let mut distance = 0.0;
        for i in 0..pts.len() - 1 {
            let (a, u) = pts[i];
            let (b, v) = pts[i + 1];
            let prev = if i == 0 { a * 2.0 - b } else { pts[i - 1].0 };
            let next = pts.get(i + 2).map_or(b * 2.0 - a, |p| p.0);
            let count = ((b - a).len() / (3.8 * f.dpi)).ceil().clamp(1.0, 16.0) as usize;
            for j in 1..=count {
                let t = j as f32 / count as f32;
                let p = spline([prev, a, b, next], t);
                distance += (p - dense.last().unwrap().0).len();
                dense.push((p, u + (v - u) * t, distance));
            }
        }
        // A closed shutter has zero length. Treating zero as "unlimited"
        // brings the entire retained path back for a frame at a hard stop.
        if c.motion.physics_motion_blur {
            distance = distance.min(limit);
        }
        // A short stroke should flow into the dot before its samples expire.
        // Scale the transition to the actual footprint, including wide trails.
        let radius = c.radius(f.dpi);
        let footprint = radius.max(0.26 * c.cursor.size * f.scale * f.dpi);
        let age = ((now - self.moved) / duration) as f32;
        let emergence = smooth(0.0, 2.0 * footprint, distance) * (1.0 - smooth(0.1, 1.0, age));
        if emergence * self.visibility <= 0.004 {
            return;
        }
        let budget = (c.trail.max_nodes as usize).clamp(12, MAX_NODES);
        let spacing = (324.0 / budget as f32).clamp(3.2, 9.0);
        let count = (((distance / (spacing * f.dpi)).ceil() as usize) + 2).clamp(6, budget);
        let mut i = 0;
        for k in 0..count {
            let frac = k as f32 / (count - 1) as f32;
            let target = frac * distance;
            while i + 2 < dense.len() && dense[i + 1].2 < target {
                i += 1;
            }
            let (a, u, start) = dense[i];
            let (b, v, end) = dense[i + 1];
            let t = if end - start > 0.0001 {
                (target - start) / (end - start)
            } else {
                0.0
            };
            let mut weight = 1.0 - frac;
            if !c.motion.physics_motion_blur {
                weight = weight.min(u + (v - u) * t).max(0.0);
            }
            f.trail.push(Node {
                p: a.mix(b, t),
                radius: radius * weight.powf(1.18) * emergence.sqrt(),
                alpha: self.visibility * weight.powf(1.22) * emergence,
            });
        }
    }
    fn particles(&mut self, now: f64, dt: f32, c: &Config, f: &mut Frame) {
        if !c.effects.spark_particles {
            self.sparks.clear();
            self.carry = 0.0;
            self.next = 1.0;
            return;
        }
        self.sparks.retain(|s| now - s.birth < s.life as f64);
        let dist = (self.head - self.last).len();
        let heat = smooth(
            c.motion.morph_full_speed,
            c.motion.morph_full_speed * 1.9,
            self.speed,
        );
        let drag = 14.0;
        if heat > 0.0 && dist > 0.5 && f.trail.len() >= 2 {
            let mut rand = || {
                // Match MSVC's 24-bit generate_canonical with minstd_rand.
                // The incomplete final bucket must be rejected before scaling.
                const LEVELS: u64 = 1 << 24;
                const BUCKET: u64 = 2_147_483_646 / LEVELS;
                loop {
                    self.seed = self.seed * 48_271 % 2_147_483_647;
                    let value = (self.seed - 1) / BUCKET;
                    if value < LEVELS {
                        break value as f32 / LEVELS as f32;
                    }
                }
            };
            let band = (c.trail.width * 1.05).clamp(4.5, 14.0) * f.dpi;
            let duration = if c.motion.physics_motion_blur {
                shutter(c).1
            } else {
                c.trail.duration_ms * 0.001
            };
            let budget = heat * 208.0 * dt;
            self.carry += budget;
            while self.carry >= self.next {
                self.carry -= self.next;
                self.next = 0.36 + 1.28 * rand();
                if self.sparks.len() >= MAX_SPARKS {
                    continue;
                }
                let lag = (self.carry / budget).clamp(0.0, 1.0);
                let mut remaining = dist * lag;
                let mut p = self.head;
                let mut u = (p - self.last) * (1.0 / dist);
                for pair in f.trail.windows(2) {
                    let d = pair[0].p - pair[1].p;
                    let len = d.len();
                    if len < 0.001 {
                        continue;
                    }
                    u = d * (1.0 / len);
                    p = pair[0].p - u * remaining.min(len);
                    remaining -= len;
                    if remaining <= 0.0 {
                        break;
                    }
                }
                let lane = band * (0.28 + 0.72 * rand()) * if rand() < 0.5 { -1.0 } else { 1.0 };
                let velocity =
                    u * (-(28.0 + 52.0 * rand()) * f.dpi) + u.normal() * (lane * 0.78 * drag);
                let tangent = u * (-(0.95 + 1.9 * rand()) * f.dpi);
                let life = (duration * (0.58 + 0.37 * rand())).min(0.2);
                let node = Node {
                    p: p + u.normal() * (lane * 0.22),
                    radius: (0.76 + 0.64 * rand()) * f.dpi,
                    alpha: (0.72 + 0.28 * rand()) * heat.sqrt(),
                };
                self.sparks.push(Spark {
                    node,
                    velocity,
                    tangent,
                    life,
                    birth: now - (dt * lag) as f64,
                });
            }
        } else {
            self.carry = 0.0;
        }
        for s in &self.sparks {
            let age = (now - s.birth) as f32;
            let damp = (-drag * age).exp();
            let decay = smooth(0.0, s.life, age);
            let fade = (1.0 - decay) * (1.0 + 0.5 * decay);
            let mut n = s.node;
            n.p = n.p + s.velocity * ((1.0 - damp) / drag);
            n.radius *= 0.5 + 0.5 * fade;
            n.alpha *= fade;
            f.sparks.push((n, s.tangent * (0.44 + 0.56 * damp)));
        }
    }
    fn velocity(&mut self, now: f64, dt: f32, dpi: f32, c: &Config) {
        while self.samples.len() > 2 && now - self.samples[0].1 > 0.036 {
            self.samples.pop_front();
        }
        while self.path.len() > 2
            && now - self.path[0].1 > c.trail.duration_ms as f64 * 0.001 + 0.06
        {
            self.path.pop_front();
        }
        let length = self
            .samples
            .iter()
            .zip(self.samples.iter().skip(1))
            .map(|(a, b)| (a.0 - b.0).len())
            .sum::<f32>();
        let span = (now - self.samples[0].1).clamp(0.016, 0.036) as f32;
        let speed =
            length / dpi / span * (-((now - self.moved - 0.012).max(0.0) as f32) / 0.018).exp();
        let tau = if speed > self.speed { 0.018 } else { 0.044 };
        follow(&mut self.speed, speed, dt, tau);
        if self.speed < 1.0 {
            self.speed = 0.0;
        }
        // Filtered speed outlives the last displacement. Keep the direction
        // and ripple phase fixed as the dot retracts along the last stroke.
        let delta = self.head - self.last;
        if delta.len() > 0.0 {
            let span = self.head - self.samples[0].0;
            let dir = if span.len() > 4.0 * dpi { span } else { delta };
            let desired = dir.1.atan2(dir.0);
            // The resting dot is round, so it can take the first heading directly.
            let turn = if self.morph < 0.01 {
                1.0
            } else {
                1.0 - (-dt / 0.019).exp()
            };
            self.angle = wrap(self.angle + wrap(desired - self.angle) * turn);
            self.fluid_time = (self.fluid_time
                + dt * smooth(0.0, c.motion.morph_start_speed.max(1.0), self.speed))
            .rem_euclid(10000.0);
        }
    }
    fn deform(&mut self, dt: f32, c: &Config, delta: f32, dpi: f32) -> f32 {
        let tau = if delta > self.displacement {
            0.012
        } else {
            0.032
        };
        follow(&mut self.displacement, delta, dt, tau);
        if self.displacement < 0.25 {
            self.displacement = 0.0;
        }
        let mut limit = 0.0;
        let mut target = if c.motion.physics_motion_blur {
            let (mult, exposure) = shutter(c);
            limit = (self.speed * exposure).max(delta.max(self.displacement) * 2.6 * mult) * dpi;
            let start = (c.motion.morph_start_speed * 0.72).max(80.0);
            let start = if self.morph > 0.025 {
                (start * 0.65).max(60.0)
            } else {
                start
            };
            smooth(
                start,
                (c.motion.morph_full_speed * 0.85).max(start + 320.0),
                self.speed,
            )
        } else {
            let start = if self.morph > 0.025 {
                (c.motion.morph_start_speed * 0.65).max(60.0)
            } else {
                c.motion.morph_start_speed
            };
            smooth(start, c.motion.morph_full_speed, self.speed)
        };
        target *= 1.0 - smooth(1.05, 1.55, self.shake.scale);
        let prev = self.morph;
        if prev <= 0.01 && target > 0.01 {
            self.random_trail_color = random_color(&mut self.seed);
        }
        let mut tau = if target > prev {
            c.motion.morph_in_ms
        } else {
            c.motion.morph_out_ms
        } * 0.001;
        if c.motion.physics_motion_blur {
            tau = tau.min(if target > prev { 0.022 } else { 0.055 });
        }
        follow(&mut self.morph, target, dt, tau.max(0.005));
        if (self.morph - target).abs() < 0.0015 && (target == 0.0 || target == 1.0) {
            self.morph = target;
        }
        let m = self.morph;
        let trail = if c.motion.physics_motion_blur {
            smooth(0.01, 0.32, m)
        } else {
            smooth(0.015, 0.38, m)
        };
        let tau = if trail > self.visibility {
            (c.motion.morph_in_ms * 0.001).clamp(0.03, 0.18)
        } else {
            (c.motion.morph_out_ms * 0.001).clamp(0.03, 0.18)
        };
        follow(&mut self.visibility, trail, dt, tau.max(0.008));
        if self.visibility < 0.003 && trail == 0.0 {
            self.visibility = 0.0;
            self.path.drain(..self.path.len().saturating_sub(1));
        }
        limit
    }
    pub fn step(&mut self, now: f64, dpi: f32, c: &Config, show: bool, shape: Shape) -> Frame {
        let starting = self.morph == 0.0 && self.moved > self.step_time;
        let dt =
            (now - self.step_time).clamp(0.0005, if starting { 1.0 / 60.0 } else { 0.05 }) as f32;
        self.step_time = now;
        let delta = (self.head - self.last) * (1.0 / dpi.max(0.5));
        if c.behavior.shake_to_locate {
            self.shake.update(now, dt, delta);
        } else if self.shake.scale != 1.0 || !self.shake.events.is_empty() {
            self.shake = Shake {
                scale: 1.0,
                ..Default::default()
            };
        }
        self.velocity(now, dt, dpi.max(0.5), c);
        let limit = self.deform(dt, c, delta.len(), dpi);
        if shape != self.shape {
            self.blend = if shape == self.from && self.blend < 1.0 {
                1.0 - self.blend
            } else {
                0.0
            };
            self.from = self.shape;
            self.shape = shape;
        }
        self.blend += dt.min(1.0 / 30.0) / 0.145;
        if self.blend >= 0.999 {
            self.blend = 1.0;
            self.from = shape;
        }
        let blend = smooth(0.0, 1.0, self.blend);
        let mut settled = true;
        if c.behavior.auto_hide_delay_sec >= 0.5 && show && !shape.animated() {
            let hide = now - self.activity >= c.behavior.auto_hide_delay_sec as f64 && !self.down;
            self.fade += if hide { -dt / 0.35 } else { dt / 0.10 };
            if hide && self.fade <= 0.001 {
                self.fade = 0.0;
            } else if !hide && self.fade >= 0.999 {
                self.fade = 1.0;
            } else {
                settled = false;
            }
        } else {
            self.fade = 1.0;
        }
        let target = if c.effects.click_pulse && self.down {
            0.87
        } else {
            1.0
        };
        self.velocity += ((target - self.scale) * 420.0 - self.velocity * 32.0) * dt;
        self.scale += self.velocity * dt;
        if (self.scale - 1.0).abs() < 0.001 && self.velocity.abs() < 0.005 && !self.down {
            self.scale = 1.0;
            self.velocity = 0.0;
        }
        let age = now - self.clicked;
        let pulse = if c.effects.click_pulse && (0.0..0.24).contains(&age) {
            (age / 0.24) as f32
        } else {
            0.0
        };
        let scale = |s| {
            if matches!(s, Shape::Grab | Shape::Grabbing) {
                1.0
            } else {
                self.scale * (1.0 + 0.055 * (blend * PI).sin() * (1.0 - self.morph))
            }
        };
        let mut f = Frame {
            head: self.head,
            dpi,
            time: (now % 10000.0) as f32,
            fluid_time: self.fluid_time,
            random_trail_color: self.random_trail_color,
            morph: self.morph,
            angle: self.angle,
            speed: self.speed,
            scale: (scale(self.from) + (scale(shape) - scale(self.from)) * blend)
                * self.shake.scale,
            pulse,
            click: self.click,
            from: self.from,
            shape,
            blend,
            spin: 0.0,
            opacity: smooth(0.0, 1.0, self.fade),
            ..Frame::default()
        };
        self.trail(now, c, &mut f, limit);
        self.particles(now, dt, c, &mut f);
        self.last = self.head;
        if c.effects.slash_effect && f.trail.len() >= 2 {
            f.slash = smooth(
                c.motion.morph_full_speed * 0.75,
                c.motion.morph_full_speed * 2.75,
                self.speed,
            ) * smooth(0.12, 0.70, self.morph)
                * smooth(0.0, 0.35, f.trail[0].alpha);
        }
        f.measure(c, self.shake.scale);
        f.idle = (!show || (!shape.animated() && !self.from.animated()))
            && now - self.moved > 0.08
            && self.morph == 0.0
            && self.visibility == 0.0
            && f.trail.is_empty()
            && f.sparks.is_empty()
            && self.blend == 1.0
            && settled
            && self.shake.scale == 1.0
            && now >= self.shake.until
            && pulse == 0.0
            && self.scale == 1.0
            && !self.down;
        f
    }
}
#[cfg(test)]
#[path = "motion_tests.rs"]
mod tests;
