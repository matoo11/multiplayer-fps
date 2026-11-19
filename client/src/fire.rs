// Shots look like a ball of fire flying down the corridor, with sparks where it lands.
// The gun in your hand is here too.

use crate::blocks::draw_box;
use macroquad::prelude::*;

// how fast the fire ball flies (world units per second)
const FLY: f32 = 18.0;

// how long the sparks stay after the ball lands
const SPARKS: f32 = 0.35;

pub struct Fire {
    start: Vec3,
    end: Vec3,
    age: f32,
}

impl Fire {
    pub fn new(start: Vec3, end: Vec3) -> Fire {
        Fire { start, end, age: 0.0 }
    }

    pub fn update(&mut self, dt: f32) {
        self.age += dt;
    }

    // seconds until the ball reaches the end
    fn flight(&self) -> f32 {
        (self.end - self.start).length() / FLY
    }

    pub fn done(&self) -> bool {
        self.age > self.flight() + SPARKS
    }

    pub fn draw(&self) {
        let path = self.end - self.start;
        let len = path.length();
        if len < 0.01 {
            return;
        }
        let dir = path / len;

        if self.age < self.flight() {
            // the ball and a tail behind it: yellow at the front, red and see-through at the back
            let head = self.age * FLY;
            for i in 0..8 {
                let back = i as f32 * 0.12;
                if back > head {
                    break;
                }
                let k = i as f32 / 8.0;
                let spot = self.start + dir * (head - back);
                let color = Color::new(1.0, 0.95 - k * 0.7, 0.3 - k * 0.3, 1.0 - k * 0.8);
                draw_cube(spot, Vec3::splat(0.13 - k * 0.09), None, color);
            }
            return;
        }

        // the ball landed: sparks fly out and fall down
        let t = self.age - self.flight();
        let k = t / SPARKS;
        let back = self.end - dir * 0.05;
        for i in 0..10 {
            let a = i as f32 * 2.4;
            let up = 0.6 + (i % 3) as f32 * 0.5;
            let mut spot = back + (vec3(a.cos(), up, a.sin()) - dir) * t * 1.6;
            spot.y -= t * t * 4.0;
            let color = Color::new(1.0, 0.65 - k * 0.45, 0.1, 1.0 - k);
            draw_cube(spot, Vec3::splat(0.045 * (1.0 - k) + 0.01), None, color);
        }

        // a quick glow on the wall
        if k < 0.5 {
            let glow = Color::new(1.0, 0.8, 0.3, 0.7 * (1.0 - k * 2.0));
            draw_cube(self.end - dir * 0.04, Vec3::splat(0.18 * (1.0 - k * 2.0)), None, glow);
        }
    }
}

// the gun is turned a little to the left, so it points at the cross in the middle of the screen
const TOE: f32 = 0.08;

// where the gun sits, in front of the eye, a bit to the right and down.
// `kick` is 1 right after a shot and goes to 0, it pulls the gun back.
// gives the middle of the gun, the way it points, its right side and its angle.
fn gun_spot(eye: Vec3, angle: f32, kick: f32) -> (Vec3, Vec3, Vec3, f32) {
    let front = vec3(angle.cos(), 0.0, angle.sin());
    let right = vec3(-angle.sin(), 0.0, angle.cos());
    let base = eye + front * (0.34 - kick * 0.05) + right * 0.14 - Vec3::Y * (0.13 - kick * 0.015);

    let a = angle - TOE;
    let gun_front = vec3(a.cos(), 0.0, a.sin());
    let gun_right = vec3(-a.sin(), 0.0, a.cos());
    (base, gun_front, gun_right, a)
}

// the end of the barrel, where the fire comes out
pub fn gun_tip(eye: Vec3, angle: f32, kick: f32) -> Vec3 {
    let (base, front, _, _) = gun_spot(eye, angle, kick);
    base + front * 0.17
}

pub fn draw_gun(eye: Vec3, angle: f32, kick: f32, skin: Color, shirt: Color) {
    let (base, front, right, angle) = gun_spot(eye, angle, kick);
    let up = Vec3::Y;

    let metal = Color::new(0.25, 0.25, 0.28, 1.0);
    let dark = Color::new(0.12, 0.12, 0.14, 1.0);
    let wood = Color::new(0.45, 0.28, 0.15, 1.0);

    // sleeve and hand first, then the gun on top
    draw_box(base - front * 0.13 - up * 0.07 + right * 0.02, vec3(0.14, 0.06, 0.07), angle, shirt);
    draw_box(base - front * 0.05 - up * 0.05, vec3(0.06, 0.05, 0.06), angle, skin);

    draw_box(base, vec3(0.18, 0.05, 0.045), angle, metal);
    draw_box(base + front * 0.12 + up * 0.005, vec3(0.08, 0.03, 0.03), angle, dark);
    draw_box(base - front * 0.05 - up * 0.055, vec3(0.045, 0.07, 0.04), angle, wood);
    // an orange stripe at the front, so it looks like a fire gun
    draw_box(base + front * 0.07 + up * 0.026, vec3(0.06, 0.004, 0.03), angle, ORANGE);
}

// the flash at the end of the gun, drawn flat on the screen
pub fn draw_flash(x: f32, y: f32, strength: f32) {
    draw_circle(x, y, 34.0 * strength, Color::new(1.0, 0.35, 0.0, 0.5));
    draw_circle(x, y, 22.0 * strength, Color::new(1.0, 0.7, 0.1, 0.8));
    draw_circle(x, y, 10.0 * strength, Color::new(1.0, 1.0, 0.8, 1.0));
}
