mod blocks;
mod fire;

use blocks::{Blocks, LOOKS, draw_person};
use fire::{Fire, draw_flash, draw_gun, gun_tip};
use macroquad::prelude::*;
use shared::*;
use std::collections::HashMap;
use std::io::{self, Write};
use std::net::{SocketAddr, ToSocketAddrs};
use std::thread;
use std::time::{Duration, Instant};

const SPEED: f32 = 2.5;
const TURN: f32 = 2.5;
// how much one pixel of mouse movement turns you
const MOUSE_TURN: f32 = 0.004;
const EYE: f32 = 0.65;

// classic look
const SKY: Color = Color::new(0.05, 0.05, 0.1, 1.0);
const FLOOR: Color = Color::new(0.15, 0.15, 0.2, 1.0);
const WALL: Color = Color::new(0.85, 0.85, 0.9, 1.0);
const EDGE: Color = Color::new(0.1, 0.1, 0.15, 1.0);

const PANEL: Color = Color::new(0.0, 0.0, 0.0, 0.6);

fn main() {
    let server = loop {
        let mut ip = ask("Enter IP Address: ");
        if !ip.contains(':') {
            ip = format!("{ip}:{PORT}");
        }
        match to_addr(&ip) {
            Some(addr) => break addr,
            None => println!("Bad address, try again (example: 127.0.0.1:{PORT})"),
        }
    };

    let name = loop {
        let name = ask("Enter Name: ");
        if !name.is_empty() && name.chars().count() <= MAX_NAME {
            break name;
        }
        println!("Name must be 1 to {MAX_NAME} letters");
    };

    println!("Starting...");

    let mut net = match Net::bind("0.0.0.0:0") {
        Ok(net) => net,
        Err(e) => {
            println!("Could not open a socket: {e}");
            return;
        }
    };

    let Some(id) = join(&mut net, server, &name) else {
        return;
    };
    println!("Joined as player {id}");

    let conf = Conf {
        window_title: "Maze Hunt".to_string(),
        window_width: 1024,
        window_height: 700,
        ..Default::default()
    };
    macroquad::Window::from_config(conf, run(net, server, id));
}

fn ask(text: &str) -> String {
    print!("{text}");
    io::stdout().flush().ok();
    let mut line = String::new();
    io::stdin().read_line(&mut line).ok();
    line.trim().to_string()
}

// the server listens on IPv4, so pick an IPv4 address ("localhost" can give IPv6 first)
fn to_addr(text: &str) -> Option<SocketAddr> {
    text.to_socket_addrs().ok()?.find(|a| a.is_ipv4())
}

// say Hello until the server answers. UDP can lose packets, so we try a few times.
fn join(net: &mut Net, server: SocketAddr, name: &str) -> Option<u32> {
    for _ in 0..10 {
        net.send(&ToServer::Hello { name: name.to_string() }, server);

        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(500) {
            while let Some((msg, from)) = net.recv::<ToClient>() {
                if from != server {
                    continue;
                }
                match msg {
                    ToClient::Welcome { id } => return Some(id),
                    ToClient::Full => {
                        println!("Server is full, try later");
                        return None;
                    }
                    ToClient::State { .. } => {}
                }
            }
            thread::sleep(Duration::from_millis(10));
        }
    }
    println!("Could not reach the server at {server}");
    None
}

// where a point in the world shows up on the screen, None if it is behind us
fn to_screen(cam: &Camera3D, spot: Vec3) -> Option<(f32, f32)> {
    let v = cam.matrix() * spot.extend(1.0);
    if v.w <= 0.0 {
        return None;
    }
    let x = (v.x / v.w + 1.0) * 0.5 * screen_width();
    let y = (1.0 - v.y / v.w) * 0.5 * screen_height();
    Some((x, y))
}

async fn run(net: Net, server: SocketAddr, id: u32) {
    // textures need the window, so the game is made here and not in main
    let mut game = Game::new(net, server, id);
    loop {
        if is_key_pressed(KeyCode::Escape) {
            break;
        }
        // a long pause (like dragging the window) should not throw us through walls
        let dt = get_frame_time().min(0.1);

        game.read();
        game.input(dt);
        game.smooth(dt);
        game.send();
        game.draw();

        next_frame().await;
    }
    game.grab(false);
    game.bye();
}

struct Game {
    net: Net,
    server: SocketAddr,
    id: u32,
    map: Map,
    level: u8,
    // 0 means the server has not placed us yet
    life: u32,
    x: f32,
    y: f32,
    angle: f32,
    seq: u32,
    tick: u32,
    players: Vec<Player>,
    // where we draw the other players, moves smoothly toward where the server says
    shown: HashMap<u32, (f32, f32)>,
    news: Vec<String>,
    last_send: Instant,
    last_heard: Instant,
    reload: f32,
    flash: f32,
    // fire balls flying around, ours and other players'
    fires: Vec<Fire>,
    // the newest shot from the server we already drew
    last_shot: u32,
    // seconds left to show the big "Level 2: Desert" text
    banner: f32,
    // seconds left to show "HIT!"
    hit_time: f32,
    // true while the game has the mouse (cursor hidden, mouse turns you)
    grabbed: bool,
    last_mouse: Vec2,
    blocks: Blocks,
    // true = stone and grass blocks, false = the classic plain walls
    blocky: bool,
    // our skin, 0 while we are still on the pick screen
    skin: u8,
    // the skin shown on the pick screen (0 to 5)
    pick: usize,
}

impl Game {
    fn new(net: Net, server: SocketAddr, id: u32) -> Game {
        Game {
            net,
            server,
            id,
            map: Map::new(1),
            level: 0,
            life: 0,
            x: 1.5,
            y: 1.5,
            angle: 0.0,
            seq: 0,
            tick: 0,
            players: Vec::new(),
            shown: HashMap::new(),
            news: Vec::new(),
            last_send: Instant::now(),
            last_heard: Instant::now(),
            reload: 0.0,
            flash: 0.0,
            fires: Vec::new(),
            last_shot: 0,
            banner: 0.0,
            hit_time: 0.0,
            grabbed: false,
            last_mouse: Vec2::ZERO,
            blocks: Blocks::new(),
            blocky: true,
            skin: 0,
            pick: 0,
        }
    }

    fn read(&mut self) {
        while let Some((msg, from)) = self.net.recv::<ToClient>() {
            if from != self.server {
                continue;
            }
            self.last_heard = Instant::now();

            let ToClient::State { tick, level, players, news, shots } = msg else {
                continue;
            };
            // old packets can show up late, ignore them
            if tick <= self.tick {
                continue;
            }
            self.tick = tick;

            if level != self.level {
                self.level = level;
                self.map = Map::new(level);
                self.banner = 3.0;
            }

            // fire from other players (ours is already drawn when we press the key)
            for shot in shots {
                if shot.id <= self.last_shot {
                    continue;
                }
                self.last_shot = shot.id;
                if shot.by != self.id {
                    let start = vec3(shot.x, 0.5, shot.y);
                    let end = vec3(shot.ex, 0.5, shot.ey);
                    // start in front of them, not inside their body
                    let start = start + (end - start).normalize_or_zero() * 0.25;
                    self.fires.push(Fire::new(start, end));
                }
            }

            // the server moved us (we joined, got hit, or a new level started)
            if let Some(me) = players.iter().find(|p| p.id == self.id)
                && me.life > self.life
            {
                self.life = me.life;
                self.x = me.x;
                self.y = me.y;
                self.angle = me.angle;
            }

            // our score went up, so our last shot hit someone
            let old = self.players.iter().find(|p| p.id == self.id).map(|p| p.score);
            let new = players.iter().find(|p| p.id == self.id).map(|p| p.score);
            if let (Some(old), Some(new)) = (old, new)
                && new > old
            {
                self.hit_time = 0.6;
            }

            self.players = players;
            self.news = news;
        }
    }

    // the mouse: click the game to use it, then moving left and right turns you
    // and a left click shoots. Tab gives the mouse back.
    // gives true when the player clicked to shoot.
    fn mouse(&mut self) -> bool {
        // while the mouse is taken, macroquad adds up the real mouse movement
        // into mouse_position, so the change since last frame is how far it moved
        let spot: Vec2 = mouse_position().into();
        let dx = spot.x - self.last_mouse.x;
        self.last_mouse = spot;

        if !self.grabbed {
            // the first click only takes the mouse, it does not shoot.
            // (windows can also send a fake click when the window gets focus,
            // this way that click can never fire a shot)
            if is_mouse_button_pressed(MouseButton::Left) {
                self.grab(true);
            }
            return false;
        }
        if is_key_pressed(KeyCode::Tab) {
            self.grab(false);
            return false;
        }

        self.angle += dx * MOUSE_TURN;
        is_mouse_button_pressed(MouseButton::Left)
    }

    fn grab(&mut self, on: bool) {
        self.grabbed = on;
        set_cursor_grab(on);
        show_mouse(!on);
        // start counting from here, so the view does not jump
        self.last_mouse = mouse_position().into();
    }

    fn input(&mut self, dt: f32) {
        self.reload -= dt;
        self.flash -= dt;
        if is_key_pressed(KeyCode::T) {
            self.blocky = !self.blocky;
        }
        if self.skin == 0 {
            self.choose();
            return;
        }
        if self.life == 0 {
            return;
        }

        if is_key_down(KeyCode::Left) || is_key_down(KeyCode::A) {
            self.angle -= TURN * dt;
        }
        if is_key_down(KeyCode::Right) || is_key_down(KeyCode::D) {
            self.angle += TURN * dt;
        }
        let clicked = self.mouse();

        let mut walk = 0.0;
        let mut side = 0.0;
        if is_key_down(KeyCode::Up) || is_key_down(KeyCode::W) {
            walk += 1.0;
        }
        if is_key_down(KeyCode::Down) || is_key_down(KeyCode::S) {
            walk -= 1.0;
        }
        if is_key_down(KeyCode::E) {
            side += 1.0;
        }
        if is_key_down(KeyCode::Q) {
            side -= 1.0;
        }

        let (c, s) = (self.angle.cos(), self.angle.sin());
        let dx = (c * walk - s * side) * SPEED * dt;
        let dy = (s * walk + c * side) * SPEED * dt;
        (self.x, self.y) = self.map.slide(self.x, self.y, dx, dy);

        let fire = is_key_pressed(KeyCode::Space) || clicked;
        if fire && self.reload <= 0.0 {
            self.reload = RELOAD;
            self.flash = 0.08;
            // the fire goes from the gun to the wall in the middle of the screen
            let dist = self.shot_length();
            let start = gun_tip(self.eye(), self.angle, 0.0);
            let end = vec3(self.x + c * dist, EYE - 0.05, self.y + s * dist);
            self.fires.push(Fire::new(start, end));
            let shot = ToServer::Shoot { life: self.life, x: self.x, y: self.y, angle: self.angle };
            self.net.send(&shot, self.server);
        }
    }

    // slide the other players toward their real spot so they don't jump around
    fn smooth(&mut self, dt: f32) {
        let k = (dt * 15.0).min(1.0);
        for p in &self.players {
            let spot = self.shown.entry(p.id).or_insert((p.x, p.y));
            let (dx, dy) = (p.x - spot.0, p.y - spot.1);
            if dx * dx + dy * dy > 2.0 {
                // they respawned, just jump
                *spot = (p.x, p.y);
            } else {
                spot.0 += dx * k;
                spot.1 += dy * k;
            }
        }
        let ids: Vec<u32> = self.players.iter().map(|p| p.id).collect();
        self.shown.retain(|id, _| ids.contains(id));

        for fire in &mut self.fires {
            fire.update(dt);
        }
        self.fires.retain(|f| !f.done());
        self.banner -= dt;
        self.hit_time -= dt;
    }

    // how far our shot goes: to the first player in front of us, or else to the wall.
    // the server does the same check, this is only so the fire stops in the right place.
    fn shot_length(&self) -> f32 {
        let (dx, dy) = (self.angle.cos(), self.angle.sin());
        let mut best = self.map.ray(self.x, self.y, self.angle);
        for (_, x, y) in self.others() {
            let (ox, oy) = (x - self.x, y - self.y);
            let along = ox * dx + oy * dy;
            let side = (ox * dy - oy * dx).abs();
            if along > 0.0 && along < best && side < HIT_SIZE {
                best = along;
            }
        }
        best
    }

    fn eye(&self) -> Vec3 {
        vec3(self.x, EYE, self.y)
    }

    // 1 right after a shot, then slowly back to 0. pulls the gun back.
    fn kick(&self) -> f32 {
        (self.reload / RELOAD).clamp(0.0, 1.0)
    }

    // the pick screen: left and right to look at the skins, enter to play
    fn choose(&mut self) {
        let count = LOOKS.len();
        if is_key_pressed(KeyCode::Left) || is_key_pressed(KeyCode::A) {
            self.pick = (self.pick + count - 1) % count;
        }
        if is_key_pressed(KeyCode::Right) || is_key_pressed(KeyCode::D) {
            self.pick = (self.pick + 1) % count;
        }
        if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter) {
            self.skin = self.pick as u8 + 1;
            // wait a moment before you can shoot, so the enter key does not carry over
            self.reload = 0.3;
        }
    }

    // tell the server where we are (this also tells it we are still here).
    // we send it while picking a skin too, so the server does not think we left.
    fn send(&mut self) {
        if self.life == 0 || self.last_send.elapsed() < SEND_RATE {
            return;
        }
        self.last_send = Instant::now();
        self.seq += 1;
        let msg = ToServer::Move {
            seq: self.seq,
            life: self.life,
            x: self.x,
            y: self.y,
            angle: self.angle,
            skin: self.skin,
        };
        self.net.send(&msg, self.server);
    }

    fn bye(&self) {
        // send it a few times in case one gets lost
        for _ in 0..3 {
            self.net.send(&ToServer::Bye, self.server);
        }
    }

    fn others(&self) -> impl Iterator<Item = (&Player, f32, f32)> {
        // players still picking a skin are not in the maze yet
        self.players.iter().filter(|p| p.id != self.id && p.skin > 0).map(|p| {
            let (x, y) = self.shown.get(&p.id).copied().unwrap_or((p.x, p.y));
            (p, x, y)
        })
    }

    fn draw(&self) {
        if self.skin == 0 {
            self.draw_picker();
            return;
        }
        let theme = self.blocks.theme(self.level);
        clear_background(if self.blocky { theme.sky } else { SKY });

        let (c, s) = (self.angle.cos(), self.angle.sin());
        let cam = Camera3D {
            position: self.eye(),
            target: self.eye() + vec3(c, 0.0, s),
            up: Vec3::Y,
            fovy: 70f32.to_radians(),
            ..Default::default()
        };
        set_camera(&cam);
        self.draw_world();
        for fire in &self.fires {
            fire.draw();
        }

        // the gun is drawn last and on top of everything, so it never goes into a wall.
        // to do that we draw what we have so far, then forget how far away things were.
        unsafe {
            let mut gl = get_internal_gl();
            gl.flush();
            gl.quad_context.clear(None, Some(1.0), None);
        }
        let me = &LOOKS[(self.skin as usize - 1) % LOOKS.len()];
        draw_gun(self.eye(), self.angle, self.kick(), me.skin, me.shirt);

        set_default_camera();
        if self.flash > 0.0 {
            let tip = gun_tip(self.eye(), self.angle, self.kick());
            if let Some((x, y)) = to_screen(&cam, tip) {
                draw_flash(x, y, self.flash / 0.08);
            }
        }
        self.draw_names(&cam);
        self.draw_hud();
        self.draw_minimap();
        self.draw_banner();
    }

    fn draw_banner(&self) {
        if self.banner <= 0.0 {
            return;
        }
        let theme = self.blocks.theme(self.level);
        let text = format!("Level {}: {}", self.level, theme.name);
        // fade out in the last second
        let alpha = self.banner.min(1.0);
        let size = measure_text(&text, None, 64, 1.0);
        let (x, y) = ((screen_width() - size.width) / 2.0, screen_height() * 0.3);
        draw_text(&text, x + 3.0, y + 3.0, 64.0, Color::new(0.0, 0.0, 0.0, alpha * 0.7));
        draw_text(&text, x, y, 64.0, Color::new(1.0, 0.85, 0.2, alpha));
    }

    // how dark something far away should be, so you can feel how long a corridor is
    fn fade(&self, spot: Vec3) -> f32 {
        let dist = vec2(spot.x - self.x, spot.z - self.y).length();
        (dist / 12.0).min(1.0)
    }

    fn draw_world(&self) {
        let (w, h) = (self.map.w as f32, self.map.h as f32);
        let floor = &self.blocks.theme(self.level).floor;
        if self.blocky {
            // one floor block per floor cell
            for cy in 0..self.map.h {
                for cx in 0..self.map.w {
                    if self.map.is_wall(cx, cy) {
                        continue;
                    }
                    let start = vec3(cx as f32, 0.0, cy as f32);
                    let k = 1.0 - self.fade(start + vec3(0.5, 0.0, 0.5)) * 0.5;
                    let tint = Color::new(k, k, k, 1.0);
                    draw_affine_parallelogram(start, Vec3::X, Vec3::Z, Some(floor), tint);
                }
            }
        } else {
            draw_plane(vec3(w / 2.0, 0.0, h / 2.0), vec2(w / 2.0, h / 2.0), None, FLOOR);
        }

        // only draw wall sides that touch a floor cell, those are the only ones you can see
        for cy in 0..self.map.h {
            for cx in 0..self.map.w {
                if self.map.is_wall(cx, cy) {
                    continue;
                }
                let (x, z) = (cx as f32, cy as f32);
                if self.map.is_wall(cx, cy.wrapping_sub(1)) {
                    self.draw_side(vec3(x, 0.0, z), Vec3::X, Vec3::Z, 1.0);
                }
                if self.map.is_wall(cx, cy + 1) {
                    self.draw_side(vec3(x, 0.0, z + 1.0), Vec3::X, -Vec3::Z, 1.0);
                }
                if self.map.is_wall(cx.wrapping_sub(1), cy) {
                    self.draw_side(vec3(x, 0.0, z), Vec3::Z, Vec3::X, 0.75);
                }
                if self.map.is_wall(cx + 1, cy) {
                    self.draw_side(vec3(x + 1.0, 0.0, z), Vec3::Z, -Vec3::X, 0.75);
                }
            }
        }

        for (p, x, y) in self.others() {
            let look = &LOOKS[(p.skin as usize - 1) % LOOKS.len()];
            if self.blocky {
                draw_person(x, y, p.angle, look);
                continue;
            }
            draw_sphere(vec3(x, EYE, y), 0.25, None, look.shirt);
            // a small dark box on their front, so you can see where they look
            let (c, s) = (p.angle.cos(), p.angle.sin());
            draw_cube(vec3(x + c * 0.25, EYE, y + s * 0.25), vec3(0.12, 0.12, 0.12), None, BLACK);
        }
    }

    // one side of a wall block: a 1x1 square standing up from `start` along `along`.
    // `out` points into the corridor. `light` makes some sides darker so corners stand out.
    fn draw_side(&self, start: Vec3, along: Vec3, out: Vec3, light: f32) {
        let fade = self.fade(start + along * 0.5);

        if self.blocky {
            // the texture is multiplied by this, so it can only make it darker
            let k = light * (1.0 - fade * 0.5);
            let tint = Color::new(k, k, k, 1.0);
            draw_affine_parallelogram(start, along, Vec3::Y, Some(&self.blocks.theme(self.level).wall), tint);
            return;
        }

        // far walls fade into the dark
        let fade = fade * 0.85;
        let base = Color::new(WALL.r * light, WALL.g * light, WALL.b * light, 1.0);
        let color = Color::new(
            base.r + (SKY.r - base.r) * fade,
            base.g + (SKY.g - base.g) * fade,
            base.b + (SKY.b - base.b) * fade,
            1.0,
        );
        draw_affine_parallelogram(start, along, Vec3::Y, None, color);

        // dark edges, pushed a tiny bit into the corridor so they are not hidden by the wall
        let s = start + out * 0.002;
        let up = Vec3::Y;
        draw_line_3d(s, s + along, EDGE);
        draw_line_3d(s + up, s + along + up, EDGE);
        draw_line_3d(s, s + up, EDGE);
        draw_line_3d(s + along, s + along + up, EDGE);
    }

    fn draw_names(&self, cam: &Camera3D) {
        for (p, x, y) in self.others() {
            // only show the name if no wall is in the way
            let (dx, dy) = (x - self.x, y - self.y);
            let dist = (dx * dx + dy * dy).sqrt();
            if self.map.ray(self.x, self.y, dy.atan2(dx)) < dist - 0.3 {
                continue;
            }
            let Some((sx, sy)) = to_screen(cam, vec3(x, 1.2, y)) else {
                continue;
            };
            let size = measure_text(&p.name, None, 20, 1.0);
            draw_text(&p.name, sx - size.width / 2.0, sy, 20.0, WHITE);
        }
    }

    fn draw_hud(&self) {
        let (w, h) = (screen_width(), screen_height());

        // crosshair
        // the cross turns red and gets bigger when a shot now would hit someone
        let on_target = self.life > 0 && self.shot_length() < self.map.ray(self.x, self.y, self.angle);
        let (aim, arm) = if on_target {
            (RED, 16.0)
        } else if self.blocky {
            (WHITE, 10.0)
        } else {
            (GREEN, 10.0)
        };
        draw_line(w / 2.0 - arm, h / 2.0, w / 2.0 + arm, h / 2.0, 3.0, aim);
        draw_line(w / 2.0, h / 2.0 - arm, w / 2.0, h / 2.0 + arm, 3.0, aim);

        // "HIT!" for a moment after our score goes up
        if self.hit_time > 0.0 {
            let alpha = (self.hit_time / 0.6).min(1.0);
            draw_text("HIT!", w / 2.0 + 20.0, h / 2.0 - 20.0, 40.0, Color::new(1.0, 0.2, 0.1, alpha));
        }

        // dark box so the text is easy to read over bright walls
        let rows = self.players.len().min(8) as f32;
        draw_rectangle(8.0, 8.0, 250.0, 100.0 + rows * 22.0 + 12.0, PANEL);

        draw_text(format!("FPS: {}", get_fps()), 16.0, 30.0, 30.0, YELLOW);
        draw_text(format!("Level {} / 3", self.level.max(1)), 16.0, 58.0, 24.0, WHITE);

        // score board, best first
        let mut list: Vec<&Player> = self.players.iter().collect();
        list.sort_by_key(|p| std::cmp::Reverse(p.score));
        draw_text(format!("Score (first to {WIN_SCORE})"), 16.0, 90.0, 22.0, LIGHTGRAY);
        for (i, p) in list.iter().take(8).enumerate() {
            let color = if p.id == self.id { GREEN } else { WHITE };
            let line = if p.skin == 0 {
                format!("{:<16} picking...", p.name)
            } else {
                format!("{:<16} {}", p.name, p.score)
            };
            draw_text(line, 16.0, 114.0 + i as f32 * 22.0, 22.0, color);
        }

        // what just happened
        if !self.news.is_empty() {
            let tall = self.news.len() as f32 * 26.0 + 12.0;
            draw_rectangle(8.0, h - tall - 8.0, 420.0, tall, PANEL);
        }
        for (i, text) in self.news.iter().enumerate() {
            let y = h - 20.0 - (self.news.len() - 1 - i) as f32 * 26.0;
            draw_text(text, 16.0, y, 26.0, ORANGE);
        }

        if self.life == 0 {
            draw_text("Joining...", w / 2.0 - 60.0, h / 2.0 - 40.0, 36.0, WHITE);
        }
        if self.last_heard.elapsed() > TIMEOUT {
            draw_text("Lost connection to server", w / 2.0 - 170.0, h / 2.0 + 60.0, 36.0, RED);
        }
    }

    fn draw_picker(&self) {
        let garden = self.blocks.theme(1);
        clear_background(garden.sky);
        let look = &LOOKS[self.pick];

        // look at the character from the front, it turns slowly
        let cam = Camera3D {
            position: vec3(2.6, 0.8, 0.0),
            target: vec3(0.0, 0.48, 0.0),
            up: Vec3::Y,
            fovy: 45f32.to_radians(),
            ..Default::default()
        };
        set_camera(&cam);
        let tint = Color::new(1.0, 1.0, 1.0, 1.0);
        draw_affine_parallelogram(vec3(-0.5, 0.0, -0.5), Vec3::X, Vec3::Z, Some(&garden.floor), tint);
        draw_person(0.0, 0.0, get_time() as f32 * 0.8, look);
        set_default_camera();

        let (w, h) = (screen_width(), screen_height());
        let center = |text: &str, y: f32, size: u16, color: Color| {
            let width = measure_text(text, None, size, 1.0).width;
            draw_text(text, (w - width) / 2.0, y, size as f32, color);
        };
        draw_rectangle(0.0, 0.0, w, 90.0, PANEL);
        center("Pick your skin", 58.0, 44, WHITE);

        draw_rectangle(0.0, h - 150.0, w, 150.0, PANEL);
        center(&format!("<   {}   >", look.name), h - 95.0, 50, YELLOW);
        center(&format!("{} / {}", self.pick + 1, LOOKS.len()), h - 60.0, 24, LIGHTGRAY);
        center("Left / Right to change, Enter to play", h - 25.0, 24, WHITE);
    }

    fn draw_minimap(&self) {
        let tile = 200.0 / self.map.w as f32;
        let size = vec2(self.map.w as f32 * tile, self.map.h as f32 * tile);
        let left = screen_width() - size.x - 16.0;
        let top = 16.0;

        let theme = self.blocks.theme(self.level);
        let (wall, floor) = if self.blocky { (theme.map_wall, theme.map_floor) } else { (GRAY, PANEL) };
        draw_rectangle(left - 4.0, top - 4.0, size.x + 8.0, size.y + 8.0, PANEL);
        draw_rectangle(left, top, size.x, size.y, floor);
        for cy in 0..self.map.h {
            for cx in 0..self.map.w {
                if self.map.is_wall(cx, cy) {
                    draw_rectangle(left + cx as f32 * tile, top + cy as f32 * tile, tile, tile, wall);
                }
            }
        }
        draw_text("T: change style", left, top + size.y + 22.0, 20.0, WHITE);
        let hint = if self.grabbed { "Tab: free the mouse" } else { "Click: use the mouse" };
        draw_text(hint, left, top + size.y + 44.0, 20.0, WHITE);

        if self.life > 0 {
            let (sx, sy) = (left + self.x * tile, top + self.y * tile);
            let (c, s) = (self.angle.cos(), self.angle.sin());
            let me = if self.blocky { YELLOW } else { GREEN };
            draw_circle(sx, sy, tile * 0.35, me);
            draw_line(sx, sy, sx + c * tile, sy + s * tile, 2.0, me);
        }
    }
}
