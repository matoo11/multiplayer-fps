# Maze Hunt

A small multiplayer first person shooter in a maze, written in Rust.
One server, many clients, talking over UDP.

## Run it

Start the server (port 34254, level 1):

```
cargo run -p server
```

You can pick the port and the start level:

```
cargo run -p server -- 34254 3
```

The server prints the address other computers can use, like `192.168.1.20:34254`.

Start a client (in another terminal, or on another computer):

```
cargo run
Enter IP Address: 127.0.0.1:34254
Enter Name: ali
Starting...
```

If you leave out the port, 34254 is used.

## Controls

| Key | Action |
| --- | --- |
| W / Up | walk forward |
| S / Down | walk back |
| A / Left or move the mouse left | turn left |
| D / Right or move the mouse right | turn right |
| Q / E | step left / right |
| Space or left click | shoot |
| Click the game window | use the mouse to turn (the first click does not shoot) |
| Tab | give the mouse back |
| T | switch between the block style and the classic style |
| Esc | quit |

## Skins

When the game window opens you pick a skin first: Left / Right to look, Enter to play.
There are 6: Miner, Knight, Ninja, Robot, Farmer and Pirate. Everyone sees the skin you picked.
While you are picking you are not in the maze yet, so nobody can shoot you and you can not shoot.

## Looks

The game uses a block style: stone brick walls, a grass floor and block people.
Press T for the classic style with plain walls and dark edges, like the original game.
All the textures are made in code, there are no picture files.

## Rules

- Hit another player to score a point. They go back to a random spot.
- The first player to 5 points wins the level, then everyone moves to the next one.
- There are 3 levels. Each one is bigger and has more dead ends (0, 4 and 12),
  and each has its own world: 1 Garden (stone and grass), 2 Desert (sandstone and sand),
  3 Volcano (dark rock and lava cracks). A banner shows the level name when it starts.
- Your gun shoots a ball of fire. Everyone sees it fly, and it bursts into sparks where it lands.

## How it works

- `shared` has the messages, the mazes and a small UDP helper.
- `server` keeps the real game: who is online, scores, hits and levels.
  It sends everyone the game state about 33 times a second.
- `client` reads the keyboard, moves you, draws the 3D maze, the mini map and the FPS.

UDP can lose or mix up packets, so:

- the client sends `Hello` again until it gets `Welcome`,
- every move has a number and old ones are thrown away,
- every respawn has a `life` number, so packets from before a respawn are ignored,
- players that send nothing for 5 seconds are removed.

Up to 32 players can join one server.

## Playing on other computers

Run the server, then join from the other computer with the IP the server printed.
Windows may ask to allow the server through the firewall the first time, say yes.
