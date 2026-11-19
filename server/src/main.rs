use shared::*;
use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

struct Client {
    id: u32,
    name: String,
    x: f32,
    y: f32,
    angle: f32,
    seq: u32,
    life: u32,
    score: u32,
    seen: Instant,
    shot: Option<Instant>,
    skin: u8,
}

// a tiny random number maker, good enough to pick spawn spots
struct Dice(u64);

impl Dice {
    fn new() -> Dice {
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|t| t.as_nanos() as u64)
            .unwrap_or(1);
        Dice(seed | 1)
    }

    fn roll(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

struct Game {
    map: Map,
    level: u8,
    clients: HashMap<SocketAddr, Client>,
    news: Vec<(String, Instant)>,
    dice: Dice,
    next_id: u32,
    // shots from the last moment, sent to everyone so they can draw the fire
    shots: Vec<(Shot, Instant)>,
    next_shot: u32,
}

impl Game {
    // pick a floor spot, try to keep away from other players.
    // also gives the angle that looks down the longest corridor, so you don't start facing a wall
    fn spot(&mut self) -> (f32, f32, f32) {
        let spots = self.map.spots();
        let mut pick = spots[0];
        for _ in 0..30 {
            pick = spots[self.dice.roll(spots.len())];
            let far = self.clients.values().all(|c| {
                let (dx, dy) = (c.x - pick.0, c.y - pick.1);
                dx * dx + dy * dy > 9.0
            });
            if far {
                break;
            }
        }

        let (x, y) = pick;
        let mut angle = 0.0;
        let mut best = 0.0;
        for i in 0..4 {
            let a = i as f32 * std::f32::consts::FRAC_PI_2;
            let dist = self.map.ray(x, y, a);
            if dist > best {
                best = dist;
                angle = a;
            }
        }
        (x, y, angle)
    }

    fn say(&mut self, text: String) {
        println!("{text}");
        self.news.push((text, Instant::now()));
    }

    fn hello(&mut self, net: &Net, from: SocketAddr, name: &str) {
        // the client sends Hello again if it missed our Welcome
        if let Some(c) = self.clients.get(&from) {
            net.send(&ToClient::Welcome { id: c.id }, from);
            return;
        }
        if self.clients.len() >= MAX_PLAYERS {
            net.send(&ToClient::Full, from);
            return;
        }

        let id = self.next_id;
        self.next_id += 1;
        let name = clean_name(name);
        let (x, y, angle) = self.spot();
        net.send(&ToClient::Welcome { id }, from);

        let now = Instant::now();
        self.clients.insert(
            from,
            Client { id, name: name.clone(), x, y, angle, seq: 0, life: 1, score: 0, seen: now, shot: None, skin: 0 },
        );
        self.say(format!("{name} joined"));
        println!("  ({from}, id {id}, {} online)", self.clients.len());
    }

    fn set_skin(&mut self, from: SocketAddr, skin: u8) {
        if let Some(c) = self.clients.get_mut(&from) {
            c.skin = skin.min(SKINS);
        }
    }

    fn moved(&mut self, from: SocketAddr, seq: u32, life: u32, x: f32, y: f32, angle: f32) {
        let Some(c) = self.clients.get_mut(&from) else {
            return;
        };
        c.seen = Instant::now();

        // ignore packets from an old life, packets that came late,
        // and positions inside walls
        if life != c.life || seq <= c.seq || !self.map.free(x, y) {
            return;
        }
        c.seq = seq;
        c.x = x;
        c.y = y;
        c.angle = angle;
    }

    fn shoot(&mut self, from: SocketAddr, life: u32, x: f32, y: f32, angle: f32) {
        let Some(me) = self.clients.get_mut(&from) else {
            return;
        };
        // you can not shoot while you are still picking a skin
        let reloading = me.shot.is_some_and(|t| t.elapsed().as_secs_f32() < RELOAD);
        if me.skin == 0 || life != me.life || reloading || !self.map.free(x, y) {
            return;
        }
        me.shot = Some(Instant::now());
        let shooter = me.name.clone();
        let shooter_id = me.id;

        // find the closest player in front of us, before the wall
        let wall = self.map.ray(x, y, angle);
        let (dx, dy) = (angle.cos(), angle.sin());
        let mut best: Option<(SocketAddr, f32)> = None;

        for (addr, c) in &self.clients {
            // players still picking a skin are not in the game yet
            if *addr == from || c.skin == 0 {
                continue;
            }
            let (ox, oy) = (c.x - x, c.y - y);
            let along = ox * dx + oy * dy;
            let side = (ox * dy - oy * dx).abs();
            if along > 0.0 && along < wall && side < HIT_SIZE && best.is_none_or(|(_, d)| along < d) {
                best = Some((*addr, along));
            }
        }

        // remember the shot, it stops at the player it hit or at the wall
        let dist = best.map_or(wall, |(_, d)| d);
        self.next_shot += 1;
        let shot = Shot { id: self.next_shot, by: shooter_id, x, y, ex: x + dx * dist, ey: y + dy * dist };
        self.shots.push((shot, Instant::now()));

        let Some((target, _)) = best else {
            return;
        };

        // the target goes back to a new spot
        let (sx, sy, sa) = self.spot();
        let Some(victim) = self.clients.get_mut(&target) else {
            return;
        };
        victim.life += 1;
        victim.x = sx;
        victim.y = sy;
        victim.angle = sa;
        let victim = victim.name.clone();

        let Some(me) = self.clients.get_mut(&from) else {
            return;
        };
        me.score += 1;
        let score = me.score;
        self.say(format!("{shooter} hit {victim}"));

        if score >= WIN_SCORE {
            self.say(format!("{shooter} won level {}!", self.level));
            self.next_level();
        }
    }

    fn next_level(&mut self) {
        self.level = self.level % 3 + 1;
        self.map = Map::new(self.level);
        self.say(format!("Level {} started", self.level));

        let addrs: Vec<SocketAddr> = self.clients.keys().copied().collect();
        for addr in addrs {
            let (x, y, angle) = self.spot();
            if let Some(c) = self.clients.get_mut(&addr) {
                c.score = 0;
                c.life += 1;
                c.x = x;
                c.y = y;
                c.angle = angle;
            }
        }
    }

    // drop players we have not heard from in a while
    fn drop_silent(&mut self) {
        let mut gone = Vec::new();
        self.clients.retain(|_, c| {
            let alive = c.seen.elapsed() < TIMEOUT;
            if !alive {
                gone.push(c.name.clone());
            }
            alive
        });
        for name in gone {
            self.say(format!("{name} timed out"));
        }
    }

    fn send_state(&mut self, net: &Net, tick: u32) {
        self.news.retain(|(_, at)| at.elapsed() < Duration::from_secs(4));
        let news: Vec<String> = self.news.iter().rev().take(4).rev().map(|(t, _)| t.clone()).collect();

        let players: Vec<Player> = self
            .clients
            .values()
            .map(|c| Player {
                id: c.id,
                name: c.name.clone(),
                x: c.x,
                y: c.y,
                angle: c.angle,
                score: c.score,
                life: c.life,
                skin: c.skin,
            })
            .collect();

        // a shot is sent a few times, so it still shows up if one packet is lost
        self.shots.retain(|(_, at)| at.elapsed() < Duration::from_millis(300));
        let shots: Vec<Shot> = self.shots.iter().map(|(s, _)| s.clone()).collect();

        let state = ToClient::State { tick, level: self.level, players, news, shots };
        for addr in self.clients.keys() {
            net.send(&state, *addr);
        }
    }
}

fn main() {
    // usage: server [port] [start level]
    let mut args = std::env::args().skip(1);
    let port = args.next().and_then(|p| p.parse().ok()).unwrap_or(PORT);
    let level = args.next().and_then(|l| l.parse().ok()).unwrap_or(1u8).clamp(1, 3);

    // 0.0.0.0 means other computers can reach us too
    let mut net = match Net::bind(&format!("0.0.0.0:{port}")) {
        Ok(net) => net,
        Err(e) => {
            eprintln!("Could not open port {port}: {e}");
            return;
        }
    };

    println!("Server running on port {port}, level {level}");
    if let Some(ip) = local_ip() {
        println!("Players can join with {ip}:{port}");
    }

    let mut game = Game {
        map: Map::new(level),
        level,
        clients: HashMap::new(),
        news: Vec::new(),
        dice: Dice::new(),
        next_id: 1,
        shots: Vec::new(),
        next_shot: 0,
    };
    let mut tick = 0;
    let mut last_send = Instant::now();

    loop {
        while let Some((msg, from)) = net.recv::<ToServer>() {
            match msg {
                ToServer::Hello { name } => game.hello(&net, from, &name),
                ToServer::Move { seq, life, x, y, angle, skin } => {
                    game.set_skin(from, skin);
                    game.moved(from, seq, life, x, y, angle);
                }
                ToServer::Shoot { life, x, y, angle } => game.shoot(from, life, x, y, angle),
                ToServer::Bye => {
                    if let Some(c) = game.clients.remove(&from) {
                        game.say(format!("{} left", c.name));
                    }
                }
            }
        }

        game.drop_silent();

        if last_send.elapsed() >= SEND_RATE {
            last_send = Instant::now();
            tick += 1;
            game.send_state(&net, tick);
        }

        thread::sleep(Duration::from_millis(2));
    }
}

fn clean_name(name: &str) -> String {
    let name: String = name.trim().chars().take(MAX_NAME).collect();
    if name.is_empty() { "player".to_string() } else { name }
}

// find the IP other computers on the network can use.
// connect() on UDP sends nothing, it just picks the right network card.
fn local_ip() -> Option<IpAddr> {
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("8.8.8.8:80").ok()?;
    Some(sock.local_addr().ok()?.ip())
}
