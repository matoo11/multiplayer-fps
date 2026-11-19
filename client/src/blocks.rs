// The blocky look: tiny pixel textures made in code, and boxes that can turn.

use macroquad::prelude::*;

// how one level looks
pub struct Theme {
    pub name: &'static str,
    pub sky: Color,
    pub wall: Texture2D,
    pub floor: Texture2D,
    // colors for the mini map
    pub map_wall: Color,
    pub map_floor: Color,
}

// level 1 is themes[0], and so on
pub struct Blocks {
    pub themes: Vec<Theme>,
}

impl Blocks {
    // must be called after the window is open
    pub fn new() -> Blocks {
        Blocks { themes: vec![garden(), desert(), volcano()] }
    }

    pub fn theme(&self, level: u8) -> &Theme {
        &self.themes[(level.clamp(1, 3) - 1) as usize]
    }
}

// level 1: mossy stone bricks and grass
fn garden() -> Theme {
    // rows 4 pixels tall, every other row moved by half a brick
    let wall = texture(|x, y| {
        let shift = if (y / 4) % 2 == 0 { 0 } else { 4 };
        if y % 4 == 3 || (x + shift) % 8 == 7 {
            return Color::new(0.3, 0.3, 0.32, 1.0);
        }
        // a bit of moss here and there
        if noise(x, y, 2) > 0.93 {
            return Color::new(0.3, 0.45, 0.25, 1.0);
        }
        let v = 0.5 + noise(x, y, 1) * 0.15;
        Color::new(v, v, v, 1.0)
    });

    let floor = texture(|x, y| {
        let n = noise(x, y, 3);
        if n > 0.9 {
            return Color::new(0.25, 0.4, 0.15, 1.0);
        }
        let g = 0.45 + n * 0.25;
        Color::new(g * 0.55, g, g * 0.35, 1.0)
    });

    Theme {
        name: "Garden",
        sky: Color::new(0.55, 0.75, 1.0, 1.0),
        wall,
        floor,
        map_wall: Color::new(0.45, 0.45, 0.47, 1.0),
        map_floor: Color::new(0.3, 0.55, 0.2, 1.0),
    }
}

// level 2: sandstone with flat layers, and sand
fn desert() -> Theme {
    let wall = texture(|x, y| {
        // a dark line between the layers, and a carved band in the middle
        if y == 0 || y == 15 {
            return Color::new(0.62, 0.5, 0.3, 1.0);
        }
        if (6..=9).contains(&y) && (x % 4 == 0) {
            return Color::new(0.7, 0.58, 0.36, 1.0);
        }
        let v = 0.85 + noise(x, y / 2, 4) * 0.1;
        Color::new(v, v * 0.82, v * 0.55, 1.0)
    });

    let floor = texture(|x, y| {
        let n = noise(x, y, 5);
        if n > 0.92 {
            return Color::new(0.8, 0.68, 0.45, 1.0);
        }
        let v = 0.88 + n * 0.1;
        Color::new(v, v * 0.86, v * 0.6, 1.0)
    });

    Theme {
        name: "Desert",
        sky: Color::new(1.0, 0.82, 0.6, 1.0),
        wall,
        floor,
        map_wall: Color::new(0.75, 0.6, 0.38, 1.0),
        map_floor: Color::new(0.95, 0.85, 0.6, 1.0),
    }
}

// level 3: dark rock bricks and a floor with glowing lava cracks
fn volcano() -> Theme {
    let wall = texture(|x, y| {
        let shift = if (y / 8) % 2 == 0 { 0 } else { 8 };
        if y % 8 == 7 || (x + shift) % 16 == 15 {
            return Color::new(0.08, 0.06, 0.08, 1.0);
        }
        let v = 0.2 + noise(x, y, 6) * 0.1;
        Color::new(v, v * 0.9, v * 1.05, 1.0)
    });

    let floor = texture(|x, y| {
        // two wavy cracks across the block
        let crack = (y as i32 - 5 - (x as i32 / 3) % 3).abs() < 1 || (x as i32 - 11 + (y as i32 / 4) % 2).abs() < 1;
        if crack {
            let hot = 0.8 + noise(x, y, 7) * 0.2;
            return Color::new(1.0, 0.4 * hot, 0.05, 1.0);
        }
        let v = 0.15 + noise(x, y, 8) * 0.1;
        Color::new(v * 1.2, v, v, 1.0)
    });

    Theme {
        name: "Volcano",
        sky: Color::new(0.35, 0.08, 0.05, 1.0),
        wall,
        floor,
        map_wall: Color::new(0.2, 0.18, 0.2, 1.0),
        map_floor: Color::new(0.6, 0.2, 0.05, 1.0),
    }
}

// a 16x16 texture, `paint` gives the color of each pixel
fn texture(paint: impl Fn(u32, u32) -> Color) -> Texture2D {
    let mut img = Image::gen_image_color(16, 16, WHITE);
    for y in 0..16 {
        for x in 0..16 {
            img.set_pixel(x, y, paint(x, y));
        }
    }
    let tex = Texture2D::from_image(&img);
    // keep the pixels sharp instead of blurry
    tex.set_filter(FilterMode::Nearest);
    tex
}

// a "random" number from 0 to 1 for a pixel, but the same every time
fn noise(x: u32, y: u32, seed: u32) -> f32 {
    let mut n = x.wrapping_mul(374761393) ^ y.wrapping_mul(668265263) ^ seed.wrapping_mul(2246822519);
    n = (n ^ (n >> 13)).wrapping_mul(1274126177);
    (n ^ (n >> 16)) as f32 / u32::MAX as f32
}

// a box that turns around the up axis.
// size.x goes the way `angle` points, size.y is the height, size.z is the width.
pub fn draw_box(mid: Vec3, size: Vec3, angle: f32, color: Color) {
    let (c, s) = (angle.cos(), angle.sin());
    let front = vec3(c, 0.0, s) * size.x;
    let right = vec3(-s, 0.0, c) * size.z;
    let up = Vec3::Y * size.y;
    let corner = mid - (front + right + up) / 2.0;

    // each side a bit darker or lighter so the box looks solid
    let dim = |k: f32| Color::new(color.r * k, color.g * k, color.b * k, color.a);
    draw_affine_parallelogram(corner, front, up, None, dim(0.8));
    draw_affine_parallelogram(corner + right, front, up, None, dim(0.8));
    draw_affine_parallelogram(corner, right, up, None, dim(0.65));
    draw_affine_parallelogram(corner + front, right, up, None, dim(0.95));
    draw_affine_parallelogram(corner + up, front, right, None, color);
    draw_affine_parallelogram(corner, front, right, None, dim(0.5));
}

// what is on top of the head (Hard is a yellow hard hat)
pub enum Hat {
    Hard,
    Helmet,
    Mask,
    Antenna,
    Straw,
    Bandana,
}

// one skin a player can pick
pub struct Look {
    pub name: &'static str,
    pub skin: Color,
    pub hair: Color,
    pub eyes: Color,
    pub shirt: Color,
    pub pants: Color,
    pub shoes: Color,
    pub hat: Hat,
}

const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::new(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0)
}

// skin number 1 is LOOKS[0], and so on
pub const LOOKS: [Look; 6] = [
    Look {
        name: "Miner",
        skin: rgb(224, 172, 130),
        hair: rgb(90, 60, 35),
        eyes: rgb(40, 40, 40),
        shirt: rgb(230, 120, 30),
        pants: rgb(90, 90, 100),
        shoes: rgb(60, 40, 25),
        hat: Hat::Hard,
    },
    Look {
        name: "Knight",
        skin: rgb(200, 200, 210),
        hair: rgb(170, 170, 180),
        eyes: rgb(20, 20, 30),
        shirt: rgb(185, 190, 200),
        pants: rgb(110, 110, 125),
        shoes: rgb(70, 70, 80),
        hat: Hat::Helmet,
    },
    Look {
        name: "Ninja",
        skin: rgb(30, 30, 35),
        hair: rgb(20, 20, 25),
        eyes: rgb(255, 255, 255),
        shirt: rgb(35, 35, 40),
        pants: rgb(30, 30, 35),
        shoes: rgb(20, 20, 20),
        hat: Hat::Mask,
    },
    Look {
        name: "Robot",
        skin: rgb(150, 160, 170),
        hair: rgb(120, 130, 140),
        eyes: rgb(0, 230, 255),
        shirt: rgb(40, 90, 200),
        pants: rgb(70, 80, 95),
        shoes: rgb(40, 45, 55),
        hat: Hat::Antenna,
    },
    Look {
        name: "Farmer",
        skin: rgb(240, 190, 150),
        hair: rgb(200, 150, 60),
        eyes: rgb(40, 80, 40),
        shirt: rgb(200, 60, 50),
        pants: rgb(50, 90, 170),
        shoes: rgb(90, 60, 30),
        hat: Hat::Straw,
    },
    Look {
        name: "Pirate",
        skin: rgb(190, 130, 90),
        hair: rgb(30, 20, 15),
        eyes: rgb(30, 30, 30),
        shirt: rgb(240, 240, 230),
        pants: rgb(40, 40, 50),
        shoes: rgb(30, 20, 15),
        hat: Hat::Bandana,
    },
];

// a little block person, `angle` is where they look
pub fn draw_person(x: f32, y: f32, angle: f32, look: &Look) {
    let (c, s) = (angle.cos(), angle.sin());
    let front = vec3(c, 0.0, s);
    let right = vec3(-s, 0.0, c);
    let at = |h: f32| vec3(x, h, y);

    // feet, legs, body
    draw_box(at(0.03), vec3(0.22, 0.06, 0.3), angle, look.shoes);
    draw_box(at(0.2), vec3(0.2, 0.28, 0.3), angle, look.pants);
    draw_box(at(0.5), vec3(0.22, 0.32, 0.36), angle, look.shirt);

    // arms with hands at the end
    for side in [-1.0, 1.0] {
        let arm = at(0.52) + right * side * 0.24;
        draw_box(arm, vec3(0.14, 0.28, 0.12), angle, look.shirt);
        draw_box(arm - Vec3::Y * 0.17, vec3(0.14, 0.06, 0.12), angle, look.skin);
    }

    // head, with hair on top and at the back
    let head = at(0.8);
    draw_box(head, vec3(0.28, 0.28, 0.28), angle, look.skin);
    draw_box(head + Vec3::Y * 0.15, vec3(0.3, 0.04, 0.3), angle, look.hair);
    draw_box(head - front * 0.145, vec3(0.02, 0.28, 0.3), angle, look.hair);

    // the face is on the front side of the head
    let face = head + front * 0.145;
    match look.hat {
        Hat::Hard => {
            draw_box(head + Vec3::Y * 0.18, vec3(0.32, 0.08, 0.32), angle, rgb(250, 210, 40));
            draw_box(face + Vec3::Y * 0.14 + front * 0.04, vec3(0.08, 0.03, 0.3), angle, rgb(250, 210, 40));
        }
        Hat::Helmet => {
            // the helmet covers the whole head, you only see a dark slit
            draw_box(head, vec3(0.3, 0.3, 0.3), angle, rgb(165, 170, 180));
            draw_box(face + front * 0.01 + Vec3::Y * 0.03, vec3(0.01, 0.04, 0.22), angle, look.eyes);
            return;
        }
        Hat::Mask => {
            // a band of skin around the eyes
            draw_box(face + Vec3::Y * 0.03, vec3(0.01, 0.08, 0.26), angle, rgb(210, 160, 120));
        }
        Hat::Antenna => {
            draw_box(head + Vec3::Y * 0.22, vec3(0.03, 0.1, 0.03), angle, look.hair);
            draw_box(head + Vec3::Y * 0.28, vec3(0.06, 0.04, 0.06), angle, RED);
        }
        Hat::Straw => {
            let straw = rgb(230, 200, 110);
            draw_box(head + Vec3::Y * 0.16, vec3(0.46, 0.03, 0.46), angle, straw);
            draw_box(head + Vec3::Y * 0.21, vec3(0.28, 0.08, 0.28), angle, straw);
        }
        Hat::Bandana => {
            draw_box(head + Vec3::Y * 0.12, vec3(0.31, 0.07, 0.31), angle, rgb(200, 30, 30));
        }
    }

    // two eyes
    let eyes = face + front * 0.006 + Vec3::Y * 0.03;
    draw_box(eyes + right * 0.06, vec3(0.01, 0.05, 0.05), angle, look.eyes);
    draw_box(eyes - right * 0.06, vec3(0.01, 0.05, 0.05), angle, look.eyes);
}
