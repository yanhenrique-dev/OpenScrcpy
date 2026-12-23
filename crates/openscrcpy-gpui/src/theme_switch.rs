// From Uiverse.io by mamyapro123 - https://uiverse.io/mamyapro123/cuddly-warthog-66
// MIT License, Copyright (c) mamyapro123 (Hari Bro)
// Full license text: THIRD_PARTY_NOTICES.md

//! Native GPUI port of the Uiverse theme switch.
//!
//! The original is pure HTML/CSS (SVG filters, conic gradients, keyframe
//! animations). GPUI has no CSS filters or DOM, so this module reproduces the
//! same geometry, palette, easing curves and timeline with custom path
//! painting, a deterministic turbulence approximation for the sketchy outline
//! and a small state machine for the transitions and hover effects.

use std::cell::Cell;
use std::f32::consts::{FRAC_1_SQRT_2, FRAC_PI_2, PI, TAU};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui_kit::base::Switch as BaseSwitch;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

/// The switch is drawn in the original 32px-em coordinate space and scaled
/// down so its 80px-tall container matches the 24px compact buttons next to it.
const SWITCH_SCALE: f32 = 0.3;
const CONTAINER_W: f32 = 180.0;
const CONTAINER_H: f32 = 80.0;
const CONTAINER_RADIUS: f32 = 12.16;
const WRAPPER_PAD: f32 = 8.0 * SWITCH_SCALE;
const WRAPPER_W: f32 = (CONTAINER_W + 16.0) * SWITCH_SCALE;
const WRAPPER_H: f32 = (CONTAINER_H + 16.0) * SWITCH_SCALE;
const CONTAINER_CENTER: V = V::new(90.0, 40.0);
const CONTAINER_TILT_DEG: f32 = -0.7;

const CIRCLE_DIAMETER: f32 = 108.0;
const CIRCLE_OFFSET: f32 = -14.0;
const HOVER_NUDGE: f32 = 5.984;
const RAYS_RADIUS: f32 = 78.0;

const KNOB_DIAMETER: f32 = 68.0;
const KNOB_RADIUS: f32 = 12.16;
const KNOB_TOP: f32 = 6.0;
const KNOB_LOCAL_CENTER: V = V::new(34.0, 34.0);

const CLOUD_SIZE: f32 = 40.0;
const CLOUD_LEFT: f32 = 9.984;
const CLOUD_TOP: f32 = 60.0;
const CLOUD_CHECKED_SHIFT: f32 = 110.0;

const STARS_SCALE: f32 = 88.0 / 144.0;
const STARS_HEIGHT: f32 = 55.0 * STARS_SCALE;
const STARS_LEFT: f32 = 9.984;

const EASE_CURVE: Curve = Curve::new(0.25, 0.1, 0.25, 1.0);
const THEME_CURVE: Curve = Curve::new(0.0, -0.02, 0.4, 1.25);
const CIRCLE_CURVE: Curve = Curve::new(0.0, -0.02, 0.35, 1.17);
const THEME_DURATION: Duration = Duration::from_millis(500);
const EASE_DURATION: Duration = Duration::from_millis(300);
const CIRCLE_DURATION: Duration = Duration::from_millis(300);

#[derive(Clone, Copy, Debug, PartialEq)]
struct V {
    x: f32,
    y: f32,
}

impl V {
    const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    fn add(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y)
    }

    fn sub(self, other: Self) -> Self {
        Self::new(self.x - other.x, self.y - other.y)
    }

    fn mul(self, factor: f32) -> Self {
        Self::new(self.x * factor, self.y * factor)
    }

    fn length(self) -> f32 {
        (self.x * self.x + self.y * self.y).sqrt()
    }

    fn rotate(self, radians: f32) -> Self {
        let (sin, cos) = radians.sin_cos();
        Self::new(self.x * cos - self.y * sin, self.x * sin + self.y * cos)
    }

    fn lerp(self, other: Self, t: f32) -> Self {
        Self::new(
            self.x + (other.x - self.x) * t,
            self.y + (other.y - self.y) * t,
        )
    }
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// CSS `cubic-bezier(x1, y1, x2, y2)` evaluator.
#[derive(Clone, Copy, Debug)]
struct Curve {
    x1: f32,
    y1: f32,
    x2: f32,
    y2: f32,
}

impl Curve {
    const fn new(x1: f32, y1: f32, x2: f32, y2: f32) -> Self {
        Self { x1, y1, x2, y2 }
    }

    fn sample(self, x: f32) -> f32 {
        let x = x.clamp(0.0, 1.0);
        let cx = 3.0 * self.x1;
        let bx = 3.0 * (self.x2 - self.x1) - cx;
        let ax = 1.0 - cx - bx;
        let cy = 3.0 * self.y1;
        let by = 3.0 * (self.y2 - self.y1) - cy;
        let ay = 1.0 - cy - by;
        let bezier = |t: f32, a: f32, b: f32, c: f32| ((a * t + b) * t + c) * t;

        // `x1`/`x2` are in [0, 1], so x(t) is monotone and bisection is safe.
        let mut lo = 0.0_f32;
        let mut hi = 1.0_f32;
        for _ in 0..28 {
            let mid = (lo + hi) * 0.5;
            if bezier(mid, ax, bx, cx) < x {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        bezier((lo + hi) * 0.5, ay, by, cy)
    }
}

/// A CSS-style transition with interruption support: retargeting starts a new
/// transition from the current interpolated value.
#[derive(Clone, Copy, Debug)]
struct Tween {
    from: f32,
    target: f32,
    start: Instant,
    duration: Duration,
    curve: Curve,
    active: bool,
}

impl Tween {
    fn settled(value: f32, duration: Duration, curve: Curve, now: Instant) -> Self {
        Self {
            from: value,
            target: value,
            start: now,
            duration,
            curve,
            active: false,
        }
    }

    fn retarget(&mut self, target: f32, now: Instant, reduce_motion: bool) {
        if self.target == target {
            return;
        }
        if reduce_motion {
            self.from = target;
            self.target = target;
            self.active = false;
            self.start = now;
            return;
        }
        let current = self.value_at(now);
        self.from = current;
        self.target = target;
        self.start = now;
        self.active = true;
    }

    fn value_at(&self, now: Instant) -> f32 {
        if !self.active {
            return self.target;
        }
        let duration = self.duration.as_secs_f32();
        if duration <= 0.0 {
            return self.target;
        }
        let elapsed = now.saturating_duration_since(self.start).as_secs_f32();
        if elapsed >= duration {
            return self.target;
        }
        let eased = self.curve.sample(elapsed / duration);
        self.from + (self.target - self.from) * eased
    }

    fn sample(&mut self, now: Instant) -> f32 {
        if self.active {
            let elapsed = now.saturating_duration_since(self.start);
            if elapsed >= self.duration {
                self.active = false;
                return self.target;
            }
        }
        self.value_at(now)
    }
}

#[derive(Clone, Copy, Debug)]
struct Snapshot {
    toggle: f32,
    dark_ease: f32,
    circle_left: f32,
    container_hover: f32,
    knob_hover: f32,
    knob_hover_ease: f32,
    moon_hover_ease: f32,
    motion_time: f32,
    reduce_motion: bool,
    animating: bool,
}

struct ThemeSwitchState {
    created_at: Instant,
    container_hover: bool,
    knob_hover: bool,
    toggle: Tween,
    dark_ease: Tween,
    circle_left: Tween,
    hover_container: Tween,
    hover_knob: Tween,
    hover_knob_ease: Tween,
    moon_hover_ease: Tween,
}

impl ThemeSwitchState {
    fn new(now: Instant, dark: bool) -> Self {
        let value = if dark { 1.0 } else { 0.0 };
        Self {
            created_at: now,
            container_hover: false,
            knob_hover: false,
            toggle: Tween::settled(value, THEME_DURATION, THEME_CURVE, now),
            dark_ease: Tween::settled(value, EASE_DURATION, EASE_CURVE, now),
            circle_left: Tween::settled(
                if dark { 86.0 } else { CIRCLE_OFFSET },
                CIRCLE_DURATION,
                CIRCLE_CURVE,
                now,
            ),
            hover_container: Tween::settled(0.0, THEME_DURATION, THEME_CURVE, now),
            hover_knob: Tween::settled(0.0, THEME_DURATION, THEME_CURVE, now),
            hover_knob_ease: Tween::settled(0.0, EASE_DURATION, EASE_CURVE, now),
            moon_hover_ease: Tween::settled(0.0, EASE_DURATION, EASE_CURVE, now),
        }
    }

    fn sample(&mut self, dark: bool, now: Instant, reduce_motion: bool) -> Snapshot {
        let toggle_target = if dark { 1.0 } else { 0.0 };
        self.toggle.retarget(toggle_target, now, reduce_motion);
        self.dark_ease.retarget(toggle_target, now, reduce_motion);

        let circle_target = if dark {
            86.0 - if self.knob_hover { HOVER_NUDGE } else { 0.0 }
        } else {
            CIRCLE_OFFSET + if self.knob_hover { HOVER_NUDGE } else { 0.0 }
        };
        self.circle_left.retarget(circle_target, now, reduce_motion);

        self.hover_container.retarget(
            if self.container_hover { 1.0 } else { 0.0 },
            now,
            reduce_motion,
        );
        self.hover_knob
            .retarget(if self.knob_hover { 1.0 } else { 0.0 }, now, reduce_motion);
        self.hover_knob_ease
            .retarget(if self.knob_hover { 1.0 } else { 0.0 }, now, reduce_motion);
        self.moon_hover_ease.retarget(
            if self.knob_hover && dark { 1.0 } else { 0.0 },
            now,
            reduce_motion,
        );

        let toggle = self.toggle.sample(now);
        let dark_ease = self.dark_ease.sample(now);
        let circle_left = self.circle_left.sample(now);
        let container_hover = self.hover_container.sample(now);
        let knob_hover = self.hover_knob.sample(now);
        let knob_hover_ease = self.hover_knob_ease.sample(now);
        let moon_hover_ease = self.moon_hover_ease.sample(now);
        let transitions_running = self.toggle.active
            || self.dark_ease.active
            || self.circle_left.active
            || self.hover_container.active
            || self.hover_knob.active
            || self.hover_knob_ease.active
            || self.moon_hover_ease.active;

        Snapshot {
            toggle,
            dark_ease,
            circle_left,
            container_hover,
            knob_hover,
            knob_hover_ease,
            moon_hover_ease,
            motion_time: if reduce_motion {
                0.0
            } else {
                now.saturating_duration_since(self.created_at).as_secs_f32()
            },
            reduce_motion,
            animating: transitions_running || !reduce_motion,
        }
    }
}

#[derive(Clone, Copy, Default)]
struct HitInfo {
    container: [f32; 4],
    knob: [f32; 4],
}

impl HitInfo {
    fn contains(rect: [f32; 4], x: f32, y: f32) -> bool {
        x >= rect[0] && x <= rect[2] && y >= rect[1] && y <= rect[3]
    }
}

type ToggleHandler = Rc<dyn Fn(bool, &mut Window, &mut App)>;

/// GPUI port of the Uiverse theme switch. The checked state represents dark
/// mode; toggling calls the `on_toggle` handler with the next dark state.
#[derive(IntoElement)]
pub struct ThemeSwitch {
    id: ElementId,
    dark: bool,
    label: SharedString,
    on_toggle: Option<ToggleHandler>,
}

impl ThemeSwitch {
    pub fn new(id: impl Into<ElementId>, dark: bool, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            dark,
            label: label.into(),
            on_toggle: None,
        }
    }

    pub fn on_toggle(mut self, handler: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for ThemeSwitch {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let now = Instant::now();
        let reduce_motion = cx.reduce_motion();
        let dark = self.dark;
        let state = window.use_keyed_state((self.id.clone(), "motion"), cx, |_, _| {
            ThemeSwitchState::new(now, dark)
        });
        let focus_handle = window
            .use_keyed_state((self.id.clone(), "focus"), cx, |_, cx| cx.focus_handle())
            .read(cx)
            .clone();
        let is_focused = focus_handle.is_focused(window);
        let snapshot = state.update(cx, |state, _| state.sample(dark, now, reduce_motion));

        if snapshot.animating {
            window.request_animation_frame();
        }

        let hit = Rc::new(Cell::new(HitInfo::default()));
        let knob_hit_x = WRAPPER_PAD + (snapshot.circle_left + 20.0) * SWITCH_SCALE;
        let knob_hit_y = WRAPPER_PAD + KNOB_TOP * SWITCH_SCALE;
        let prepaint_hit = hit.clone();
        let ring_color = cx.theme().colors.ring;

        let canvas = canvas(
            move |bounds, _, _| {
                let ox = bounds.origin.x.as_f32();
                let oy = bounds.origin.y.as_f32();
                let container_w = CONTAINER_W * SWITCH_SCALE;
                let container_h = CONTAINER_H * SWITCH_SCALE;
                let knob_size = KNOB_DIAMETER * SWITCH_SCALE;
                prepaint_hit.set(HitInfo {
                    container: [
                        ox + WRAPPER_PAD,
                        oy + WRAPPER_PAD,
                        ox + WRAPPER_PAD + container_w,
                        oy + WRAPPER_PAD + container_h,
                    ],
                    knob: [
                        ox + knob_hit_x,
                        oy + knob_hit_y,
                        ox + knob_hit_x + knob_size,
                        oy + knob_hit_y + knob_size,
                    ],
                });
            },
            move |bounds, _, window, _| {
                paint_switch(window, bounds, &snapshot, ring_color, is_focused);
            },
        )
        .size_full();

        let hover_state = state.clone();
        let move_state = state.clone();
        let move_hit = hit.clone();
        let exit_state = state.clone();

        let on_toggle = self.on_toggle;
        let mut switch = BaseSwitch::new(self.id)
            .checked(self.dark)
            .accessibility_label(self.label)
            .track_focus(&focus_handle)
            .w(px(WRAPPER_W))
            .h(px(WRAPPER_H))
            .flex_none()
            .cursor_pointer()
            .child(canvas)
            .on_hover(move |hovered, _, cx| {
                if !*hovered {
                    hover_state.update(cx, |state, cx| {
                        if state.container_hover || state.knob_hover {
                            state.container_hover = false;
                            state.knob_hover = false;
                            cx.notify();
                        }
                    });
                }
            })
            .on_mouse_move(move |event, _, cx| {
                let info = move_hit.get();
                let x = event.position.x.as_f32();
                let y = event.position.y.as_f32();
                let container_hovered = HitInfo::contains(info.container, x, y);
                let knob_hovered = HitInfo::contains(info.knob, x, y);
                move_state.update(cx, |state, cx| {
                    if state.container_hover != container_hovered
                        || state.knob_hover != knob_hovered
                    {
                        state.container_hover = container_hovered;
                        state.knob_hover = knob_hovered;
                        cx.notify();
                    }
                });
            })
            .when_some(on_toggle, |this, handler| {
                this.on_change(move |next, _, window, cx| handler(next, window, cx))
            });

        // Keep the mouse exit listener state alive for the lifetime of the element.
        switch = switch.on_mouse_exit(move |_, _, cx| {
            exit_state.update(cx, |state, cx| {
                if state.container_hover || state.knob_hover {
                    state.container_hover = false;
                    state.knob_hover = false;
                    cx.notify();
                }
            });
        });

        switch
    }
}

// ── Geometry helpers ────────────────────────────────────────────────────────

fn rounded_rect_points(x: f32, y: f32, w: f32, h: f32, radius: f32, step: f32) -> Vec<V> {
    let r = radius.max(0.0).min(w * 0.5).min(h * 0.5);
    let step = step.max(1.0);
    let mut points = Vec::new();
    if r <= 0.01 {
        add_edge(&mut points, V::new(x, y), V::new(x + w, y), step);
        add_edge(&mut points, V::new(x + w, y), V::new(x + w, y + h), step);
        add_edge(&mut points, V::new(x + w, y + h), V::new(x, y + h), step);
        add_edge(&mut points, V::new(x, y + h), V::new(x, y), step);
    } else {
        add_edge(&mut points, V::new(x + r, y), V::new(x + w - r, y), step);
        add_arc(
            &mut points,
            V::new(x + w - r, y + r),
            r,
            -FRAC_PI_2,
            0.0,
            step,
        );
        add_edge(
            &mut points,
            V::new(x + w, y + r),
            V::new(x + w, y + h - r),
            step,
        );
        add_arc(
            &mut points,
            V::new(x + w - r, y + h - r),
            r,
            0.0,
            FRAC_PI_2,
            step,
        );
        add_edge(
            &mut points,
            V::new(x + w - r, y + h),
            V::new(x + r, y + h),
            step,
        );
        add_arc(
            &mut points,
            V::new(x + r, y + h - r),
            r,
            FRAC_PI_2,
            PI,
            step,
        );
        add_edge(&mut points, V::new(x, y + h - r), V::new(x, y + r), step);
        add_arc(
            &mut points,
            V::new(x + r, y + r),
            r,
            PI,
            3.0 * FRAC_PI_2,
            step,
        );
    }
    clean_points(points)
}

fn add_edge(out: &mut Vec<V>, a: V, b: V, step: f32) {
    let length = b.sub(a).length();
    let segments = ((length / step).ceil() as usize).max(1);
    for i in 0..=segments {
        out.push(a.lerp(b, i as f32 / segments as f32));
    }
}

fn add_arc(out: &mut Vec<V>, center: V, radius: f32, start: f32, end: f32, step: f32) {
    let length = (end - start).abs() * radius;
    let segments = ((length / step).ceil() as usize).max(2);
    for i in 0..=segments {
        let angle = lerp(start, end, i as f32 / segments as f32);
        let (sin, cos) = angle.sin_cos();
        out.push(V::new(center.x + cos * radius, center.y + sin * radius));
    }
}

fn circle_points(center: V, radius: f32, step: f32) -> Vec<V> {
    let step = step.max(1.0);
    let segments = ((TAU * radius / step).ceil() as usize).max(12);
    let mut points = Vec::with_capacity(segments);
    for i in 0..segments {
        let angle = i as f32 / segments as f32 * TAU;
        let (sin, cos) = angle.sin_cos();
        points.push(V::new(center.x + cos * radius, center.y + sin * radius));
    }
    points
}

fn clean_points(points: Vec<V>) -> Vec<V> {
    let mut cleaned: Vec<V> = Vec::with_capacity(points.len());
    for point in points {
        if cleaned
            .last()
            .is_none_or(|last: &V| last.sub(point).length() > 0.02)
        {
            cleaned.push(point);
        }
    }
    if cleaned.len() > 1 {
        let first = cleaned[0];
        if cleaned
            .last()
            .is_some_and(|last| last.sub(first).length() <= 0.02)
        {
            cleaned.pop();
        }
    }
    cleaned
}

fn signed_area(points: &[V]) -> f32 {
    let mut sum = 0.0;
    for i in 0..points.len() {
        let a = points[i];
        let b = points[(i + 1) % points.len()];
        sum += a.x * b.y - b.x * a.y;
    }
    sum * 0.5
}

fn cross(a: V, b: V) -> f32 {
    a.x * b.y - a.y * b.x
}

fn clip_polygon(subject: &[V], clip: &[V]) -> Vec<V> {
    if subject.len() < 3 || clip.len() < 3 {
        return Vec::new();
    }
    let area = signed_area(clip);
    if area.abs() < 1e-6 {
        return Vec::new();
    }
    let orientation = if area > 0.0 { 1.0 } else { -1.0 };
    let mut output = subject.to_vec();
    for i in 0..clip.len() {
        if output.is_empty() {
            break;
        }
        let a = clip[i];
        let b = clip[(i + 1) % clip.len()];
        let edge = b.sub(a);
        let signed_distance = |p: V| cross(edge, p.sub(a)) * orientation;
        let input = std::mem::take(&mut output);
        let mut previous = *input.last().expect("non-empty polygon");
        let mut previous_inside = signed_distance(previous) >= -1e-4;
        for current in input {
            let current_inside = signed_distance(current) >= -1e-4;
            if current_inside != previous_inside {
                let d1 = signed_distance(previous);
                let d2 = signed_distance(current);
                let denominator = d1 - d2;
                let t = if denominator.abs() > 1e-6 {
                    (d1 / denominator).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                output.push(previous.lerp(current, t));
            }
            if current_inside {
                output.push(current);
            }
            previous = current;
            previous_inside = current_inside;
        }
    }
    clean_points(output)
}

// ── Deterministic "sketchy" turbulence approximation ───────────────────────

#[derive(Clone, Copy)]
struct WarpProfile {
    seed: u32,
    scale: f32,
    frequency: f32,
    octaves: u32,
}

const SKETCHY: WarpProfile = WarpProfile {
    seed: 42,
    scale: 4.5,
    frequency: 0.038,
    octaves: 4,
};

const SKETCHY_SM: WarpProfile = WarpProfile {
    seed: 7,
    scale: 2.5,
    frequency: 0.06,
    octaves: 3,
};

fn hash2(ix: i32, iy: i32, seed: u32) -> f32 {
    let mut h = (ix as u32).wrapping_mul(3_745_613_393)
        ^ (iy as u32).wrapping_mul(668_265_263)
        ^ seed.wrapping_mul(2_246_822_519);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    h ^= h >> 16;
    (h & 0xFFFF) as f32 / 32_767.5 - 1.0
}

fn value_noise(x: f32, y: f32, seed: u32) -> f32 {
    let x0 = x.floor();
    let y0 = y.floor();
    let tx = x - x0;
    let ty = y - y0;
    let sx = tx * tx * (3.0 - 2.0 * tx);
    let sy = ty * ty * (3.0 - 2.0 * ty);
    let ix = x0 as i32;
    let iy = y0 as i32;
    let v00 = hash2(ix, iy, seed);
    let v10 = hash2(ix + 1, iy, seed);
    let v01 = hash2(ix, iy + 1, seed);
    let v11 = hash2(ix + 1, iy + 1, seed);
    lerp(lerp(v00, v10, sx), lerp(v01, v11, sx), sy)
}

fn fbm(x: f32, y: f32, seed: u32, octaves: u32) -> f32 {
    let mut amplitude = 0.52;
    let mut frequency = 1.0;
    let mut sum = 0.0;
    let mut norm = 0.0;
    for octave in 0..octaves {
        sum += value_noise(
            x * frequency,
            y * frequency,
            seed.wrapping_add(octave.wrapping_mul(101)),
        ) * amplitude;
        norm += amplitude;
        amplitude *= 0.5;
        frequency *= 2.02;
    }
    sum / norm
}

fn sketch_offset(x: f32, y: f32, profile: WarpProfile) -> (f32, f32) {
    let fx = x * profile.frequency;
    let fy = y * profile.frequency;
    let nx = fbm(fx, fy, profile.seed, profile.octaves);
    let ny = fbm(fx + 31.7, fy - 17.3, profile.seed ^ 0x9E37, profile.octaves);
    (nx * profile.scale * 0.5, ny * profile.scale * 0.5)
}

fn warp_points(points: &mut [V], profile: WarpProfile) {
    for point in points {
        let (dx, dy) = sketch_offset(point.x, point.y, profile);
        point.x += dx;
        point.y += dy;
    }
}

// ── Colors and painting ─────────────────────────────────────────────────────

fn hx(hex: u32) -> Hsla {
    rgb(hex).into()
}

fn hxa(hex: u32, alpha: f32) -> Hsla {
    let mut color: Hsla = rgb(hex).into();
    color.a = alpha;
    color
}

fn rgba8(r: u8, g: u8, b: u8, a: f32) -> Hsla {
    Hsla::from(Rgba {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a,
    })
}

fn mix_color(a: Hsla, b: Hsla, t: f32) -> Hsla {
    let t = t.clamp(0.0, 1.0);
    let a: Rgba = a.into();
    let b: Rgba = b.into();
    Hsla::from(Rgba {
        r: lerp(a.r, b.r, t),
        g: lerp(a.g, b.g, t),
        b: lerp(a.b, b.b, t),
        a: lerp(a.a, b.a, t),
    })
}

fn transparent(color: Hsla) -> Hsla {
    Hsla { a: 0.0, ..color }
}

fn clamp01(value: f32) -> f32 {
    value.clamp(0.0, 1.0)
}

struct Painter {
    origin_x: f32,
    origin_y: f32,
}

impl Painter {
    fn new(bounds: Bounds<Pixels>) -> Self {
        Self {
            origin_x: bounds.origin.x.as_f32(),
            origin_y: bounds.origin.y.as_f32(),
        }
    }

    fn point(&self, local: V) -> Point<Pixels> {
        let (dx, dy) = sketch_offset(local.x, local.y, SKETCHY);
        let warped = V::new(local.x + dx, local.y + dy);
        let rotated = warped
            .sub(CONTAINER_CENTER)
            .rotate(CONTAINER_TILT_DEG.to_radians())
            .add(CONTAINER_CENTER);
        let scrolled = rotated.mul(SWITCH_SCALE);
        point(
            px(self.origin_x + WRAPPER_PAD + scrolled.x),
            px(self.origin_y + WRAPPER_PAD + scrolled.y),
        )
    }

    fn add_contour(&self, builder: &mut PathBuilder, polygon: &[V]) {
        if polygon.len() < 3 {
            return;
        }
        builder.move_to(self.point(polygon[0]));
        for vertex in &polygon[1..] {
            builder.line_to(self.point(*vertex));
        }
        builder.close();
    }

    fn paint_polys<'a>(
        &self,
        window: &mut Window,
        polygons: impl IntoIterator<Item = &'a [V]>,
        color: Hsla,
    ) {
        let mut builder = PathBuilder::fill();
        let mut any = false;
        for polygon in polygons {
            if polygon.len() >= 3 {
                self.add_contour(&mut builder, polygon);
                any = true;
            }
        }
        if !any {
            return;
        }
        if let Ok(path) = builder.build() {
            window.paint_path(path, color);
        }
    }

    fn paint_poly(&self, window: &mut Window, polygon: &[V], color: Hsla) {
        self.paint_polys(window, std::iter::once(polygon), color);
    }

    fn paint_gradient(
        &self,
        window: &mut Window,
        polygon: &[V],
        angle: f32,
        start: Hsla,
        end: Hsla,
    ) {
        if polygon.len() < 3 {
            return;
        }
        let mut builder = PathBuilder::fill();
        self.add_contour(&mut builder, polygon);
        if let Ok(path) = builder.build() {
            window.paint_path(
                path,
                linear_gradient(
                    angle,
                    linear_color_stop(start, 0.0),
                    linear_color_stop(end, 1.0),
                ),
            );
        }
    }

    fn paint_stroke(&self, window: &mut Window, polygon: &[V], width: f32, color: Hsla) {
        if polygon.len() < 3 {
            return;
        }
        let mut builder = PathBuilder::stroke(px(width));
        self.add_contour(&mut builder, polygon);
        if let Ok(path) = builder.build() {
            window.paint_path(path, color);
        }
    }
}

fn paint_switch(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    snapshot: &Snapshot,
    ring_color: Hsla,
    focused: bool,
) {
    let painter = Painter::new(bounds);
    let container = rounded_rect_points(0.0, 0.0, CONTAINER_W, CONTAINER_H, CONTAINER_RADIUS, 4.0);

    // Outer outline (2.5px spread) and offset drop shadow from the CSS
    // `box-shadow: 0 0 0 2.5px #1a1a1a, 3px 4px 0 2.5px rgba(26, 26, 26, 0.22)`.
    let outline = rounded_rect_points(
        -2.5,
        -2.5,
        CONTAINER_W + 5.0,
        CONTAINER_H + 5.0,
        CONTAINER_RADIUS + 2.5,
        4.0,
    );
    let drop_shadow = rounded_rect_points(
        0.5,
        1.5,
        CONTAINER_W + 5.0,
        CONTAINER_H + 5.0,
        CONTAINER_RADIUS + 2.5,
        4.0,
    );

    if focused {
        let ring = rounded_rect_points(
            -4.5,
            -4.5,
            CONTAINER_W + 9.0,
            CONTAINER_H + 9.0,
            CONTAINER_RADIUS + 4.5,
            4.0,
        );
        painter.paint_stroke(window, &ring, 2.0, ring_color);
    }

    painter.paint_poly(window, &drop_shadow, rgba8(26, 26, 26, 0.22));
    painter.paint_poly(window, &outline, hx(0x1a1a1a));

    // Container gradient (light: #5caad4 -> #4a92bd, night: #1b1e36 -> #252a4a).
    let color_progress = clamp01(snapshot.toggle);
    let top_color = mix_color(hx(0x5CAAD4), hx(0x1B1E36), color_progress);
    let bottom_color = mix_color(hx(0x4A92BD), hx(0x252A4A), color_progress);
    painter.paint_gradient(window, &container, 180.0, top_color, bottom_color);

    paint_clouds(&painter, window, &container, snapshot);
    paint_stars_svg(&painter, window, &container, snapshot);
    paint_circle(&painter, window, &container, snapshot);
    paint_sky(&painter, window, &container, snapshot);
    paint_hatch(&painter, window, &container);
    paint_knob(&painter, window, &container, snapshot);
}

struct CloudBlob {
    dx: f32,
    dy: f32,
    spread: f32,
    back: bool,
}

const CLOUD_BLOBS: [CloudBlob; 15] = [
    CloudBlob {
        dx: 29.984,
        dy: 9.984,
        spread: 0.0,
        back: false,
    },
    CloudBlob {
        dx: -9.984,
        dy: -9.984,
        spread: 0.0,
        back: true,
    },
    CloudBlob {
        dx: 45.984,
        dy: 12.0,
        spread: 0.0,
        back: false,
    },
    CloudBlob {
        dx: 16.0,
        dy: -4.0,
        spread: 0.0,
        back: true,
    },
    CloudBlob {
        dx: 69.984,
        dy: 0.0,
        spread: 0.0,
        back: false,
    },
    CloudBlob {
        dx: 40.0,
        dy: -1.984,
        spread: 0.0,
        back: true,
    },
    CloudBlob {
        dx: 93.984,
        dy: 9.984,
        spread: 0.0,
        back: false,
    },
    CloudBlob {
        dx: 64.0,
        dy: -9.984,
        spread: 0.0,
        back: true,
    },
    CloudBlob {
        dx: 116.0,
        dy: -1.984,
        spread: 0.0,
        back: false,
    },
    CloudBlob {
        dx: 84.0,
        dy: 0.0,
        spread: 0.0,
        back: true,
    },
    CloudBlob {
        dx: 144.0,
        dy: -9.984,
        spread: 0.0,
        back: false,
    },
    CloudBlob {
        dx: 108.0,
        dy: -13.984,
        spread: 0.0,
        back: true,
    },
    CloudBlob {
        dx: 148.0,
        dy: -56.0,
        spread: 13.984,
        back: false,
    },
    CloudBlob {
        dx: 128.0,
        dy: -20.0,
        spread: 0.0,
        back: true,
    },
    CloudBlob {
        dx: 132.0,
        dy: -68.0,
        spread: 13.984,
        back: true,
    },
];

fn paint_clouds(painter: &Painter, window: &mut Window, container: &[V], snapshot: &Snapshot) {
    let shift_y = CLOUD_CHECKED_SHIFT * snapshot.toggle;
    let hover = snapshot.container_hover;
    let scale = 1.0 + 0.02 * hover;
    let translate_x = 15.0 * hover;

    let cloud_polygon = |dx: f32, dy: f32, spread: f32| -> Vec<V> {
        let mut points = rounded_rect_points(
            dx - spread,
            dy - spread,
            CLOUD_SIZE + spread * 2.0,
            CLOUD_SIZE + spread * 2.0,
            CONTAINER_RADIUS + spread,
            8.0,
        );
        warp_points(&mut points, SKETCHY_SM);
        for point in &mut points {
            let x = (point.x - 20.0) * scale + 20.0 + translate_x + CLOUD_LEFT;
            let y = (point.y - 20.0) * scale + 20.0 + CLOUD_TOP + shift_y;
            *point = V::new(x, y);
        }
        clip_polygon(&points, container)
    };

    // CSS paints box shadows back to front, then the element background.
    for blob in CLOUD_BLOBS.iter().rev() {
        let polygon = cloud_polygon(blob.dx, blob.dy, blob.spread);
        let color = if blob.back {
            hx(0xBACFE0)
        } else {
            hx(0xF4F4F4)
        };
        painter.paint_poly(window, &polygon, color);
    }
    let base = cloud_polygon(0.0, 0.0, 0.0);
    painter.paint_poly(window, &base, hx(0xF4F4F4));
}

const STAR_SPARKLES: [(f32, f32, f32, f32); 7] = [
    (137.0, 4.354, 4.0, 4.36),
    (35.0, 23.354, 4.0, 4.36),
    (4.0, 36.354, 4.0, 4.36),
    (58.0, 25.354, 4.0, 4.36),
    (85.0, 25.354, 4.0, 4.36),
    (140.0, 36.354, 4.0, 4.36),
    (103.0, 50.354, 4.0, 4.36),
];

fn paint_stars_svg(painter: &Painter, window: &mut Window, container: &[V], snapshot: &Snapshot) {
    let progress = snapshot.toggle;
    let top = lerp(-CONTAINER_H, CONTAINER_H * 0.5, progress);
    let translate_y = lerp(0.0, -STARS_HEIGHT * 0.5, progress);
    let offset_y = top + translate_y;

    let mut polygons = Vec::with_capacity(STAR_SPARKLES.len());
    for &(cx, cy, rx, ry) in &STAR_SPARKLES {
        let mut points = Vec::with_capacity(32);
        for i in 0..32 {
            let angle = i as f32 / 32.0 * TAU;
            let (sin, cos) = angle.sin_cos();
            let x = cx + rx * cos.signum() * cos.abs().powf(3.2);
            let y = cy + ry * sin.signum() * sin.abs().powf(3.2);
            points.push(V::new(
                STARS_LEFT + x * STARS_SCALE,
                offset_y + y * STARS_SCALE,
            ));
        }
        let clipped = clip_polygon(&points, container);
        if !clipped.is_empty() {
            polygons.push(clipped);
        }
    }
    painter.paint_polys(window, polygons.iter().map(Vec::as_slice), hx(0xFFF8E1));
}

fn paint_circle(painter: &Painter, window: &mut Window, container: &[V], snapshot: &Snapshot) {
    let left = snapshot.circle_left;
    let top = CIRCLE_OFFSET;

    // Outer box-shadow rings (40px then 20px spread) and the base box plus
    // the two inset shadows that fill it with white at 10% each.
    let (spread, radius) = (40.0, CONTAINER_RADIUS + 40.0);
    let outer = rounded_rect_points(
        left - spread,
        top - spread,
        CIRCLE_DIAMETER + spread * 2.0,
        CIRCLE_DIAMETER + spread * 2.0,
        radius,
        8.0,
    );
    painter.paint_poly(window, &clip_polygon(&outer, container), hxa(0xFFFFFF, 0.1));

    let spread = 20.0;
    let radius = CONTAINER_RADIUS + spread;
    let outer = rounded_rect_points(
        left - spread,
        top - spread,
        CIRCLE_DIAMETER + spread * 2.0,
        CIRCLE_DIAMETER + spread * 2.0,
        radius,
        8.0,
    );
    painter.paint_poly(window, &clip_polygon(&outer, container), hxa(0xFFFFFF, 0.1));

    let base = rounded_rect_points(
        left,
        top,
        CIRCLE_DIAMETER,
        CIRCLE_DIAMETER,
        CONTAINER_RADIUS,
        8.0,
    );
    let base_clipped = clip_polygon(&base, container);
    for _ in 0..3 {
        painter.paint_poly(window, &base_clipped, hxa(0xFFFFFF, 0.1));
    }

    let ray_opacity = clamp01(1.0 - snapshot.toggle);
    if ray_opacity > 0.002 {
        let rotation = if snapshot.reduce_motion {
            0.0
        } else {
            (snapshot.motion_time / 14.0 * 360.0) % 360.0
        };
        let center = V::new(left + CIRCLE_DIAMETER * 0.5, top + CIRCLE_DIAMETER * 0.5);
        let mut wedges = Vec::with_capacity(8);
        for band in 0..8 {
            let start_css = 8.0 + 45.0 * band as f32 + rotation;
            let start = (start_css - 90.0).to_radians();
            let end = (start_css + 14.0 - 90.0).to_radians();
            let mut wedge = vec![center];
            let arc_length = 14_f32.to_radians() * RAYS_RADIUS;
            let segments = ((arc_length / 4.0).ceil() as usize).max(2);
            for i in 0..=segments {
                let angle = lerp(start, end, i as f32 / segments as f32);
                let (sin, cos) = angle.sin_cos();
                wedge.push(V::new(
                    center.x + cos * RAYS_RADIUS,
                    center.y + sin * RAYS_RADIUS,
                ));
            }
            // The conic gradient has its own sketchy-sm filter in the original.
            let mut incoming: Vec<V> = wedge;
            for point in &mut incoming {
                let (dx, dy) = sketch_offset(point.x, point.y, SKETCHY_SM);
                point.x += dx;
                point.y += dy;
            }
            let clipped = clip_polygon(&incoming, container);
            if !clipped.is_empty() {
                wedges.push(clipped);
            }
        }
        painter.paint_polys(
            window,
            wedges.iter().map(Vec::as_slice),
            hxa(0xF5C518, 0.52 * ray_opacity),
        );
    }
}

fn cycle(time: f32, duration: f32, delay: f32) -> f32 {
    if duration <= 0.0 {
        return 0.0;
    }
    ((time - delay) / duration).rem_euclid(1.0)
}

fn paint_sky(painter: &Painter, window: &mut Window, container: &[V], snapshot: &Snapshot) {
    let overlay = clamp01(snapshot.dark_ease);
    if overlay <= 0.002 {
        return;
    }
    let time = snapshot.motion_time;

    // Shooting stars (2s/3s linear infinite; second delayed by 1s).
    let shooting_star = |painter: &Painter,
                         window: &mut Window,
                         size: f32,
                         left: f32,
                         top: f32,
                         duration: f32,
                         delay: f32| {
        let progress = cycle(time, duration, delay);
        let alpha = overlay * (1.0 - progress);
        if alpha <= 0.002 {
            return;
        }
        let center = V::new(left + 150.0 * progress, top + 150.0 * progress);
        let dot = clip_polygon(&circle_points(center, size, 2.5), container);
        painter.paint_poly(window, &dot, hxa(0xFFFFFF, alpha));
    };
    shooting_star(painter, window, 1.15, -17.0, 17.0, 2.0, 0.0);
    shooting_star(painter, window, 0.65, -17.5, 28.5, 3.0, 1.0);

    // Meteor (4s linear infinite, 2s delay, golden 3px dot, blur(1px)).
    let progress = cycle(time, 4.0, 2.0);
    let scale = 1.0 - 0.7 * progress;
    let alpha = overlay * (1.0 - progress);
    if alpha > 0.002 {
        let center = V::new(91.5, -6.5 + 150.0 * progress);
        let halo = clip_polygon(&circle_points(center, 2.8 * scale, 2.5), container);
        painter.paint_poly(window, &halo, hxa(0xFFD700, 0.32 * alpha));
        let core = clip_polygon(&circle_points(center, 1.5 * scale, 2.0), container);
        painter.paint_poly(window, &core, hxa(0xFFD700, alpha));
    }

    // Star cluster (five 2px dots with 4px white glow, twinkling 1s).
    const STARS: [(f32, f32, f32); 5] = [
        (20.0, 20.0, 0.0),
        (30.0, 55.0, 0.3),
        (40.0, 80.0, 0.6),
        (60.0, 30.0, 0.9),
        (70.0, 65.0, 1.2),
    ];
    for &(left_pct, top_pct, delay) in &STARS {
        let center = V::new(
            CONTAINER_W * left_pct / 100.0,
            CONTAINER_H * top_pct / 100.0,
        );
        let local = time - delay;
        let (twinkle_opacity, twinkle_scale) = if local < 0.0 {
            (1.0, 1.0)
        } else {
            let p = (local % 1.0).rem_euclid(1.0);
            let wave = 0.5 - 0.5 * (TAU * p).cos();
            (0.3 + 0.7 * wave, 1.0 + 0.2 * wave)
        };
        let star_alpha = overlay * twinkle_opacity;
        let glow = clip_polygon(&circle_points(center, 4.0 * twinkle_scale, 3.0), container);
        painter.paint_poly(window, &glow, hxa(0xFFFFFF, 0.24 * star_alpha));
        let core = clip_polygon(&circle_points(center, 1.0 * twinkle_scale, 2.0), container);
        painter.paint_poly(window, &core, hxa(0xFFFFFF, star_alpha));
    }

    paint_aurora(painter, window, container, snapshot, time, overlay);
    paint_comets(painter, window, container, snapshot, time, overlay);
}

fn aurora_color(stops: &[(f32, Hsla)], position: f32) -> Hsla {
    if position <= stops[0].0 {
        return stops[0].1;
    }
    for pair in stops.windows(2) {
        let (p0, c0) = pair[0];
        let (p1, c1) = pair[1];
        if position <= p1 {
            let t = if (p1 - p0).abs() > 1e-6 {
                (position - p0) / (p1 - p0)
            } else {
                0.0
            };
            return mix_color(c0, c1, t);
        }
    }
    stops[stops.len() - 1].1
}

fn paint_aurora(
    painter: &Painter,
    window: &mut Window,
    container: &[V],
    snapshot: &Snapshot,
    time: f32,
    overlay: f32,
) {
    let progress = cycle(time, 8.0, 0.0);
    let translate_x = lerp(-CONTAINER_W * 0.5, CONTAINER_W * 0.5, progress);
    let stops = [
        (0.0, rgba8(0, 255, 255, 0.0)),
        (0.25, rgba8(0, 255, 255, 0.2)),
        (0.5, rgba8(128, 0, 255, 0.2)),
        (0.75, rgba8(0, 255, 255, 0.2)),
        (1.0, rgba8(0, 255, 255, 0.0)),
    ];
    // The source sits 100% above the container and only its blur bleeds in;
    // approximate the blur fade with soft horizontal bands at the top edge.
    let bands = [(0.0_f32, 4.0_f32, 0.34_f32), (4.0, 9.0, 0.10)];
    for (y0, y1, falloff) in bands {
        for segment in 0..4 {
            let s0 = segment as f32 / 4.0;
            let s1 = (segment + 1) as f32 / 4.0;
            let mut color0 = aurora_color(&stops, s0.clamp(0.0, 1.0));
            let mut color1 = aurora_color(&stops, s1.clamp(0.0, 1.0));
            color0.a *= overlay * falloff;
            color1.a *= overlay * falloff;
            let x0 = s0 * CONTAINER_W + translate_x;
            let x1 = s1 * CONTAINER_W + translate_x;
            let quad = vec![
                V::new(x0, y0),
                V::new(x1, y0),
                V::new(x1, y1),
                V::new(x0, y1),
            ];
            let clipped = clip_polygon(&quad, container);
            if clipped.len() >= 3 {
                painter.paint_gradient(window, &clipped, 90.0, color0, color1);
            }
        }
    }
    let _ = snapshot;
}

fn paint_comets(
    painter: &Painter,
    window: &mut Window,
    container: &[V],
    _snapshot: &Snapshot,
    time: f32,
    overlay: f32,
) {
    const COMETS: [(f32, f32, f32); 2] = [(24.0, 4.0, 0.0), (40.0, 6.0, 2.0)];
    for &(top, duration, delay) in &COMETS {
        let progress = cycle(time, duration, delay);
        let key_alpha = if progress < 0.1 {
            progress / 0.1
        } else if progress <= 0.9 {
            1.0
        } else {
            (1.0 - progress) / 0.1
        };
        let alpha = overlay * key_alpha;
        if alpha <= 0.002 {
            continue;
        }
        let scale = 1.0 - 0.8 * progress;
        let center = V::new(-17.0 + 200.0 * progress, top + 1.0 + 200.0 * progress);
        // A small soft comet speck with a faint trail along the rotated 2px
        // gradient bar (`rotate(-45deg)`), blurred like `filter: blur(1px)`.
        let direction = V::new(FRAC_1_SQRT_2, -FRAC_1_SQRT_2);
        let tail = V::new(-direction.y, direction.x);
        let half_length = 5.0 * scale;
        let half_width = 1.1 * scale;
        let streak = vec![
            center
                .add(direction.mul(-half_length))
                .add(tail.mul(half_width)),
            center
                .add(direction.mul(half_length))
                .add(tail.mul(half_width)),
            center
                .add(direction.mul(half_length))
                .sub(tail.mul(half_width)),
            center
                .add(direction.mul(-half_length))
                .sub(tail.mul(half_width)),
        ];
        let clipped = clip_polygon(&streak, container);
        painter.paint_poly(window, &clipped, hxa(0xFFFFFF, 0.28 * alpha));
        let halo = clip_polygon(&circle_points(center, 2.6 * scale, 2.5), container);
        painter.paint_poly(window, &halo, hxa(0xFFFFFF, 0.34 * alpha));
        let core = clip_polygon(&circle_points(center, 1.2 * scale, 2.0), container);
        painter.paint_poly(window, &core, hxa(0xFFFFFF, 0.9 * alpha));
    }
}

fn paint_hatch(painter: &Painter, window: &mut Window, container: &[V]) {
    // repeating-linear-gradient(-50deg, transparent 0 7px, rgba(255,255,255,.04) 7px 8px)
    let angle = (-50.0_f32).to_radians();
    let gradient = V::new(angle.sin(), -angle.cos());
    let along = V::new(-gradient.y, gradient.x);
    let origin = CONTAINER_CENTER;
    let mut min_d = f32::INFINITY;
    let mut max_d = f32::NEG_INFINITY;
    for corner in [
        V::new(0.0, 0.0),
        V::new(CONTAINER_W, 0.0),
        V::new(CONTAINER_W, CONTAINER_H),
        V::new(0.0, CONTAINER_H),
    ] {
        let d = corner.sub(origin).x * gradient.x + corner.sub(origin).y * gradient.y;
        min_d = min_d.min(d);
        max_d = max_d.max(d);
    }
    let first = (min_d / 8.0).floor() as i32 - 1;
    let last = (max_d / 8.0).ceil() as i32 + 1;
    let mut stripes: Vec<Vec<V>> = Vec::new();
    for k in first..=last {
        let d0 = k as f32 * 8.0 + 7.0;
        let d1 = k as f32 * 8.0 + 8.0;
        let extent = 160.0;
        let quad = vec![
            origin.add(gradient.mul(d0)).add(along.mul(-extent)),
            origin.add(gradient.mul(d0)).add(along.mul(extent)),
            origin.add(gradient.mul(d1)).add(along.mul(extent)),
            origin.add(gradient.mul(d1)).add(along.mul(-extent)),
        ];
        let clipped = clip_polygon(&quad, container);
        if clipped.len() >= 3 {
            stripes.push(clipped);
        }
    }
    painter.paint_polys(
        window,
        stripes.iter().map(Vec::as_slice),
        hxa(0xFFFFFF, 0.04),
    );
}

struct KnobTransform {
    left: f32,
    top: f32,
    scale: f32,
    rotation: f32,
}

impl KnobTransform {
    fn apply(&self, local: V) -> V {
        let relative = local
            .sub(KNOB_LOCAL_CENTER)
            .mul(self.scale)
            .rotate(self.rotation);
        let in_container = KNOB_LOCAL_CENTER.add(relative);
        V::new(self.left + in_container.x, self.top + in_container.y)
    }
}

fn finish_knob_poly(polygon: Vec<V>, transform: &KnobTransform, container: &[V]) -> Vec<V> {
    let mut polygon = polygon;
    warp_points(&mut polygon, SKETCHY_SM);
    for point in &mut polygon {
        *point = transform.apply(*point);
    }
    clip_polygon(&polygon, container)
}

fn band_rect(x: f32, y: f32, w: f32, h: f32) -> Vec<V> {
    vec![
        V::new(x, y),
        V::new(x + w, y),
        V::new(x + w, y + h),
        V::new(x, y + h),
    ]
}

fn paint_knob(painter: &Painter, window: &mut Window, container: &[V], snapshot: &Snapshot) {
    let knob_left = snapshot.circle_left + 20.0;
    let transform = KnobTransform {
        left: knob_left,
        top: KNOB_TOP,
        scale: 1.0 + 0.1 * snapshot.knob_hover,
        rotation: 5.0_f32.to_radians() * snapshot.knob_hover,
    };
    let knob_base = rounded_rect_points(0.0, 0.0, KNOB_DIAMETER, KNOB_DIAMETER, KNOB_RADIUS, 5.0);

    // Soft drop-shadows from the CSS filter, then the solid outline box-shadow.
    for (dx, dy) in [(1.984, 4.0), (0.0, 2.0)] {
        let shadow = rounded_rect_points(
            dx - 2.5,
            dy - 2.5,
            KNOB_DIAMETER + 5.0,
            KNOB_DIAMETER + 5.0,
            KNOB_RADIUS + 2.5,
            6.0,
        );
        let finished = finish_knob_poly(shadow, &transform, container);
        painter.paint_poly(window, &finished, rgba8(0, 0, 0, 0.16));
    }
    let outline_shadow = rounded_rect_points(
        -1.28 + 3.2,
        -1.28 + 4.16,
        KNOB_DIAMETER + 2.56,
        KNOB_DIAMETER + 2.56,
        KNOB_RADIUS + 1.28,
        6.0,
    );
    let finished = finish_knob_poly(outline_shadow, &transform, container);
    painter.paint_poly(window, &finished, hx(0x1A1A1A));

    // Sun body.
    let sun = finish_knob_poly(knob_base.clone(), &transform, container);
    painter.paint_poly(window, &sun, hx(0xF5C518));

    // Sun inset shadows: top/left highlight and dark bottom edge.
    let highlight = hxa(0xFEFFEF, 0.61);
    let highlight_clear = transparent(highlight);
    let top_band = clip_polygon(&band_rect(0.0, 0.0, KNOB_DIAMETER, 5.0), &knob_base);
    let top_band = finish_knob_poly(top_band, &transform, container);
    painter.paint_gradient(window, &top_band, 180.0, highlight, highlight_clear);
    let left_band = clip_polygon(&band_rect(0.0, 0.0, 5.0, KNOB_DIAMETER), &knob_base);
    let left_band = finish_knob_poly(left_band, &transform, container);
    painter.paint_gradient(window, &left_band, 90.0, highlight, highlight_clear);
    let sun_dark = hxa(0xA1872A, 0.9);
    let bottom_band = clip_polygon(
        &band_rect(0.0, KNOB_DIAMETER - 5.0, KNOB_DIAMETER, 5.0),
        &knob_base,
    );
    let bottom_band = finish_knob_poly(bottom_band, &transform, container);
    painter.paint_gradient(window, &bottom_band, 180.0, transparent(sun_dark), sun_dark);

    // Moon slide (`transform: translateX(100% -> 0)`, 0.3s ease).
    let moon_shift = (1.0 - clamp01(snapshot.dark_ease)) * KNOB_DIAMETER;
    let moon_base = rounded_rect_points(
        moon_shift,
        0.0,
        KNOB_DIAMETER,
        KNOB_DIAMETER,
        KNOB_RADIUS,
        5.0,
    );
    let visible_moon = clip_polygon(&moon_base, &knob_base);
    if visible_moon.len() >= 3 {
        let moon = finish_knob_poly(visible_moon, &transform, container);
        painter.paint_poly(window, &moon, hx(0xD8D4C0));

        let moon_highlight = hxa(0xFEFFEF, 0.61);
        let band = clip_polygon(&band_rect(moon_shift, 0.0, KNOB_DIAMETER, 5.0), &moon_base);
        let band = clip_polygon(&band, &knob_base);
        let band = finish_knob_poly(band, &transform, container);
        painter.paint_gradient(
            window,
            &band,
            180.0,
            moon_highlight,
            transparent(moon_highlight),
        );
        let band = clip_polygon(&band_rect(moon_shift, 0.0, 5.0, KNOB_DIAMETER), &moon_base);
        let band = clip_polygon(&band, &knob_base);
        let band = finish_knob_poly(band, &transform, container);
        painter.paint_gradient(
            window,
            &band,
            90.0,
            moon_highlight,
            transparent(moon_highlight),
        );
        let moon_dark = hxa(0x969696, 0.85);
        let band = clip_polygon(
            &band_rect(moon_shift, KNOB_DIAMETER - 5.0, KNOB_DIAMETER, 5.0),
            &moon_base,
        );
        let band = clip_polygon(&band, &knob_base);
        let band = finish_knob_poly(band, &transform, container);
        painter.paint_gradient(window, &band, 180.0, transparent(moon_dark), moon_dark);

        // Three moon spots; hover shifts them from #9b9787 to #7a7f8c.
        let hover = clamp01(snapshot.moon_hover_ease);
        let spot_color = mix_color(hx(0x9B9787), hx(0x7A7F8C), hover);
        const SPOTS: [(f32, f32, f32, f32); 3] = [
            (25.984, 9.984, 8.0, 8.0),
            (44.0, 29.984, 12.0, 12.0),
            (9.984, 24.0, 24.0, 24.0),
        ];
        for (sx, sy, sw, sh) in SPOTS {
            let spot = rounded_rect_points(sx + moon_shift, sy, sw, sh, CONTAINER_RADIUS, 4.0);
            let spot = clip_polygon(&spot, &moon_base);
            let spot = clip_polygon(&spot, &knob_base);
            let spot = finish_knob_poly(spot, &transform, container);
            painter.paint_poly(window, &spot, spot_color);
        }
    }

    // `::after` radial hover glow around the knob (opacity 0 -> 1, 0.3s ease).
    let glow = clamp01(snapshot.knob_hover_ease);
    if glow > 0.002 {
        let target_alpha = 0.2 * glow;
        let layer_alpha = 1.0 - (1.0 - target_alpha).powf(0.25);
        for layer in 0..4 {
            let radius = 39.0 * (1.0 - layer as f32 / 4.0);
            let mut points = circle_points(KNOB_LOCAL_CENTER, radius, 5.0);
            for point in &mut points {
                *point = transform.apply(*point);
            }
            let clipped = clip_polygon(&points, container);
            painter.paint_poly(window, &clipped, hxa(0xFFFFFF, layer_alpha));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Duration, EASE_CURVE, Instant, THEME_CURVE, THEME_DURATION, Tween, band_rect, clip_polygon,
        rounded_rect_points,
    };

    #[test]
    fn cubic_bezier_matches_css_endpoints_and_overshoot() {
        assert!((THEME_CURVE.sample(0.0)).abs() < 1e-4);
        assert!((THEME_CURVE.sample(1.0) - 1.0).abs() < 1e-4);
        assert!((EASE_CURVE.sample(0.5) - 0.8024).abs() < 1e-3);
        assert!((THEME_CURVE.sample(0.5) - 0.8728).abs() < 1e-3);
        assert!(THEME_CURVE.sample(0.75) > 1.0);
    }

    #[test]
    fn polygon_clipping_keeps_intersection_with_container() {
        let container = rounded_rect_points(0.0, 0.0, 180.0, 80.0, 12.16, 4.0);
        let overflowing = band_rect(-20.0, -20.0, 240.0, 140.0);
        let clipped = clip_polygon(&overflowing, &container);
        assert!(clipped.len() >= 3);
        for point in clipped {
            assert!(point.x >= -0.01 && point.x <= 180.01);
            assert!(point.y >= -0.01 && point.y <= 80.01);
        }
    }

    #[test]
    fn tween_retargets_from_the_current_value() {
        let now = Instant::now();
        let mut tween = Tween::settled(0.0, THEME_DURATION, THEME_CURVE, now);
        tween.retarget(1.0, now, false);
        let midpoint = now + Duration::from_millis(250);
        let value = tween.value_at(midpoint);
        assert!((value - 0.8728).abs() < 0.02);
        tween.retarget(0.0, midpoint, false);
        assert!(tween.from > 0.8 && tween.from < 0.95);
        let finished = midpoint + THEME_DURATION;
        assert!(tween.sample(finished).abs() < 1e-4);
    }
}
