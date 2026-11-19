// Things both the server and the client need: messages, settings, the mazes and a small UDP helper.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::io::ErrorKind;
use std::net::{SocketAddr, UdpSocket};
use std::time::Duration;

pub const PORT: u16 = 34254;
pub const MAX_PLAYERS: usize = 32;
pub const MAX_NAME: usize = 16;

// how often we send updates
pub const SEND_RATE: Duration = Duration::from_millis(30);

// if we hear nothing for this long, the other side is gone
pub const TIMEOUT: Duration = Duration::from_secs(5);

// how fat a player is when walking into walls
pub const RADIUS: f32 = 0.2;

// how close a shot must pass to a player to hit them
pub const HIT_SIZE: f32 = 0.3;

// seconds between two shots
pub const RELOAD: f32 = 0.5;

// how many skins you can pick from (0 means "still choosing")
pub const SKINS: u8 = 6;

// hits needed to win a level
pub const WIN_SCORE: u32 = 5;

// client -> server
#[derive(Serialize, Deserialize, Debug, Clone)]
pub enum ToServer {
    Hello { name: String },
    // life tells the server which life this is about, so old packets
    // from before a respawn are ignored
    Move { seq: u32, life: u32, x: f32, y: f32, angle: f32, skin: u8 },
    Shoot { life: u32, x: f32, y: f32, angle: f32 },
    Bye,
}

// server -> client
#[derive(Serialize, Deserialize, Debug, Clone)]
pub enum ToClient {
    Welcome { id: u32 },
    Full,
    State { tick: u32, level: u8, players: Vec<Player>, news: Vec<String>, shots: Vec<Shot> },
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Player {
    pub id: u32,
    pub name: String,
    pub x: f32,
    pub y: f32,
    pub angle: f32,
    pub score: u32,
    // goes up every time the server puts this player somewhere new
    pub life: u32,
    // 0 while the player is still picking a skin
    pub skin: u8,
}

// a shot someone just fired, so every player can draw the fire
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Shot {
    // goes up by one for every shot, so clients know which ones they already drew
    pub id: u32,
    pub by: u32,
    pub x: f32,
    pub y: f32,
    // where it stopped (a wall or a player)
    pub ex: f32,
    pub ey: f32,
}

// '#' is a wall, '.' is floor.
// Each level is bigger and has more dead ends than the one before.
pub const LEVELS: [&[&str]; 3] = [
    &[
        "###########",
        "#.........#",
        "#.#.#.###.#",
        "#...#.....#",
        "#.#.#.###.#",
        "#.#.#.#...#",
        "#.#.#.#.#.#",
        "#.#.....#.#",
        "#.#######.#",
        "#.........#",
        "###########",
    ],
    &[
        "###############",
        "#...........#.#",
        "#.###.#####.#.#",
        "#.#...#.....#.#",
        "#.#.###.#####.#",
        "#.#...#.......#",
        "#.###.#######.#",
        "#.....#.......#",
        "#######.#.#.###",
        "#.....#...#...#",
        "#.###.#.#####.#",
        "#...#.#.#.....#",
        "#.#.###.###.#.#",
        "#...........#.#",
        "###############",
    ],
    &[
        "#####################",
        "#.#.....#...........#",
        "#.###.#.#########.#.#",
        "#.....#.#...#.....#.#",
        "#######.#.#.#.#####.#",
        "#.....#...#.#...#...#",
        "#.#########.###.#.###",
        "#.........#.....#...#",
        "#.###.#############.#",
        "#...#...........#.#.#",
        "###.#####.#####.#.#.#",
        "#.#...#...#...#...#.#",
        "#.###.#.###.#.###.#.#",
        "#...#.#.#...#...#.#.#",
        "#.#.#.#.###.###.#.#.#",
        "#.#.#.#...#...#...#.#",
        "###.#.###.#########.#",
        "#...#...#.......#...#",
        "#.#####.#######.#.###",
        "#.............#.....#",
        "#####################",
    ],
];

pub struct Map {
    pub w: usize,
    pub h: usize,
    walls: Vec<Vec<bool>>,
}

impl Map {
    // levels start at 1
    pub fn new(level: u8) -> Map {
        let rows = LEVELS[(level.clamp(1, 3) - 1) as usize];
        let walls: Vec<Vec<bool>> = rows
            .iter()
            .map(|row| row.chars().map(|c| c == '#').collect())
            .collect();
        Map { w: walls[0].len(), h: walls.len(), walls }
    }

    pub fn is_wall(&self, cx: usize, cy: usize) -> bool {
        cy >= self.h || cx >= self.w || self.walls[cy][cx]
    }

    // is this point inside a wall?
    pub fn hit(&self, x: f32, y: f32) -> bool {
        x < 0.0 || y < 0.0 || self.is_wall(x as usize, y as usize)
    }

    // can a player stand here?
    pub fn free(&self, x: f32, y: f32) -> bool {
        let r = RADIUS;
        !self.hit(x - r, y - r)
            && !self.hit(x + r, y - r)
            && !self.hit(x - r, y + r)
            && !self.hit(x + r, y + r)
    }

    // move but slide along walls instead of getting stuck
    pub fn slide(&self, x: f32, y: f32, dx: f32, dy: f32) -> (f32, f32) {
        let mut nx = x;
        let mut ny = y;
        if self.free(x + dx, y) {
            nx = x + dx;
        }
        if self.free(nx, y + dy) {
            ny = y + dy;
        }
        (nx, ny)
    }

    // how far you can look in this direction before hitting a wall
    pub fn ray(&self, x: f32, y: f32, angle: f32) -> f32 {
        let (dx, dy) = (angle.cos(), angle.sin());
        let mut dist = 0.0;
        while dist < 64.0 {
            if self.hit(x + dx * dist, y + dy * dist) {
                return dist;
            }
            dist += 0.02;
        }
        dist
    }

    // the middle of every floor cell, used for spawning
    pub fn spots(&self) -> Vec<(f32, f32)> {
        let mut list = Vec::new();
        for (cy, row) in self.walls.iter().enumerate() {
            for (cx, wall) in row.iter().enumerate() {
                if !wall {
                    list.push((cx as f32 + 0.5, cy as f32 + 0.5));
                }
            }
        }
        list
    }
}

// A UDP socket that sends and reads our messages.
// It never blocks: recv gives None when there is nothing to read.
pub struct Net {
    sock: UdpSocket,
    buf: Vec<u8>,
}

impl Net {
    pub fn bind(addr: &str) -> std::io::Result<Net> {
        let sock = UdpSocket::bind(addr)?;
        sock.set_nonblocking(true)?;
        Ok(Net { sock, buf: vec![0; 65536] })
    }

    pub fn send<T: Serialize>(&self, msg: &T, to: SocketAddr) {
        if let Ok(bytes) = postcard::to_allocvec(msg) {
            // UDP can drop packets, so a failed send is not a big deal
            let _ = self.sock.send_to(&bytes, to);
        }
    }

    pub fn recv<T: DeserializeOwned>(&mut self) -> Option<(T, SocketAddr)> {
        loop {
            match self.sock.recv_from(&mut self.buf) {
                Ok((n, from)) => {
                    if let Ok(msg) = postcard::from_bytes(&self.buf[..n]) {
                        return Some((msg, from));
                    }
                    // broken packet, skip it
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => return None,
                // windows gives this when an old packet could not be delivered, just skip it
                Err(e) if e.kind() == ErrorKind::ConnectionReset => continue,
                Err(_) => return None,
            }
        }
    }
}
